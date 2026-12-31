//! DaniOS launcher: one window over the scripts of DaniOS. It draws only when something changes.
#![windows_subsystem = "windows"]
mod app;
mod data;
mod pages;
mod run;
mod shot;
mod sys;
mod ui;
mod words;

use app::{Act, App, Message, Page};
use std::cell::RefCell;
use ui::{Gfx, Hit, R};
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Direct2D::Common::*, Direct2D::*, Dwm::*, Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM, Gdi::*};
use windows::Win32::System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::CreateMutexW};
use windows::Win32::UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*};

struct Window {
    app: App,
    d2: ID2D1Factory,
    target: Option<(ID2D1HwndRenderTarget, Gfx)>,
    hits: Vec<Hit>,
    /// after a key moved the focus, bring it into view
    reveal: bool,
}
thread_local!(static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) });

/// Does nothing when called again from inside itself (a message box of Windows runs its own loop).
fn with<T>(f: impl FnOnce(&mut Window) -> T) -> Option<T> {
    WINDOW.with(|w| w.try_borrow_mut().ok().and_then(|mut w| w.as_mut().map(f)))
}

fn scale(h: HWND) -> f32 {
    unsafe { GetDpiForWindow(h).max(96) as f32 / 96.0 }
}

impl Window {
    fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(HWND(self.app.hwnd as _), None, false);
        }
    }

    unsafe fn paint(&mut self) -> Result<()> {
        let h = HWND(self.app.hwnd as _);
        let s = scale(h);
        let mut rc = RECT::default();
        GetClientRect(h, &mut rc)?;
        if rc.right <= 0 || rc.bottom <= 0 {
            return Ok(());
        }
        if self.target.is_none() {
            // drawn on the processor: nothing to redraw while idle, and no graphics driver in memory
            let p = D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE }, dpiX: 96.0 * s, dpiY: 96.0 * s, ..Default::default() };
            let rt = self.d2.CreateHwndRenderTarget(&p, &D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: h, pixelSize: D2D_SIZE_U { width: rc.right as u32, height: rc.bottom as u32 }, presentOptions: D2D1_PRESENT_OPTIONS_NONE })?;
            let g = Gfx::new(&rt)?;
            self.target = Some((rt, g));
        }
        let Some((rt, g)) = &self.target else { return Ok(()) };
        let (width, height) = (rc.right as f32 / s, rc.bottom as f32 / s);
        rt.BeginDraw();
        self.hits = pages::draw(&mut self.app, g, width, height);
        let lost = rt.EndDraw(None, None).is_err();
        if lost {
            self.target = None;
        }
        if std::mem::take(&mut self.reveal) && self.scroll_to_focus(height) {
            self.redraw();
        }
        Ok(())
    }

    fn scroll_to_focus(&mut self, _height: f32) -> bool {
        let Some(f) = &self.app.focus else { return false };
        let Some(h) = self.hits.iter().find(|h| &h.a == f) else { return false };
        let Some(view) = h.clip else { return false };
        let d = if h.r.y < view.y + 8.0 { h.r.y - view.y - 90.0 } else if h.r.bottom() > view.bottom() - 8.0 { h.r.bottom() - view.bottom() + 90.0 } else { return false };
        self.scroll(d);
        true
    }

    fn scroll(&mut self, d: f32) {
        let a = &mut self.app;
        if a.overlay.is_some() {
            a.overlay_scroll = (a.overlay_scroll + d).clamp(0.0, a.overlay_over);
            a.follow = a.overlay_scroll >= a.overlay_over - 1.0;
        } else {
            let i = app::PAGES.iter().position(|p| *p == a.page).unwrap_or(0);
            a.scroll[i] = (a.scroll[i] + d).clamp(0.0, a.over);
        }
    }

    fn at(&self, x: f32, y: f32) -> Option<Act> {
        let inside = |c: &Option<R>| c.map(|c| c.has(x, y)).unwrap_or(true);
        self.hits.iter().rev().find(|h| h.r.has(x, y) && inside(&h.clip)).map(|h| h.a.clone())
    }

    fn tab(&mut self, back: bool) {
        let n = self.hits.len();
        if n == 0 {
            return;
        }
        let now = self.app.focus.as_ref().and_then(|f| self.hits.iter().position(|h| &h.a == f));
        let next = match now {
            Some(i) => (i + if back { n - 1 } else { 1 }) % n,
            None => {
                if back {
                    n - 1
                } else {
                    0
                }
            }
        };
        self.app.focus = Some(self.hits[next].a.clone());
        self.reveal = true;
    }

    fn key(&mut self, k: VIRTUAL_KEY, shift: bool) {
        match k {
            VK_TAB => self.tab(shift),
            VK_RETURN => {
                if let Some(f) = self.app.focus.clone() {
                    if self.hits.iter().any(|h| h.a == f) {
                        self.app.act(f);
                    }
                }
            }
            VK_ESCAPE => {
                if self.app.blocked {
                    self.app.act(Act::Quit);
                } else if self.app.overlay.is_some() {
                    self.app.act(Act::Close);
                } else if !self.app.search.is_empty() {
                    self.app.act(Act::ClearSearch);
                } else {
                    self.app.go(Page::Home);
                }
            }
            VK_UP => self.scroll(-60.0),
            VK_DOWN => self.scroll(60.0),
            VK_PRIOR => self.scroll(-400.0),
            VK_NEXT => self.scroll(400.0),
            VK_HOME => self.scroll(-1e9),
            VK_END => self.scroll(1e9),
            VK_F5 => self.app.refresh(),
            _ => return,
        }
        self.redraw();
    }

    fn char(&mut self, c: char) {
        let typing = self.app.page == Page::Optimize && self.app.overlay.is_none();
        match c {
            '\u{8}' if typing => {
                self.app.search.pop();
            }
            ' ' if !typing || self.app.search.is_empty() || !matches!(self.app.focus, None | Some(Act::Search)) => {
                if let Some(f) = self.app.focus.clone() {
                    if self.hits.iter().any(|h| h.a == f) {
                        self.app.act(f);
                    }
                }
            }
            c if typing && !c.is_control() && self.app.search.chars().count() < 30 => {
                self.app.search.push(c);
                self.app.focus = Some(Act::Search);
                self.app.scroll[1] = 0.0;
            }
            _ => return,
        }
        self.redraw();
    }
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let xy = || {
        let s = scale(h);
        ((lp.0 & 0xffff) as i16 as f32 / s, ((lp.0 >> 16) & 0xffff) as i16 as f32 / s)
    };
    match m {
        app::MESSAGE => {
            let msg = Box::from_raw(lp.0 as *mut Message);
            with(|w| {
                w.app.receive(*msg);
                w.redraw();
            });
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            BeginPaint(h, &mut ps);
            with(|w| {
                let _ = w.paint();
            });
            let _ = EndPaint(h, &ps);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_SIZE => {
            with(|w| {
                if let Some((rt, _)) = &w.target {
                    let _ = rt.Resize(&D2D_SIZE_U { width: (lp.0 & 0xffff) as u32, height: ((lp.0 >> 16) & 0xffff) as u32 });
                }
                w.redraw();
            });
        }
        WM_DPICHANGED => {
            with(|w| w.target = None);
            let r = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        WM_GETMINMAXINFO => {
            let s = scale(h);
            (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (760.0 * s).min(GetSystemMetrics(SM_CXSCREEN) as f32 * 0.9) as i32, y: (440.0 * s).min(GetSystemMetrics(SM_CYSCREEN) as f32 * 0.8) as i32 };
        }
        WM_ACTIVATE => {
            if wp.0 & 0xffff != 0 {
                with(|w| {
                    if w.app.live {
                        w.app.refresh();
                        w.redraw();
                    }
                });
            }
            return DefWindowProcW(h, m, wp, lp);
        }
        WM_MOUSEMOVE => {
            with(|w| {
                let (x, y) = xy();
                let now = w.at(x, y);
                if now != w.app.hover {
                    w.app.hover = now;
                    w.redraw();
                }
            });
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut t);
        }
        // the mouse left the window
        0x02A3 => {
            with(|w| {
                w.app.hover = None;
                w.redraw();
            });
        }
        WM_LBUTTONUP => {
            with(|w| {
                let (x, y) = xy();
                if let Some(a) = w.at(x, y) {
                    w.app.focus = None;
                    w.app.act(a);
                    w.redraw();
                }
            });
        }
        WM_SETCURSOR if (lp.0 & 0xffff) as u32 == HTCLIENT => {
            let hand = with(|w| w.app.hover.is_some()).unwrap_or(false);
            SetCursor(LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).unwrap_or_default());
            return LRESULT(1);
        }
        WM_MOUSEWHEEL => {
            let d = ((wp.0 >> 16) & 0xffff) as i16 as f32 / 120.0;
            with(|w| {
                w.scroll(-d * 80.0);
                w.redraw();
            });
        }
        WM_KEYDOWN => {
            let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
            with(|w| w.key(VIRTUAL_KEY(wp.0 as u16), shift));
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(wp.0 as u32) {
                with(|w| w.char(c));
            }
        }
        WM_CLOSE => {
            let busy = with(|w| w.app.busy()).unwrap_or(false);
            if busy && MessageBoxW(h, &windows::core::HSTRING::from(words::t(words::CLOSE_BUSY)), w!("DaniOS"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) != IDYES {
                return LRESULT(0);
            }
            let _ = DestroyWindow(h);
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

fn language() {
    let saved = std::fs::read_to_string(sys::own_dir().join("lang.txt")).unwrap_or_default();
    words::set_ro(match saved.trim() {
        "ro" => true,
        "en" => false,
        _ => words::windows_ro(),
    });
}

fn main() -> Result<()> {
    // started "as administrator": nothing is run at all, not even the test mode
    let blocked = run::mode() == run::Mode::Blocked;
    // test mode: pictures of every page with made-up data, no window at all
    if let Some(dir) = std::env::var_os("DANI_TEST").filter(|_| !blocked) {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        return shot::all(std::path::Path::new(&dir));
    }
    unsafe {
        language();
        // test mode: the real window, outside the screen and never in front, to measure what it costs
        let unseen = std::env::var_os("DANI_TEST_WINDOW").is_some();
        let _one = CreateMutexW(None, true, if unseen { w!("DaniOS.Launcher.Test") } else { w!("DaniOS.Launcher") })?;
        if !unseen && GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(h) = FindWindowW(w!("DaniOSLauncher"), None) {
                let _ = ShowWindow(h, SW_RESTORE);
                let _ = SetForegroundWindow(h);
            }
            return Ok(());
        }
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let icon = LoadIconW(inst, PCWSTR(1 as _)).unwrap_or_default();
        let class = if unseen { w!("DaniOSLauncherTest") } else { w!("DaniOSLauncher") };
        RegisterClassExW(&WNDCLASSEXW { cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(wndproc), hInstance: inst, hIcon: icon, hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: class, ..Default::default() });
        let s = GetDpiForSystem().max(96) as f32 / 96.0;
        let mut work = RECT::default();
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut work as *mut _ as _), Default::default());
        let (ww, wh) = (work.right - work.left, work.bottom - work.top);
        let (cx, cy) = (((1100.0 * s) as i32).min(ww * 98 / 100), ((760.0 * s) as i32).min(wh * 98 / 100));
        let ex = if unseen { WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW } else { Default::default() };
        let (x, y) = if unseen { (-6000, 0) } else { (work.left + (ww - cx) / 2, work.top + (wh - cy) / 2) };
        let hwnd = CreateWindowExW(ex, class, w!("DaniOS"), WS_OVERLAPPEDWINDOW, x, y, cx, cy, None, None, inst, None)?;
        let dark = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
        // the title bar in the colour of the window (0x00BBGGRR)
        let caption = COLORREF(((ui::PANE[0] & 255) << 16) | (ui::PANE[0] & 0xFF00) | (ui::PANE[0] >> 16));
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, &caption as *const _ as _, 4);
        let mut a = if blocked { App::new(hwnd.0 as isize, None, false) } else { App::new(hwnd.0 as isize, run::find_root(), true) };
        if blocked {
            a.blocked = true;
            a.focus = Some(Act::Quit);
        } else {
            a.start();
        }
        let d2: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        WINDOW.with(|w| *w.borrow_mut() = Some(Window { app: a, d2, target: None, hits: vec![], reveal: false }));
        let _ = ShowWindow(hwnd, if unseen { SW_SHOWNOACTIVATE } else { SW_SHOW });
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        WINDOW.with(|w| *w.borrow_mut() = None);
    }
    Ok(())
}
