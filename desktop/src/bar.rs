//! Clear taskbar: hands danibar.dll to explorer once; afterwards nothing of it runs here.
use windows::core::{w, GUID, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::UI::WindowsAndMessaging::*;
const CLSID: GUID = GUID::from_u128(0x8d2c6a51_3f0e_4b7a_9c1d_da11ba40c1ea);
type Init = unsafe extern "system" fn(PCWSTR, u32, PCWSTR, PCWSTR, GUID, PCWSTR) -> HRESULT;

fn control() -> Option<HWND> { unsafe { FindWindowExW(HWND_MESSAGE, None, w!("DaniBarControl"), None).ok().filter(|h| !h.is_invalid()) } }
fn file() -> Option<std::path::PathBuf> { std::env::current_exe().ok()?.parent().map(|p| p.join("danibar.dll")).filter(|p| p.exists()) }
/// Returns a short text for the log.
pub fn set(on: bool) -> String {
    unsafe {
        if let Some(h) = control() { SendMessageW(h, WM_APP + 1, WPARAM(on as usize), LPARAM(0)); return "switched".into(); }
        if !on { return "was off".into(); }
        let Some(f) = file() else { return "danibar.dll is missing".into() };
        let mut pid = 0u32; let Ok(t) = FindWindowW(w!("Shell_TrayWnd"), None) else { return "no taskbar".into() }; GetWindowThreadProcessId(t, Some(&mut pid));
        let Ok(x) = LoadLibraryExW(w!("Windows.UI.Xaml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return "no xaml".into() };
        let Some(p) = GetProcAddress(x, windows::core::s!("InitializeXamlDiagnosticsEx")) else { return "no diagnostics".into() }; let init: Init = std::mem::transmute(p);
        let f = HSTRING::from(f.as_os_str()); let mut hr = HRESULT(0);
        for i in 1..200 { let n = HSTRING::from(format!("VisualDiagConnection{i}")); hr = init(PCWSTR(n.as_ptr()), pid, w!(""), PCWSTR(f.as_ptr()), CLSID, PCWSTR::null()); if hr != ERROR_NOT_FOUND.to_hresult() { return format!("connection {i}: {hr:?}"); } }
        format!("{hr:?}")
    }
}
