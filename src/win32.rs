//! Native Win32 helpers: active window detection, folder picker, single-instance guard,
//! standard cursor loading, and shell open.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveWindowInfo {
    pub process_name: String,
    pub window_title: String,
    pub browser_url: Option<String>,
}

impl ActiveWindowInfo {
    /// Clean lowercase browser host/domain extracted from `browser_url`, if available.
    pub fn browser_domain(&self) -> Option<String> {
        self.browser_url
            .as_deref()
            .and_then(crate::browser_url::extract_domain_from_url)
    }
}

/// Local wall-clock timestamp used for filename template placeholders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalStamp {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

impl LocalStamp {
    pub fn fallback() -> Self {
        Self {
            year: 2026,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
        }
    }
}

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
mod ffi {
    use std::ffi::c_void;

    pub type Hwnd = *mut c_void;
    pub type Handle = *mut c_void;
    pub type Hinstance = *mut c_void;
    pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    pub const PROCESS_TERMINATE: u32 = 0x0001;
    pub const SYNCHRONIZE: u32 = 0x0010_0000;
    pub const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    pub const SMTO_BLOCK: u32 = 0x0001;
    pub const SMTO_ABORTIFHUNG: u32 = 0x0002;
    pub const ERROR_ALREADY_EXISTS: u32 = 183;
    pub const BIF_RETURNONLYFSDIRS: u32 = 0x0001;
    pub const BIF_NEWDIALOGSTYLE: u32 = 0x0040;
    pub const IDC_ARROW: usize = 32512;
    pub const IDC_CROSS: usize = 32515;
    pub const IDC_HAND: usize = 32649;
    pub const IDC_IBEAM: usize = 32513;
    pub const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
    pub const EVENT_OBJECT_NAMECHANGE: u32 = 0x800C;
    pub const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
    pub const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;

    #[repr(C)]
    pub struct SystemTimeWin {
        pub w_year: u16,
        pub w_month: u16,
        pub w_day_of_week: u16,
        pub w_day: u16,
        pub w_hour: u16,
        pub w_minute: u16,
        pub w_second: u16,
        pub w_milliseconds: u16,
    }

    pub type WinEventProc = extern "system" fn(
        h_win_event_hook: Handle,
        event: u32,
        hwnd: Hwnd,
        id_object: i32,
        id_child: i32,
        id_event_thread: u32,
        dwms_event_time: u32,
    );

    #[repr(C)]
    pub struct BrowseInfoW {
        pub hwnd_owner: Hwnd,
        pub pidl_root: *const c_void,
        pub psz_display_name: *mut u16,
        pub lpsz_title: *const u16,
        pub ul_flags: u32,
        pub lpfn: *const c_void,
        pub l_param: isize,
        pub i_image: i32,
    }

    #[repr(C)]
    pub struct ProcessEntry32W {
        pub dw_size: u32,
        pub cnt_usage: u32,
        pub th32_process_id: u32,
        pub th32_default_heap_id: usize,
        pub th32_module_id: u32,
        pub cnt_threads: u32,
        pub th32_parent_process_id: u32,
        pub pc_pri_class_base: i32,
        pub dw_flags: u32,
        pub sz_exe_file: [u16; 260],
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn GetForegroundWindow() -> Hwnd;
        pub fn GetWindowTextW(hwnd: Hwnd, lp_string: *mut u16, n_max_count: i32) -> i32;
        pub fn GetClassNameW(hwnd: Hwnd, lp_class_name: *mut u16, n_max_count: i32) -> i32;
        pub fn GetWindowThreadProcessId(hwnd: Hwnd, lpdw_process_id: *mut u32) -> u32;
        pub fn SetWinEventHook(
            event_min: u32,
            event_max: u32,
            hmod_win_event_proc: Hinstance,
            pfn_win_event_proc: WinEventProc,
            id_process: u32,
            id_thread: u32,
            dw_flags: u32,
        ) -> Handle;
        pub fn UnhookWinEvent(h_win_event_hook: Handle) -> i32;
        pub fn LoadCursorW(h_instance: Hinstance, lp_cursor_name: *const u16) -> *mut c_void;
        pub fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> Hwnd;
        #[allow(dead_code)]
        pub fn PostMessageW(h_wnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> i32;
        pub fn SendMessageTimeoutW(
            h_wnd: Hwnd,
            msg: u32,
            w_param: usize,
            l_param: isize,
            fu_flags: u32,
            u_timeout: u32,
            lpdw_result: *mut usize,
        ) -> isize;
        pub fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
        pub fn RegisterWindowMessageW(lp_string: *const u16) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetCurrentProcessId() -> u32;
        pub fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> Handle;
        pub fn Process32FirstW(h_snapshot: Handle, lppe: *mut ProcessEntry32W) -> i32;
        pub fn Process32NextW(h_snapshot: Handle, lppe: *mut ProcessEntry32W) -> i32;
        pub fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> Handle;
        pub fn TerminateProcess(h_process: Handle, u_exit_code: u32) -> i32;
        pub fn WaitForSingleObject(h_handle: Handle, dw_milliseconds: u32) -> u32;
        pub fn QueryFullProcessImageNameW(
            h_process: Handle,
            dw_flags: u32,
            lp_exe_name: *mut u16,
            lpdw_size: *mut u32,
        ) -> i32;
        pub fn CloseHandle(h_object: Handle) -> i32;
        pub fn CreateMutexW(
            lp_mutex_attributes: *const c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> Handle;
        pub fn GetLastError() -> u32;
        pub fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
        pub fn ProcessIdToSessionId(dw_process_id: u32, p_session_id: *mut u32) -> i32;
        pub fn MoveFileExW(
            lp_existing_file_name: *const u16,
            lp_new_file_name: *const u16,
            dw_flags: u32,
        ) -> i32;
    }

    pub const MOVEFILE_REPLACE_EXISTING: u32 = 0x0000_0001;
    pub const MOVEFILE_WRITE_THROUGH: u32 = 0x0000_0008;

    #[repr(C)]
    pub struct Guid {
        pub data1: u32,
        pub data2: u16,
        pub data3: u16,
        pub data4: [u8; 8],
    }

    pub const FOLDERID_SCREENSHOTS: Guid = Guid {
        data1: 0xB7BEDE81,
        data2: 0xDF94,
        data3: 0x4682,
        data4: [0xA7, 0xD8, 0x57, 0xA5, 0x26, 0x20, 0xB8, 0x6F],
    };

    pub const FOLDERID_PICTURES: Guid = Guid {
        data1: 0x33E28130,
        data2: 0x4E1E,
        data3: 0x4676,
        data4: [0x83, 0x5A, 0x98, 0x39, 0x5C, 0x3B, 0xC3, 0xBB],
    };

    #[link(name = "shell32")]
    extern "system" {
        pub fn SHBrowseForFolderW(lpbi: *mut BrowseInfoW) -> *mut c_void;
        pub fn SHGetPathFromIDListW(pidl: *const c_void, psz_path: *mut u16) -> i32;
        pub fn SHGetKnownFolderPath(
            rfid: *const Guid,
            dw_flags: u32,
            h_token: Handle,
            ppsz_path: *mut *mut u16,
        ) -> i32;
        pub fn ShellExecuteW(
            hwnd: Hwnd,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> Hinstance;
    }

    #[link(name = "ole32")]
    extern "system" {
        pub fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        pub fn CoUninitialize();
        pub fn CoTaskMemFree(pv: *mut c_void);
    }
}

#[cfg(windows)]
pub fn load_arrow_cursor() -> *mut std::ffi::c_void {
    unsafe { ffi::LoadCursorW(std::ptr::null_mut(), ffi::IDC_ARROW as *const u16) }
}

#[cfg(windows)]
pub fn load_cross_cursor() -> *mut std::ffi::c_void {
    unsafe { ffi::LoadCursorW(std::ptr::null_mut(), ffi::IDC_CROSS as *const u16) }
}

#[cfg(windows)]
pub fn load_hand_cursor() -> *mut std::ffi::c_void {
    unsafe { ffi::LoadCursorW(std::ptr::null_mut(), ffi::IDC_HAND as *const u16) }
}

#[cfg(windows)]
pub fn load_ibeam_cursor() -> *mut std::ffi::c_void {
    unsafe { ffi::LoadCursorW(std::ptr::null_mut(), ffi::IDC_IBEAM as *const u16) }
}

#[cfg(windows)]
pub fn local_now() -> LocalStamp {
    unsafe {
        let mut st: ffi::SystemTimeWin = std::mem::zeroed();
        ffi::GetLocalTime(&mut st);
        LocalStamp {
            year: st.w_year,
            month: st.w_month,
            day: st.w_day,
            hour: st.w_hour,
            minute: st.w_minute,
            second: st.w_second,
        }
    }
}

#[cfg(not(windows))]
pub fn local_now() -> LocalStamp {
    LocalStamp::fallback()
}

/// Instant 0 ms window/tab-change hooks (`EVENT_SYSTEM_FOREGROUND` + `EVENT_OBJECT_NAMECHANGE`).
#[cfg(windows)]
pub struct WinEventHooks {
    fg_hook: *mut std::ffi::c_void,
    name_hook: *mut std::ffi::c_void,
}

#[cfg(windows)]
static WINDOW_EVENT_SIGNAL: std::sync::OnceLock<std::sync::Arc<(std::sync::Mutex<u64>, std::sync::Condvar)>> =
    std::sync::OnceLock::new();

#[cfg(windows)]
pub fn window_event_notifier() -> std::sync::Arc<(std::sync::Mutex<u64>, std::sync::Condvar)> {
    WINDOW_EVENT_SIGNAL
        .get_or_init(|| std::sync::Arc::new((std::sync::Mutex::new(0), std::sync::Condvar::new())))
        .clone()
}

#[cfg(windows)]
extern "system" fn win_event_callback(
    _hook: ffi::Handle,
    event: u32,
    hwnd: ffi::Hwnd,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == ffi::EVENT_OBJECT_NAMECHANGE {
        if id_object != 0 || id_child != 0 || hwnd.is_null() {
            return;
        }
        let fg = unsafe { ffi::GetForegroundWindow() };
        if fg != hwnd {
            return;
        }
    }
    if let Some(pair) = WINDOW_EVENT_SIGNAL.get() {
        let mut seq = pair.0.lock().unwrap_or_else(|e| e.into_inner());
        *seq = seq.wrapping_add(1);
        pair.1.notify_all();
    }
}

/// Atomically replaces `dst` with `src` on the same volume via `MoveFileExW`.
#[cfg(windows)]
pub fn move_file_replace_existing(src: &Path, dst: &Path) -> bool {
    let s = to_wide(&src.to_string_lossy());
    let d = to_wide(&dst.to_string_lossy());
    unsafe {
        ffi::MoveFileExW(
            s.as_ptr(),
            d.as_ptr(),
            ffi::MOVEFILE_REPLACE_EXISTING | ffi::MOVEFILE_WRITE_THROUGH,
        ) != 0
    }
}

#[cfg(windows)]
pub fn install_window_event_hooks() -> WinEventHooks {
    let _ = window_event_notifier();
    unsafe {
        let flags = ffi::WINEVENT_OUTOFCONTEXT | ffi::WINEVENT_SKIPOWNPROCESS;
        let fg_hook = ffi::SetWinEventHook(
            ffi::EVENT_SYSTEM_FOREGROUND,
            ffi::EVENT_SYSTEM_FOREGROUND,
            std::ptr::null_mut(),
            win_event_callback,
            0,
            0,
            flags,
        );
        let name_hook = ffi::SetWinEventHook(
            ffi::EVENT_OBJECT_NAMECHANGE,
            ffi::EVENT_OBJECT_NAMECHANGE,
            std::ptr::null_mut(),
            win_event_callback,
            0,
            0,
            flags,
        );
        WinEventHooks { fg_hook, name_hook }
    }
}

#[cfg(windows)]
impl Drop for WinEventHooks {
    fn drop(&mut self) {
        unsafe {
            if !self.fg_hook.is_null() {
                ffi::UnhookWinEvent(self.fg_hook);
            }
            if !self.name_hook.is_null() {
                ffi::UnhookWinEvent(self.name_hook);
            }
        }
    }
}

#[cfg(windows)]
pub fn register_taskbar_created_msg() -> u32 {
    let w = to_wide("TaskbarCreated");
    unsafe { ffi::RegisterWindowMessageW(w.as_ptr()) }
}

pub const WAKE_ACK_MAGIC: usize = 0x5053_4854;

pub(crate) fn matches_exe_name(candidate: &str, expected: &str) -> bool {
    candidate.eq_ignore_ascii_case(expected)
}

#[cfg(windows)]
pub fn terminate_stale_instances() -> usize {
    let target_name = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()))
        .unwrap_or_else(|| "pinshot.exe".to_string());
    let self_pid = unsafe { ffi::GetCurrentProcessId() };
    let mut self_session: u32 = 0;
    let have_self_session =
        unsafe { ffi::ProcessIdToSessionId(self_pid, &mut self_session) } != 0;

    let snap = unsafe { ffi::CreateToolhelp32Snapshot(ffi::TH32CS_SNAPPROCESS, 0) };
    if snap.is_null() || snap as isize == -1 {
        return 0;
    }

    let mut entry: ffi::ProcessEntry32W = unsafe { std::mem::zeroed() };
    entry.dw_size = std::mem::size_of::<ffi::ProcessEntry32W>() as u32;
    let mut killed = 0usize;

    let mut has_item = unsafe { ffi::Process32FirstW(snap, &mut entry) } != 0;
    while has_item {
        let len = entry
            .sz_exe_file
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.sz_exe_file.len());
        let proc_name = String::from_utf16_lossy(&entry.sz_exe_file[..len]);
        let same_session = if have_self_session {
            let mut proc_session: u32 = 0;
            let ok = unsafe { ffi::ProcessIdToSessionId(entry.th32_process_id, &mut proc_session) } != 0;
            ok && proc_session == self_session
        } else {
            true
        };
        if entry.th32_process_id != self_pid
            && same_session
            && matches_exe_name(&proc_name, &target_name)
        {
            let h = unsafe {
                ffi::OpenProcess(
                    ffi::PROCESS_TERMINATE | ffi::SYNCHRONIZE,
                    0,
                    entry.th32_process_id,
                )
            };
            if !h.is_null() {
                unsafe {
                    ffi::TerminateProcess(h, 1);
                    ffi::WaitForSingleObject(h, 3000);
                    ffi::CloseHandle(h);
                }
                killed += 1;
            }
        }
        has_item = unsafe { ffi::Process32NextW(snap, &mut entry) } != 0;
    }

    unsafe {
        ffi::CloseHandle(snap);
    }
    killed
}

/// Acquires a per-user named mutex. Returns `Some(handle)` if this is the first instance
/// (or after reclaiming an unresponsive/wrong-desktop stale instance), or `None` if a live
/// responsive instance on the active desktop was successfully woken.
#[cfg(windows)]
pub fn acquire_single_instance(tray_class: &str, wakeup_msg: u32) -> Option<*mut std::ffi::c_void> {
    unsafe {
        let name = to_wide("Local\\DiM-SoTiS_PinShot_SingleInstance");
        let handle = ffi::CreateMutexW(std::ptr::null(), 1, name.as_ptr());
        if handle.is_null() {
            return None;
        }
        if ffi::GetLastError() == ffi::ERROR_ALREADY_EXISTS {
            ffi::CloseHandle(handle);
            let cls = to_wide(tray_class);
            let existing = ffi::FindWindowW(cls.as_ptr(), std::ptr::null());
            let mut woke = false;
            if !existing.is_null() {
                let mut pid: u32 = 0;
                ffi::GetWindowThreadProcessId(existing, &mut pid);
                if pid != 0 {
                    ffi::AllowSetForegroundWindow(pid);
                }
                let mut ack: usize = 0;
                let ok = ffi::SendMessageTimeoutW(
                    existing,
                    wakeup_msg,
                    0,
                    0,
                    ffi::SMTO_BLOCK | ffi::SMTO_ABORTIFHUNG,
                    2000,
                    &mut ack,
                );
                if ok != 0 && ack == WAKE_ACK_MAGIC {
                    woke = true;
                }
            }
            if woke {
                return None;
            }
            terminate_stale_instances();
            for _ in 0..15 {
                let retry = ffi::CreateMutexW(std::ptr::null(), 1, name.as_ptr());
                if !retry.is_null() && ffi::GetLastError() != ffi::ERROR_ALREADY_EXISTS {
                    return Some(retry);
                }
                if !retry.is_null() {
                    ffi::CloseHandle(retry);
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            return Some(std::ptr::null_mut());
        }
        Some(handle)
    }
}

#[cfg(windows)]
pub fn open_shell_target(target: &str) {
    unsafe {
        let verb = to_wide("open");
        let t = to_wide(target);
        ffi::ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            t.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        );
    }
}

#[cfg(windows)]
fn get_known_folder(guid: &ffi::Guid) -> Option<PathBuf> {
    unsafe {
        let mut raw: *mut u16 = std::ptr::null_mut();
        let hr = ffi::SHGetKnownFolderPath(guid, 0, std::ptr::null_mut(), &mut raw);
        if hr != 0 || raw.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *raw.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(raw, len));
        ffi::CoTaskMemFree(raw as *mut std::ffi::c_void);
        if s.is_empty() {
            None
        } else {
            Some(PathBuf::from(s))
        }
    }
}

/// Returns system-configured screenshot directories via Windows Known Folders API
/// (handles redirected/localized Pictures & OneDrive folders).
#[cfg(windows)]
pub fn known_screenshot_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(p) = get_known_folder(&ffi::FOLDERID_SCREENSHOTS) {
        if !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    if let Some(pics) = get_known_folder(&ffi::FOLDERID_PICTURES) {
        let sub = pics.join("Screenshots");
        if !dirs.contains(&sub) {
            dirs.push(sub);
        }
    }
    dirs
}

#[cfg(not(windows))]
pub fn known_screenshot_dirs() -> Vec<PathBuf> {
    Vec::new()
}

/// Opens a native Windows folder selection dialog (STA COM cleanly paired with CoUninitialize).
#[cfg(windows)]
pub fn pick_folder_dialog(owner: *mut std::ffi::c_void, title: &str) -> Option<PathBuf> {
    unsafe {
        let hr_co = ffi::CoInitializeEx(std::ptr::null_mut(), 0x2); // COINIT_APARTMENTTHREADED
        let should_uninit = hr_co == 0 || hr_co == 1;
        let mut display = [0u16; 260];
        let title_w = to_wide(title);
        let mut bi = ffi::BrowseInfoW {
            hwnd_owner: owner,
            pidl_root: std::ptr::null(),
            psz_display_name: display.as_mut_ptr(),
            lpsz_title: title_w.as_ptr(),
            ul_flags: ffi::BIF_RETURNONLYFSDIRS | ffi::BIF_NEWDIALOGSTYLE,
            lpfn: std::ptr::null(),
            l_param: 0,
            i_image: 0,
        };
        let pidl = ffi::SHBrowseForFolderW(&mut bi);
        let picked = if !pidl.is_null() {
            let mut path_buf = [0u16; 1024];
            let ok = ffi::SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr());
            ffi::CoTaskMemFree(pidl);
            if ok != 0 {
                let len = path_buf.iter().position(|&c| c == 0).unwrap_or(path_buf.len());
                let s = String::from_utf16_lossy(&path_buf[..len]);
                if s.is_empty() { None } else { Some(PathBuf::from(s)) }
            } else {
                None
            }
        } else {
            None
        };
        if should_uninit {
            ffi::CoUninitialize();
        }
        picked
    }
}

/// Returns true if the foreground window class is Windows shell chrome (taskbar/desktop/start).
pub fn is_shell_chrome_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "Windows.UI.Core.CoreWindow"
    )
}

/// Reads the foreground window's HWND, class name, process stem, and title (without UIA URL lookup).
#[cfg(windows)]
pub fn get_active_window_raw() -> (*mut std::ffi::c_void, String, ActiveWindowInfo) {
    unsafe {
        let hwnd = ffi::GetForegroundWindow();
        if hwnd.is_null() {
            return (
                std::ptr::null_mut(),
                String::new(),
                ActiveWindowInfo {
                    process_name: "desktop".to_string(),
                    window_title: "screen".to_string(),
                    browser_url: None,
                },
            );
        }

        let mut cls_buf = [0u16; 128];
        let cls_len = ffi::GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
        let class_name = if cls_len > 0 {
            String::from_utf16_lossy(&cls_buf[..cls_len as usize])
        } else {
            String::new()
        };

        let mut title_buf = [0u16; 512];
        let title_len = ffi::GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
        let window_title = if title_len > 0 {
            String::from_utf16_lossy(&title_buf[..title_len as usize])
        } else {
            String::new()
        };

        let mut pid: u32 = 0;
        ffi::GetWindowThreadProcessId(hwnd, &mut pid);
        let process_name = if pid != 0 {
            let handle = ffi::OpenProcess(ffi::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !handle.is_null() {
                let mut exe_buf = [0u16; 1024];
                let mut size = exe_buf.len() as u32;
                let ok = ffi::QueryFullProcessImageNameW(handle, 0, exe_buf.as_mut_ptr(), &mut size);
                ffi::CloseHandle(handle);
                if ok != 0 && size > 0 {
                    let exe_path = String::from_utf16_lossy(&exe_buf[..size as usize]);
                    Path::new(&exe_path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("app")
                        .to_string()
                } else {
                    "app".to_string()
                }
            } else {
                "app".to_string()
            }
        } else {
            "desktop".to_string()
        };

        (
            hwnd,
            class_name,
            ActiveWindowInfo {
                process_name,
                window_title,
                browser_url: None,
            },
        )
    }
}

/// Reads the foreground window's process stem, title, and (for browsers) URL.
#[cfg(windows)]
pub fn get_active_window() -> ActiveWindowInfo {
    let (hwnd, _cls, mut info) = get_active_window_raw();
    info.browser_url = crate::browser_url::query_browser_url(hwnd, &info.process_name);
    info
}

#[cfg(not(windows))]
pub fn get_active_window() -> ActiveWindowInfo {
    ActiveWindowInfo {
        process_name: "desktop".to_string(),
        window_title: "screen".to_string(),
        browser_url: None,
    }
}

#[cfg(test)]
mod tests {
    use super::{matches_exe_name, WAKE_ACK_MAGIC};

    #[test]
    fn wake_ack_magic_and_exe_match_work() {
        assert_ne!(WAKE_ACK_MAGIC, 0);
        assert!(matches_exe_name("PinShot.EXE", "pinshot.exe"));
        assert!(!matches_exe_name("other.exe", "pinshot.exe"));
    }
}
