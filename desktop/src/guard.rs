//! Keeps the desktop whole: the wallpaper starts the main program again when it dies, and every death leaves a line in crash.log.
//! (Windows' own crash reports are switched off on many PCs, then nothing else would tell why.)
use std::{ffi::c_void, io::Write, time::{Duration, Instant}};
use windows::core::{w, PCWSTR};
use windows::Win32::{Foundation::*, System::{LibraryLoader::*, SystemInformation::GetLocalTime, Threading::*}, UI::WindowsAndMessaging::*};

fn file() -> std::path::PathBuf { std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("crash.log"))).unwrap_or_default() }
fn note(s: &str) {
    let t = unsafe { GetLocalTime() }; let f = file(); if std::fs::metadata(&f).map(|m| m.len() > 200_000).unwrap_or(false) { let _ = std::fs::remove_file(&f); }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(f) { let _ = writeln!(f, "{}-{:02}-{:02} {:02}:{:02}:{:02} [{}] {s}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, std::process::id()); }
}

#[repr(C)] struct Record { code: u32, flags: u32, next: *const Record, at: *const c_void }
#[repr(C)] struct Pointers { rec: *const Record, ctx: *const c_void }
#[link(name = "kernel32")] extern "system" { fn SetUnhandledExceptionFilter(f: Option<unsafe extern "system" fn(*const Pointers) -> i32>) -> *const c_void; }
/// Which file the crash was in: ours, a driver, or an add-on of another program that Windows loaded into us.
unsafe extern "system" fn fault(p: *const Pointers) -> i32 {
    let r = &*(*p).rec; let mut m = HMODULE::default(); let mut name = String::from("unknown");
    if GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, PCWSTR(r.at as _), &mut m).is_ok() { let mut b = [0u16; 400]; let n = GetModuleFileNameW(m, &mut b) as usize; name = String::from_utf16_lossy(&b[..n]); }
    note(&format!("CRASH 0x{:08X} in {name} +0x{:X}", r.code, (r.at as usize).wrapping_sub(m.0 as usize))); 0
}
pub fn watch_crashes() { std::panic::set_hook(Box::new(|i| note(&format!("PANIC {i}")))); unsafe { SetUnhandledExceptionFilter(Some(fault)); } }

/// Lives in the wallpaper. A normal Quit also ends the wallpaper, so whatever is seen here was not wanted.
pub struct Guard { main: Option<HANDLE>, gone: Option<Instant>, look: Instant, starts: Vec<Instant> }
impl Guard {
    pub fn new() -> Guard { Guard { main: None, gone: None, look: Instant::now(), starts: vec![] } }
    pub unsafe fn look(&mut self) {
        if self.look.elapsed() < Duration::from_secs(1) { return; } self.look = Instant::now();
        if let Some(h) = self.main { if WaitForSingleObject(h, 0) != WAIT_OBJECT_0 { return; } let mut c = 0; let _ = GetExitCodeProcess(h, &mut c); let _ = CloseHandle(h); self.main = None; self.gone = Some(Instant::now()); note(&format!("main program ended, code 0x{c:08X}")); return; }
        if let Ok(w) = FindWindowW(w!("DaniMixer"), None) { let mut id = 0; GetWindowThreadProcessId(w, Some(&mut id)); self.main = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok(); self.gone = None; return; }
        if GetSystemMetrics(SM_SHUTTINGDOWN) != 0 || !self.gone.map(|g| g.elapsed() > Duration::from_secs(2)).unwrap_or(false) { return; }
        self.gone = Some(Instant::now()); self.starts.retain(|s| s.elapsed() < Duration::from_secs(600));
        if self.starts.len() >= 3 { note("died 3 times in 10 minutes, not started again"); self.gone = None; return; }
        self.starts.push(Instant::now()); let ok = std::env::current_exe().and_then(|e| std::process::Command::new(e).arg("--hidden").spawn()).is_ok(); note(if ok { "started again" } else { "could not be started again" });
    }
}
