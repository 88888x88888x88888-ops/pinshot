//! Native browser URL / domain extraction via Windows UI Automation (zero extensions)
//! and pure URL normalization helpers.

/// Returns true if `process_name` (stem without `.exe`) belongs to a known web browser.
pub fn is_browser_process(process_name: &str) -> bool {
    let lower = process_name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "chrome"
            | "msedge"
            | "browser"
            | "yandex"
            | "brave"
            | "vivaldi"
            | "opera"
            | "firefox"
            | "waterfox"
            | "librewolf"
            | "zen"
            | "arc"
            | "thorium"
            | "chromium"
            | "tor"
            | "centbrowser"
            | "maxthon"
            | "floorp"
    )
}

/// Extracts a clean lowercase host/domain from an arbitrary address-bar string
/// (with or without `https://`, stripping `www.`, credentials, path, query, and port).
pub fn extract_domain_from_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.chars().any(|c| c.is_whitespace()) {
        return None;
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("chrome://")
        || lower.starts_with("edge://")
        || lower.starts_with("about:")
        || lower.starts_with("browser://")
        || lower.starts_with("vivaldi://")
        || lower.starts_with("opera://")
        || lower.starts_with("chrome-extension://")
        || lower.starts_with("moz-extension://")
        || lower.starts_with("file://")
        || lower.starts_with("view-source:")
        || lower.starts_with("javascript:")
        || lower.starts_with("data:")
    {
        return None;
    }

    let has_scheme = lower.starts_with("https://") || lower.starts_with("http://");
    let without_scheme = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .unwrap_or(&lower);

    let authority = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .trim();
    if authority.is_empty() {
        return None;
    }

    // Strip optional user:pass@
    let host_port = authority.rsplit('@').next().unwrap_or(authority);

    // Handle bracketed IPv6 literals like http://[::1]:8080/
    if let Some(rest) = host_port.strip_prefix('[') {
        let ipv6 = rest.split(']').next().unwrap_or("");
        if !ipv6.is_empty()
            && ipv6.contains(':')
            && ipv6.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.')
        {
            return Some(ipv6.to_string());
        }
        return None;
    }

    let host = host_port.split(':').next().unwrap_or("");
    let host = host.strip_prefix("www.").unwrap_or(host).trim_end_matches('.');
    if host.is_empty() || host.len() > 253 {
        return None;
    }

    // Validate host characters (DNS labels, Punycode, Unicode IDN letters, or IPv4)
    let valid_chars = host
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-'));
    if !valid_chars || host.starts_with('-') || host.ends_with('-') || host.contains("..") {
        return None;
    }

    if host == "localhost" {
        return Some(host.to_string());
    }

    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|seg| seg.is_empty()) {
        return None;
    }

    // Allow valid IPv4 addresses like 127.0.0.1 / 192.168.1.10
    let is_ipv4 = labels.len() == 4 && labels.iter().all(|seg| seg.parse::<u8>().is_ok());
    if is_ipv4 {
        return Some(host.to_string());
    }

    let tld = *labels.last().unwrap_or(&"");
    // Reject single-char TLDs and pure-numeric TLDs like "1.20"
    if tld.chars().count() < 2 || tld.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }

    // Reject common bare filenames when there is no http(s):// scheme (e.g. "config.ini", "main.rs")
    if !has_scheme
        && !without_scheme.contains('/')
        && matches!(
            tld,
            "rs" | "ini" | "txt" | "log" | "json" | "toml" | "yaml" | "yml" | "png" | "jpg"
                | "jpeg" | "bmp" | "webp" | "exe" | "dll" | "pdf" | "docx" | "xlsx" | "zip"
        )
    {
        return None;
    }

    Some(host.to_string())
}

/// Checks whether a UI Automation Edit element's Name / AutomationId indicates a browser address bar.
pub fn looks_like_address_bar_label(name: &str, automation_id: &str) -> bool {
    let n = name.to_lowercase();
    let id = automation_id.to_ascii_lowercase();

    if id == "urlbar-input"
        || id.contains("addressbar")
        || id.contains("address_bar")
        || id.contains("omnibox")
    {
        return true;
    }

    n.contains("address and search")
        || n.contains("address bar")
        || n.contains("search or enter")
        || n.contains("search with")
        || n.contains("адресная строка")
        || n.contains("адрес и поиск")
        || n.contains("строка адреса")
        || n.contains("поиск или адрес")
        || n.contains("введите запрос")
        || n == "url"
        || n == "address"
}

#[cfg(windows)]
mod uia {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    use super::{extract_domain_from_url, looks_like_address_bar_label};

    const COINIT_MULTITHREADED: u32 = 0x0;
    const CLSCTX_INPROC_SERVER: u32 = 0x1;
    const TREE_SCOPE_DESCENDANTS: i32 = 0x4;
    const UIA_CONTROL_TYPE_PROPERTY_ID: i32 = 30003;
    const UIA_EDIT_CONTROL_TYPE_ID: i32 = 50004;
    const UIA_VALUE_PATTERN_ID: i32 = 10002;
    const VT_I4: u16 = 3;
    const RPC_E_CHANGED_MODE: i32 = -2147417850; // 0x80010106

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    // CLSID_CUIAutomation = {ff48dba4-60ef-4201-aa87-54103eef594e}
    const CLSID_CUI_AUTOMATION: Guid = Guid {
        data1: 0xFF48_DBA4,
        data2: 0x60EF,
        data3: 0x4201,
        data4: [0xAA, 0x87, 0x54, 0x10, 0x3E, 0xEF, 0x59, 0x4E],
    };

    // IID_IUIAutomation = {30cbe57d-d9d0-452a-ab13-7ac5ac4825ee}
    const IID_IUI_AUTOMATION: Guid = Guid {
        data1: 0x30CB_E57D,
        data2: 0xD9D0,
        data3: 0x452A,
        data4: [0xAB, 0x13, 0x7A, 0xC5, 0xAC, 0x48, 0x25, 0xEE],
    };

    // IID_IUIAutomationValuePattern = {a94cd8b1-0844-4cd6-9d2d-640537ab39e9}
    const IID_IUI_AUTOMATION_VALUE_PATTERN: Guid = Guid {
        data1: 0xA94C_D8B1,
        data2: 0x0844,
        data3: 0x4CD6,
        data4: [0x9D, 0x2D, 0x64, 0x05, 0x37, 0xAB, 0x39, 0xE9],
    };

    /// Windows VARIANT (24 bytes on 64-bit, 16 bytes on 32-bit).
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct VariantI4 {
        vt: u16,
        w_reserved1: u16,
        w_reserved2: u16,
        w_reserved3: u16,
        l_val: i32,
        _pad1: u32,
        #[cfg(target_pointer_width = "64")]
        _pad2: usize,
    }

    impl VariantI4 {
        fn new(val: i32) -> Self {
            Self {
                vt: VT_I4,
                w_reserved1: 0,
                w_reserved2: 0,
                w_reserved3: 0,
                l_val: val,
                _pad1: 0,
                #[cfg(target_pointer_width = "64")]
                _pad2: 0,
            }
        }
    }

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(
            rclsid: *const Guid,
            p_unk_outer: *mut c_void,
            dw_cls_context: u32,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> i32;
    }

    #[link(name = "oleaut32")]
    extern "system" {
        fn SysFreeString(bstr: *mut u16);
        fn SysStringLen(bstr: *mut u16) -> u32;
    }

    /// Ensures `CoUninitialize` is paired with `CoInitializeEx` *after* all COM objects drop.
    struct ComInitGuard {
        should_uninit: bool,
    }

    impl Drop for ComInitGuard {
        fn drop(&mut self) {
            if self.should_uninit {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    struct ComObj(*mut c_void);

    impl ComObj {
        unsafe fn vtbl(&self) -> *const *const c_void {
            *(self.0 as *const *const *const c_void)
        }
    }

    impl Drop for ComObj {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let release: extern "system" fn(*mut c_void) -> u32 =
                        std::mem::transmute(*self.vtbl().add(2));
                    release(self.0);
                }
            }
        }
    }

    unsafe fn bstr_to_string_and_free(bstr: *mut u16) -> String {
        if bstr.is_null() {
            return String::new();
        }
        let len = SysStringLen(bstr) as usize;
        let s = if len > 0 {
            String::from_utf16_lossy(std::slice::from_raw_parts(bstr, len))
        } else {
            String::new()
        };
        SysFreeString(bstr);
        s
    }

    /// Queries the active browser window's address bar via UI Automation.
    /// Must be called from a worker thread (never locks the UI thread into MTA).
    pub fn read_browser_url_uia(hwnd: *mut c_void) -> Option<String> {
        if hwnd.is_null() {
            return None;
        }
        unsafe {
            let hr_init = CoInitializeEx(null_mut(), COINIT_MULTITHREADED);
            let _com_guard = if hr_init == 0 || hr_init == 1 {
                ComInitGuard { should_uninit: true }
            } else if hr_init == RPC_E_CHANGED_MODE {
                ComInitGuard { should_uninit: false }
            } else {
                return None;
            };

            let mut uia_raw: *mut c_void = null_mut();
            let hr = CoCreateInstance(
                &CLSID_CUI_AUTOMATION,
                null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_IUI_AUTOMATION,
                &mut uia_raw,
            );
            if hr < 0 || uia_raw.is_null() {
                return None;
            }
            let uia = ComObj(uia_raw);

            // IUIAutomation::ElementFromHandle [slot 6]
            let elem_from_handle: extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> i32 =
                std::mem::transmute(*uia.vtbl().add(6));
            let mut root_raw: *mut c_void = null_mut();
            if elem_from_handle(uia.0, hwnd, &mut root_raw) < 0 || root_raw.is_null() {
                return None;
            }
            let root = ComObj(root_raw);

            // IUIAutomation::CreatePropertyCondition [slot 23]
            let create_prop_cond: extern "system" fn(*mut c_void, i32, VariantI4, *mut *mut c_void) -> i32 =
                std::mem::transmute(*uia.vtbl().add(23));
            let mut cond_raw: *mut c_void = null_mut();
            let hr_cond = create_prop_cond(
                uia.0,
                UIA_CONTROL_TYPE_PROPERTY_ID,
                VariantI4::new(UIA_EDIT_CONTROL_TYPE_ID),
                &mut cond_raw,
            );
            if hr_cond < 0 || cond_raw.is_null() {
                return None;
            }
            let cond = ComObj(cond_raw);

            // IUIAutomationElement::FindAll [slot 6]
            let find_all: extern "system" fn(*mut c_void, i32, *mut c_void, *mut *mut c_void) -> i32 =
                std::mem::transmute(*root.vtbl().add(6));
            let mut arr_raw: *mut c_void = null_mut();
            if find_all(root.0, TREE_SCOPE_DESCENDANTS, cond.0, &mut arr_raw) < 0 || arr_raw.is_null()
            {
                return None;
            }
            let arr = ComObj(arr_raw);

            // IUIAutomationElementArray::get_Length [slot 3], GetElement [slot 4]
            let get_len: extern "system" fn(*mut c_void, *mut i32) -> i32 =
                std::mem::transmute(*arr.vtbl().add(3));
            let get_elem: extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> i32 =
                std::mem::transmute(*arr.vtbl().add(4));

            let mut count: i32 = 0;
            if get_len(arr.0, &mut count) < 0 || count <= 0 {
                return None;
            }

            let mut fallback_url: Option<String> = None;
            let limit = count.min(20);

            for idx in 0..limit {
                let mut el_raw: *mut c_void = null_mut();
                if get_elem(arr.0, idx, &mut el_raw) < 0 || el_raw.is_null() {
                    continue;
                }
                let el = ComObj(el_raw);

                // IUIAutomationElement::GetCurrentPatternAs [slot 14]
                let get_pat_as: extern "system" fn(
                    *mut c_void,
                    i32,
                    *const Guid,
                    *mut *mut c_void,
                ) -> i32 = std::mem::transmute(*el.vtbl().add(14));
                let mut pat_raw: *mut c_void = null_mut();
                if get_pat_as(
                    el.0,
                    UIA_VALUE_PATTERN_ID,
                    &IID_IUI_AUTOMATION_VALUE_PATTERN,
                    &mut pat_raw,
                ) < 0
                    || pat_raw.is_null()
                {
                    continue;
                }
                let pat = ComObj(pat_raw);

                // IUIAutomationValuePattern::get_CurrentValue [slot 4]
                let get_val: extern "system" fn(*mut c_void, *mut *mut u16) -> i32 =
                    std::mem::transmute(*pat.vtbl().add(4));
                let mut bstr_val: *mut u16 = null_mut();
                if get_val(pat.0, &mut bstr_val) < 0 {
                    continue;
                }
                let val = bstr_to_string_and_free(bstr_val);
                if extract_domain_from_url(&val).is_none() {
                    continue;
                }

                // IUIAutomationElement::get_CurrentName [slot 23], get_CurrentAutomationId [slot 29]
                let get_name: extern "system" fn(*mut c_void, *mut *mut u16) -> i32 =
                    std::mem::transmute(*el.vtbl().add(23));
                let get_aid: extern "system" fn(*mut c_void, *mut *mut u16) -> i32 =
                    std::mem::transmute(*el.vtbl().add(29));

                let mut bstr_name: *mut u16 = null_mut();
                let name = if get_name(el.0, &mut bstr_name) >= 0 {
                    bstr_to_string_and_free(bstr_name)
                } else {
                    String::new()
                };
                let mut bstr_aid: *mut u16 = null_mut();
                let aid = if get_aid(el.0, &mut bstr_aid) >= 0 {
                    bstr_to_string_and_free(bstr_aid)
                } else {
                    String::new()
                };

                if looks_like_address_bar_label(&name, &aid) {
                    return Some(val);
                }
                // Only accept unlabeled fallback when it carries an explicit http(s):// scheme
                let low = val.trim().to_ascii_lowercase();
                if fallback_url.is_none()
                    && (low.starts_with("https://") || low.starts_with("http://"))
                {
                    fallback_url = Some(val);
                }
            }

            fallback_url
        }
    }
}

#[cfg(windows)]
pub fn query_browser_url(hwnd: *mut std::ffi::c_void, process_name: &str) -> Option<String> {
    if !is_browser_process(process_name) {
        return None;
    }
    uia::read_browser_url_uia(hwnd)
}

#[cfg(not(windows))]
pub fn query_browser_url(_hwnd: *mut std::ffi::c_void, _process_name: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_common_browsers() {
        assert!(is_browser_process("chrome"));
        assert!(is_browser_process("MSEdge"));
        assert!(is_browser_process("browser")); // Yandex Browser
        assert!(is_browser_process("firefox"));
        assert!(is_browser_process("brave"));
        assert!(is_browser_process("opera"));
        assert!(is_browser_process("vivaldi"));
        assert!(!is_browser_process("code"));
        assert!(!is_browser_process("Telegram"));
    }

    #[test]
    fn extracts_clean_domain_from_urls_and_bare_omnibox() {
        assert_eq!(
            extract_domain_from_url("https://online.sberbank.ru/CSAFront/index.do"),
            Some("online.sberbank.ru".to_string())
        );
        assert_eq!(
            extract_domain_from_url("https://www.GitHub.com/88888x88888x88888-ops/pinshot?tab=1"),
            Some("github.com".to_string())
        );
        assert_eq!(
            extract_domain_from_url("tbank.ru/mybank/payments"),
            Some("tbank.ru".to_string())
        );
        assert_eq!(
            extract_domain_from_url("http://localhost:3000/dashboard"),
            Some("localhost".to_string())
        );
        assert_eq!(
            extract_domain_from_url("http://192.168.1.10:8080/ui"),
            Some("192.168.1.10".to_string())
        );
        assert_eq!(
            extract_domain_from_url("http://[::1]:8080/api"),
            Some("::1".to_string())
        );
        assert_eq!(
            extract_domain_from_url("https://президент.рф/"),
            Some("президент.рф".to_string())
        );
    }

    #[test]
    fn rejects_non_urls_filenames_numbers_and_internal_pages() {
        assert_eq!(extract_domain_from_url("how to cook pasta"), None);
        assert_eq!(extract_domain_from_url("chrome://settings/privacy"), None);
        assert_eq!(extract_domain_from_url("edge://extensions"), None);
        assert_eq!(extract_domain_from_url("about:blank"), None);
        assert_eq!(extract_domain_from_url(""), None);
        assert_eq!(extract_domain_from_url("justaword"), None);
        assert_eq!(extract_domain_from_url("1.20"), None);
        assert_eq!(extract_domain_from_url("config.ini"), None);
        assert_eq!(extract_domain_from_url("main.rs"), None);
    }

    #[test]
    fn identifies_address_bar_labels_in_ru_and_en() {
        assert!(looks_like_address_bar_label("Address and search bar", ""));
        assert!(looks_like_address_bar_label("Адресная строка и строка поиска", ""));
        assert!(looks_like_address_bar_label("Введите запрос или адрес", ""));
        assert!(looks_like_address_bar_label("", "urlbar-input"));
        assert!(!looks_like_address_bar_label("Search messages", "search-box"));
        assert!(!looks_like_address_bar_label("Webhook URL input", "webhook-url"));
    }
}
