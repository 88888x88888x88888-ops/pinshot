//! GitHub Releases update checker and one-click self-updater using native WinINet.

use std::env;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/88888x88888x88888-ops/pinshot/releases/latest";

pub const WEEKLY_CHECK_INTERVAL_SECS: u64 = 7 * 86_400;

pub fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn should_run_weekly_check(last_check_ts: u64, now_ts: u64) -> bool {
    now_ts.saturating_sub(last_check_ts) >= WEEKLY_CHECK_INTERVAL_SECS
}

pub fn is_physical_wired_adapter(if_type: u32, oper_status_up: bool, has_gateway: bool, name: &str, desc: &str) -> bool {
    if !oper_status_up || if_type != 6 || !has_gateway {
        return false;
    }
    const VIRTUAL_KEYWORDS: &[&str] = &[
        "vpn", "tun", "tap", "wintun", "wireguard", "tailscale", "zerotier",
        "virtual", "vethernet", "hyper-v", "vmware", "vbox", "sing-", "clash",
        "xray", "radmin", "hamachi", "nordlynx", "amnezia", "outline", "nekoray", "mihomo",
    ];
    let hay = format!("{name} {desc}").to_ascii_lowercase();
    !VIRTUAL_KEYWORDS.iter().any(|kw| hay.contains(kw))
}

#[cfg(windows)]
pub fn has_wired_ethernet() -> bool {
    use std::ffi::c_void;

    const AF_INET: u32 = 2;
    const GAA_FLAG_INCLUDE_GATEWAYS: u32 = 0x0080;
    const IF_OPER_STATUS_UP: i32 = 1;
    const ERROR_BUFFER_OVERFLOW: u32 = 111;

    #[repr(C)]
    struct SockAddrIn { sin_family: u16, sin_port: u16, sin_addr: [u8; 4], sin_zero: [u8; 8] }
    #[repr(C)]
    struct SocketAddress { lp_sockaddr: *const SockAddrIn, i_sockaddr_length: i32 }
    #[repr(C)]
    struct IpAdapterUnicastAddress { length: u32, flags: u32, next: *const IpAdapterUnicastAddress, address: SocketAddress }
    #[repr(C)]
    struct IpAdapterAddresses {
        length: u32, if_index: u32, next: *const IpAdapterAddresses, adapter_name: *const u8,
        first_unicast_address: *const IpAdapterUnicastAddress,
        first_anycast_address: *const c_void, first_multicast_address: *const c_void,
        first_dns_server_address: *const c_void, dns_suffix: *const u16,
        description: *const u16, friendly_name: *const u16,
        physical_address: [u8; 8], physical_address_length: u32, flags: u32, mtu: u32,
        if_type: u32, oper_status: i32, ipv6_if_index: u32, zone_indices: [u32; 16],
        first_prefix: *const c_void, transmit_link_speed: u64, receive_link_speed: u64,
        first_wins_server_address: *const c_void, first_gateway_address: *const c_void,
    }

    #[link(name = "iphlpapi")]
    extern "system" {
        fn GetAdaptersAddresses(
            family: u32, flags: u32, reserved: *mut c_void,
            adapter_addresses: *mut IpAdapterAddresses, size_pointer: *mut u32,
        ) -> u32;
    }

    unsafe fn wide_to_str(ptr: *const u16) -> String {
        if ptr.is_null() { return String::new(); }
        let mut len = 0usize;
        while *ptr.add(len) != 0 && len < 512 { len += 1; }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }

    unsafe {
        let mut size: u32 = 16384;
        let mut buf: Vec<u8> = vec![0u8; size as usize];
        let mut ret = GetAdaptersAddresses(AF_INET, GAA_FLAG_INCLUDE_GATEWAYS, std::ptr::null_mut(), buf.as_mut_ptr() as *mut IpAdapterAddresses, &mut size);
        if ret == ERROR_BUFFER_OVERFLOW {
            buf.resize(size as usize, 0);
            ret = GetAdaptersAddresses(AF_INET, GAA_FLAG_INCLUDE_GATEWAYS, std::ptr::null_mut(), buf.as_mut_ptr() as *mut IpAdapterAddresses, &mut size);
        }
        if ret != 0 { return false; }

        let mut cur = buf.as_ptr() as *const IpAdapterAddresses;
        while !cur.is_null() {
            let a = &*cur;
            let name = wide_to_str(a.friendly_name);
            let desc = wide_to_str(a.description);
            if is_physical_wired_adapter(a.if_type, a.oper_status == IF_OPER_STATUS_UP, !a.first_gateway_address.is_null(), &name, &desc) {
                let mut uni = a.first_unicast_address;
                while !uni.is_null() {
                    let u = &*uni;
                    if !u.address.lp_sockaddr.is_null() {
                        let sa = &*u.address.lp_sockaddr;
                        if sa.sin_family as u32 == AF_INET {
                            let o = sa.sin_addr;
                            if o[0] != 127 && o[0] != 0 && !(o[0] == 169 && o[1] == 254) {
                                return true;
                            }
                        }
                    }
                    uni = u.next;
                }
            }
            cur = a.next;
        }
        false
    }
}

#[cfg(not(windows))]
pub fn has_wired_ethernet() -> bool { false }

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available { version: String, download_url: String },
    Error,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn parse_semver(tag: &str) -> Option<(u32, u32, u32)> {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let mut parts = clean.split('.');
    let maj = parts.next()?.parse::<u32>().ok()?;
    let min = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let pat = parts
        .next()
        .unwrap_or("0")
        .split(['-', '+'])
        .next()?
        .parse::<u32>()
        .ok()?;
    Some((maj, min, pat))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

pub fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut search_from = 0usize;
    while let Some(pos) = json[search_from..].find(&needle) {
        let after_key = &json[search_from + pos + needle.len()..];
        let trimmed = after_key.trim_start();
        if let Some(after_colon) = trimmed.strip_prefix(':') {
            let val_start = after_colon.trim_start();
            if let Some(rest) = val_start.strip_prefix('"') {
                if let Some(end_quote) = rest.find('"') {
                    return Some(rest[..end_quote].to_string());
                }
            }
        }
        search_from += pos + needle.len();
    }
    None
}

pub fn find_exe_download_url(json: &str) -> Option<String> {
    let needle = "\"browser_download_url\"";
    let mut pos = 0usize;
    while let Some(idx) = json[pos..].find(needle) {
        let start = pos + idx + needle.len();
        if let Some(url) = extract_json_string(&json[pos + idx..], "browser_download_url") {
            if url.to_ascii_lowercase().ends_with(".exe") {
                return Some(url);
            }
        }
        pos = start;
    }
    None
}

#[cfg(windows)]
mod wininet_http {
    use std::ffi::c_void;
    use std::ptr::null;

    type Hinternet = *mut c_void;
    const INTERNET_OPEN_TYPE_PRECONFIG: u32 = 0;
    const INTERNET_FLAG_RELOAD: u32 = 0x8000_0000;
    const INTERNET_FLAG_NO_CACHE_WRITE: u32 = 0x0400_0000;
    const INTERNET_FLAG_SECURE: u32 = 0x0080_0000;

    #[link(name = "wininet")]
    extern "system" {
        fn InternetOpenW(
            lpsz_agent: *const u16,
            dw_access_type: u32,
            lpsz_proxy: *const u16,
            lpsz_proxy_bypass: *const u16,
            dw_flags: u32,
        ) -> Hinternet;
        fn InternetOpenUrlW(
            h_internet: Hinternet,
            lpsz_url: *const u16,
            lpsz_headers: *const u16,
            dw_headers_length: u32,
            dw_flags: u32,
            dw_context: usize,
        ) -> Hinternet;
        fn InternetReadFile(
            h_file: Hinternet,
            lp_buffer: *mut u8,
            dw_number_of_bytes_to_read: u32,
            lpdw_number_of_bytes_read: *mut u32,
        ) -> i32;
        fn InternetCloseHandle(h_internet: Hinternet) -> i32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn http_get_bytes(url: &str, accept: Option<&str>) -> Result<Vec<u8>, String> {
        unsafe {
            let agent = to_wide("pinshot/1.0");
            let h_net = InternetOpenW(agent.as_ptr(), INTERNET_OPEN_TYPE_PRECONFIG, null(), null(), 0);
            if h_net.is_null() {
                return Err("InternetOpenW failed".to_string());
            }

            let url_w = to_wide(url);
            let headers_w = accept.map(to_wide);
            let (hdr_ptr, hdr_len) = match &headers_w {
                Some(h) => (h.as_ptr(), (h.len() - 1) as u32),
                None => (null(), 0),
            };
            let flags = INTERNET_FLAG_RELOAD | INTERNET_FLAG_NO_CACHE_WRITE | INTERNET_FLAG_SECURE;
            let h_url = InternetOpenUrlW(h_net, url_w.as_ptr(), hdr_ptr, hdr_len, flags, 0);
            if h_url.is_null() {
                InternetCloseHandle(h_net);
                return Err("InternetOpenUrlW failed".to_string());
            }

            let mut out = Vec::new();
            let mut buf = [0u8; 16384];
            let mut read: u32 = 0;
            loop {
                let ok = InternetReadFile(h_url, buf.as_mut_ptr(), buf.len() as u32, &mut read);
                if ok == 0 {
                    InternetCloseHandle(h_url);
                    InternetCloseHandle(h_net);
                    return Err("InternetReadFile failed".to_string());
                }
                if read == 0 {
                    break;
                }
                out.extend_from_slice(&buf[..read as usize]);
            }

            InternetCloseHandle(h_url);
            InternetCloseHandle(h_net);
            Ok(out)
        }
    }
}

pub fn check_latest_release() -> UpdateState {
    #[cfg(windows)]
    {
        let Ok(bytes) = wininet_http::http_get_bytes(
            LATEST_RELEASE_URL,
            Some("Accept: application/vnd.github+json\r\n"),
        ) else {
            return UpdateState::Error;
        };
        let Ok(json) = String::from_utf8(bytes) else {
            return UpdateState::Error;
        };
        let Some(tag) = extract_json_string(&json, "tag_name") else {
            return UpdateState::Error;
        };
        if !is_newer_version(current_version(), &tag) {
            return UpdateState::UpToDate;
        }
        let Some(url) = find_exe_download_url(&json) else {
            return UpdateState::Error;
        };
        UpdateState::Available {
            version: tag.trim_start_matches(['v', 'V']).to_string(),
            download_url: url,
        }
    }
    #[cfg(not(windows))]
    {
        UpdateState::Error
    }
}

pub fn is_trusted_release_url(url: &str) -> bool {
    let low = url.trim().to_ascii_lowercase();
    low.starts_with("https://github.com/88888x88888x88888-ops/pinshot/")
        || low.starts_with("https://objects.githubusercontent.com/")
        || low.starts_with("https://release-assets.githubusercontent.com/")
}

pub fn download_and_spawn_replace(download_url: &str) -> Result<(), String> {
    if !is_trusted_release_url(download_url) {
        return Err("Untrusted download URL".to_string());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let bytes = wininet_http::http_get_bytes(download_url, None)?;
        if bytes.len() < 50_000 || !bytes.starts_with(b"MZ") {
            return Err("Invalid downloaded executable".to_string());
        }

        let temp_exe = env::temp_dir().join("pinshot-update.exe");
        fs::write(&temp_exe, &bytes).map_err(|e| e.to_string())?;

        let current_exe = env::current_exe().map_err(|e| e.to_string())?;
        let script = format!(
            "timeout /t 1 /nobreak >nul & move /y \"{}\" \"{}\" >nul & start \"\" \"{}\"",
            temp_exe.display(),
            current_exe.display(),
            current_exe.display()
        );
        Command::new("cmd.exe")
            .args(["/C", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = download_url;
        Err("Unsupported OS".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions() {
        assert!(is_newer_version("1.0.0", "v1.0.1"));
        assert!(is_newer_version("1.0.0", "v1.1.0"));
        assert!(!is_newer_version("1.0.0", "v1.0.0"));
        assert!(!is_newer_version("1.2.0", "v1.1.9"));
    }

    #[test]
    fn extracts_release_fields() {
        let sample = r#"{"tag_name":"v1.1.0","assets":[{"browser_download_url":"https://example.com/pinshot.exe"}]}"#;
        assert_eq!(extract_json_string(sample, "tag_name").as_deref(), Some("v1.1.0"));
        assert_eq!(
            find_exe_download_url(sample).as_deref(),
            Some("https://example.com/pinshot.exe")
        );
    }

    #[test]
    fn weekly_check_and_wired_filter_work() {
        let now = 1_800_000_000u64;
        assert!(should_run_weekly_check(0, now));
        assert!(!should_run_weekly_check(now - (WEEKLY_CHECK_INTERVAL_SECS - 1), now));
        assert!(should_run_weekly_check(now - WEEKLY_CHECK_INTERVAL_SECS, now));
        assert!(is_physical_wired_adapter(6, true, true, "Ethernet", "Realtek PCIe GbE"));
        assert!(!is_physical_wired_adapter(71, true, true, "Wi-Fi", "Intel Wireless"));
        assert!(!is_physical_wired_adapter(6, true, true, "vEthernet", "Hyper-V Virtual"));
    }
}
