//! One window for each profile. Two processes on the same files would write over each
//! other's bookmarks and tabs. Starting the browser again brings up the window that is
//! open, with the address it was started with in a new tab.

use super::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Threading::CreateMutexW;

/// Marks a message as ours, so another program's is not taken for one.
const MAGIC: usize = 0x6b61_6d61;
const LONGEST: usize = 8192;

/// A name only this profile's windows have, made from where its files are.
fn name() -> Vec<u16> {
    let path = crate::profile::roaming().to_string_lossy().to_lowercase();
    let h = ring::digest::digest(&ring::digest::SHA256, path.as_bytes());
    let hex: String = h.as_ref()[..12].iter().map(|b| format!("{b:02x}")).collect();
    format!("Local\\kamaitachi-{hex}").encode_utf16().chain(Some(0)).collect()
}

/// Hands the addresses to this profile's window if there is one. Returns whether it did. If
/// not, this process has the profile until it ends.
pub(super) fn hand_over(urls: &[String]) -> bool {
    let name = name();
    let urls = urls.join("
");
    // the other process may be just starting, with no window yet, or just closing
    for _ in 0..40 {
        unsafe {
            let Ok(held) = CreateMutexW(None, false, PCWSTR(name.as_ptr())) else { return false };
            if GetLastError() != ERROR_ALREADY_EXISTS {
                // never closed, so it is ours until the process ends
                return false;
            }
            let _ = CloseHandle(held);
            if let Some(h) = find(&name) {
                return send(h, &urls);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

unsafe fn find(name: &[u16]) -> Option<HWND> {
    let mut h = None;
    loop {
        let next = unsafe { FindWindowExW(None, h, w!("hayate.window"), None) }.ok().filter(|h| !h.is_invalid())?;
        if !unsafe { GetPropW(next, PCWSTR(name.as_ptr())) }.is_invalid() {
            return Some(next);
        }
        h = Some(next);
    }
}

unsafe fn send(h: HWND, urls: &str) -> bool {
    let data = COPYDATASTRUCT { dwData: MAGIC, cbData: urls.len() as u32, lpData: urls.as_ptr() as *mut _ };
    let mut pid = 0u32;
    let mut answer = 0usize;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        // this process was just started by you, so it may let the other come forward
        let _ = AllowSetForegroundWindow(pid);
        let sent = SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&data as *const _ as isize), SMTO_ABORTIFHUNG, 5000, Some(&mut answer));
        sent.0 != 0 && answer == 1
    }
}

/// Puts the profile's name on its window, for `find`.
pub(super) fn mark(hwnd: HWND) {
    let name = name();
    unsafe {
        let _ = SetPropW(hwnd, PCWSTR(name.as_ptr()), Some(HANDLE(1 as *mut _)));
    }
}

/// The addresses, one a line, in a message from another start of the browser.
pub(super) unsafe fn handed(lp: LPARAM) -> Option<String> {
    let d = unsafe { (lp.0 as *const COPYDATASTRUCT).as_ref()? };
    if d.dwData != MAGIC || d.cbData as usize > LONGEST {
        return None;
    }
    if d.cbData == 0 {
        return Some(String::new());
    }
    if d.lpData.is_null() {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize) };
    std::str::from_utf8(bytes).ok().map(str::to_string)
}

impl App {
    /// Started again: the window comes forward, with each address in a new tab.
    pub(super) fn come_up(&mut self, urls: &str) {
        if !testing() {
            unsafe {
                if IsIconic(self.hwnd).as_bool() {
                    let _ = ShowWindow(self.hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(self.hwnd);
            }
        }
        for url in urls.lines().filter(|u| !u.is_empty()).take(20) {
            self.navigate(url, true);
        }
        self.render();
    }
}
