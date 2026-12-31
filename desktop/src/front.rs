//! The dock over other windows. A strip one pixel high at the bottom edge notices the mouse, so nothing runs while the dock is away.
//! Together with the dock on the desktop it replaces the Windows bar, which stays hidden as long as the live desktop is on.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::core::{w, Result};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{DirectWrite::*, Dwm::DwmFlush, Gdi::*};
use windows::Win32::System::{Com::*, LibraryLoader::GetModuleHandleW, SystemInformation::GetTickCount};
use windows::Win32::UI::WindowsAndMessaging::*;
use crate::{dock::Dock, start::G};

static CALL: AtomicBool = AtomicBool::new(false);
static EDGE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// Brings the dock up together with the Start menu; it stays as long as the menu does.
pub fn call() { CALL.store(true, Relaxed); unsafe { let _ = PostMessageW(HWND(EDGE.load(Relaxed) as _), WM_APP, WPARAM(0), LPARAM(0)); } }
/// Only the Windows key brings the dock up; "edge=1" in look.txt lets the mouse at the bottom edge do it too.
fn by_mouse() -> bool { crate::look::number("edge") == Some(1) }
unsafe fn tray() -> Option<HWND> { FindWindowW(w!("Shell_TrayWnd"), None).ok().filter(|h| !h.is_invalid()) }
/// Shows the Windows bar for a moment (its small icons), or hides it. The mark on the window is read by whichever of our programs keeps it hidden.
pub fn bar(show: bool) { unsafe { if let Some(t) = tray() { if show { let _ = SetPropW(t, w!("DaniShow"), HANDLE(GetTickCount().max(1) as usize as _)); let _ = ShowWindow(t, SW_SHOWNA); } else { let _ = ShowWindow(t, SW_HIDE); } } } }
/// The Windows bar back for good.
pub fn restore() { unsafe { if let Some(t) = tray() { let _ = RemovePropW(t, w!("DaniShow")); let _ = ShowWindow(t, SW_SHOWNA); } } crate::wall::taskbar(false); }
unsafe fn keep_hidden() { let Some(t) = tray() else { return }; if !IsWindowVisible(t).as_bool() { return; } let since = GetPropW(t, w!("DaniShow")).0 as usize as u32; if since != 0 { let age = GetTickCount().wrapping_sub(since); let mut c = POINT::default(); let _ = GetCursorPos(&mut c); let near = c.y > GetSystemMetrics(SM_CYSCREEN) - 60; let f = GetForegroundWindow(); let mut b = [0u16; 64]; let n = GetClassNameW(f, &mut b) as usize; let n = String::from_utf16_lossy(&b[..n]); let used = f == t || n.contains("Overflow") || n.contains("XamlExplorer"); if age < 5000 || near || (used && age < 30000) { return; } let _ = RemovePropW(t, w!("DaniShow")); } let _ = ShowWindow(t, SW_HIDE); }
/// Windows puts its bar back after a full-screen game: hide it the moment it shows, not at the next look.
unsafe extern "system" fn came_back(_: windows::Win32::UI::Accessibility::HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) { if Some(h) == tray() && crate::live() { keep_hidden(); } }
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { match m { WM_MOUSEMOVE => { if by_mouse() { CALL.store(true, Relaxed); } } WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize), WM_SETCURSOR => { let _ = SetCursor(LoadCursorW(None, IDC_ARROW).unwrap_or_default()); return LRESULT(1); } WM_CLOSE => {} _ => return DefWindowProcW(h, m, w, l) } LRESULT(0) }
/// Is the dock on the desktop itself in sight? Then a second one is not needed.
unsafe fn desktop_dock() -> bool { let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)); [w / 2 - w / 6, w / 2, w / 2 + w / 6].iter().all(|x| { let r = GetAncestor(WindowFromPoint(POINT { x: *x, y: h - h * 48 / 1080 }), GA_ROOT); let mut b = [0u16; 16]; let n = GetClassNameW(r, &mut b) as usize; let n = String::from_utf16_lossy(&b[..n]); n == "Progman" || n == "WorkerW" || n == "DaniCatch" }) }

pub fn spawn() { std::thread::spawn(|| unsafe { let _ = work(); }); }
unsafe fn work() -> Result<()> {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); let inst: HINSTANCE = GetModuleHandleW(None)?.into(); for c in [w!("DaniEdge"), w!("DaniDock")] { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: c, ..Default::default() }); }
    let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE; let edge = CreateWindowExW(ex | WS_EX_LAYERED, w!("DaniEdge"), None, WS_POPUP, 0, 0, 10, 1, None, None, inst, None)?; SetLayeredWindowAttributes(edge, COLORREF(0), 1, LWA_ALPHA)?;
    let win = CreateWindowExW(ex | WS_EX_NOREDIRECTIONBITMAP, w!("DaniDock"), None, WS_POPUP, 0, 0, 10, 10, None, None, inst, None)?; EDGE.store(edge.0 as isize, Relaxed); SetTimer(edge, 1, if crate::look::quick() { 1000 } else { 300 }, None); let quick = crate::look::quick(); let mut used = std::time::Instant::now(); let mut kit: Option<Kit> = if crate::live() && !quick { make(win).ok() } else { None };
    let mut on = false; let mut m = MSG::default(); let t0 = std::time::Instant::now();
    let (mut owner, mut eye) = (0u32, windows::Win32::UI::Accessibility::HWINEVENTHOOK::default());
    while GetMessageW(&mut m, None, 0, 0).as_bool() {
        if let Some(t) = tray() { let mut id = 0; GetWindowThreadProcessId(t, Some(&mut id)); if id != owner { owner = id; if !eye.is_invalid() { let _ = windows::Win32::UI::Accessibility::UnhookWinEvent(eye); } eye = windows::Win32::UI::Accessibility::SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(came_back), id, 0, WINEVENT_OUTOFCONTEXT); } }
        DispatchMessageW(&m); let want = crate::live(); let (cw, ch) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        if m.message == WM_TIMER { if want { keep_hidden(); } else if on { restore(); } on = want; if quick && used.elapsed().as_secs() > 60 { kit = None; } let show = want && by_mouse() && !crate::wall::game(); if show { let _ = SetWindowPos(edge, HWND_TOPMOST, 0, ch - 1, cw, 1, SWP_NOACTIVATE | SWP_SHOWWINDOW); } else { let _ = ShowWindow(edge, SW_HIDE); } }
        if CALL.swap(false, Relaxed) && want && !crate::wall::game() && !desktop_dock() { if kit.as_ref().map(|k| k.2 != (cw, ch) || k.1.size != crate::look::get().dock_size()).unwrap_or(true) { kit = make(win).ok(); } if let Some(k) = &mut kit { if up(win, k, &t0).is_err() { kit = None; let _ = ShowWindow(win, SW_HIDE); } } used = std::time::Instant::now(); CALL.store(false, Relaxed); }
    } Ok(())
}
/// Built once and kept, so the dock is there the moment the mouse touches the edge.
type Kit = (G, Dock, (i32, i32));
unsafe fn make(h: HWND) -> Result<Kit> { let (cw, ch) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)); let k = ch as f32 / 1080.0; let g = G::new(h, (cw as u32, (640.0 * k * crate::look::get().dock_size().max(1.0)) as u32), 1.0)?; let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?; let mut d = Dock::new(&g.rt, &dw, k, 0.0)?; d.solid = true; Ok((g, d, (cw, ch))) }
/// Dock up until the mouse has left it.
unsafe fn up(h: HWND, (g, d, (cw, ch)): &mut Kit, t0: &std::time::Instant) -> Result<()> { let (cw, ch) = (*cw, *ch);
    let k = ch as f32 / 1080.0; let hh = (640.0 * k * crate::look::get().dock_size().max(1.0)) as i32; let top = ch - hh; let now = || t0.elapsed().as_secs_f32(); d.rise(now()); let _ = g.fx.SetOpacity2(1.0); let _ = g.vi.SetTransform2(&Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 }); let _ = g.dc.Commit();
    let mut last = std::time::Instant::now(); let mut left = 0f32; let mut old = RECT::default(); let mut shown = false; let (mut go, mut a) = (false, 1f32); let quick = crate::look::quick(); let (mut seen, mut more, mut drawn) = ((0, 0, false, false), 0u8, std::time::Instant::now()); let mut m = MSG::default();
    loop {
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { if m.message == WM_QUIT { PostQuitMessage(0); return Ok(()); } DispatchMessageW(&m); }
        let dt = last.elapsed().as_secs_f32().min(0.05); last = std::time::Instant::now(); let mut c = POINT::default(); let _ = GetCursorPos(&mut c); let at = (c.x as f32, (c.y - top) as f32); let free = !go && GetAncestor(WindowFromPoint(c), GA_ROOT) == h;
        // simple look: a new picture only when the mouse does something (and once a second for the clock)
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
        let input = (c.x, c.y, GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0, GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0); if input != seen { seen = input; more = 3; }
        if !quick || !shown || more > 0 || drawn.elapsed().as_millis() > 900 { more = more.saturating_sub(1); drawn = std::time::Instant::now(); g.rt.BeginDraw(); g.rt.Clear(Some(&Default::default())); d.draw(&g.rt, &g.br, (cw as f32, hh as f32), at, free, dt, now(), 0.0)?; g.rt.EndDraw(None, None)?; g.sc.Present(0, windows::Win32::Graphics::Dxgi::DXGI_PRESENT(0)).ok()?; }
        let r = d.area; let r = RECT { left: (r.left - 34.0 * k) as i32, top: (r.top - 52.0 * k) as i32, right: (r.right + 34.0 * k) as i32, bottom: hh }; if (r.left - old.left).abs() + (r.right - old.right).abs() + (r.top - old.top).abs() > 6 { old = r; SetWindowRgn(h, CreateRectRgn(r.left, r.top, r.right, r.bottom), false); }
        if !shown { shown = true; let _ = SetWindowPos(h, HWND_TOPMOST, 0, top, cw, hh, SWP_NOACTIVATE | SWP_SHOWWINDOW); }
        let inside = crate::start::shown() || c.y >= ch - 3 || (at.0 >= r.left as f32 && at.0 < r.right as f32 && at.1 >= r.top as f32); left = if inside { 0.0 } else { left + dt }; if left > 0.30 || d.done || crate::wall::game() { go = true; }
        if go { a -= if quick { 1.0 } else { dt * 6.5 }; let q = (1.0 - a.max(0.0)).powi(2); let _ = g.fx.SetOpacity2(a.max(0.0)); let _ = g.vi.SetTransform2(&Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: q * 70.0 * k }); let _ = g.dc.Commit(); if a <= 0.0 { break; } }
        if d.busy || go { let _ = DwmFlush(); let _ = DwmFlush(); } else { std::thread::sleep(std::time::Duration::from_millis(24)); }
    }
    let _ = ShowWindow(h, SW_HIDE); Ok(())
}
/// --dock NAME: a picture of it, without any window on the screen.
pub fn test(out: &str) -> Result<()> { unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); let inst: HINSTANCE = GetModuleHandleW(None)?.into(); RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("DaniDockTest"), ..Default::default() }); let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW, w!("DaniDockTest"), None, WS_POPUP, 0, 0, 10, 10, None, None, inst, None)?; let g = G::new(h, (1920, 640), 1.0)?; let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?; let mut d = Dock::new(&g.rt, &dw, 1.0, 0.0)?; d.solid = true; let mut t = 0.0; let c = std::time::Instant::now(); for i in 0..60 { if i == 31 { d.menu_test("brave.exe"); } if i == 30 { std::thread::sleep(std::time::Duration::from_millis(900)); } t = i as f32 * 0.05; g.rt.BeginDraw(); g.rt.Clear(Some(&Default::default())); d.draw(&g.rt, &g.br, (1920.0, 640.0), (900.0, 560.0), true, 0.05, t, 0.0)?; g.rt.EndDraw(None, None)?; } let ms = c.elapsed().as_secs_f32() * 1000.0 / 60.0; crate::wall::grab(&g.ctx, &g.sc, &format!("{out}.bmp"))?; let _ = std::fs::write(format!("{out}.txt"), format!("{ms:.2} ms a picture at {t} s\n{}", d.list())); Ok(()) } }
