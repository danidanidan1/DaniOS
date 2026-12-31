//! Moving wallpaper behind the desktop icons: one small shader, 30 pictures a second, only while the desktop can be seen.
//! A maximized window stops the drawing; a full-screen game closes everything (window, graphics memory) and the still picture takes over.
use windows::core::{s, w, Interface, Result, PCSTR, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::{*, Endpoints::IAudioMeterInformation};
use windows::Win32::Globalization::*;
use windows::Win32::Graphics::{DirectComposition::*, Direct2D::{Common::*, *}, DirectWrite::*, Direct3D::{Fxc::*, *}, Direct3D11::*, Dxgi::{Common::*, *}, Gdi::*};
use windows::Win32::System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::*};
use windows::Win32::UI::{HiDpi::*, WindowsAndMessaging::*};

struct Gfx { h: HWND, ctx: ID3D11DeviceContext, sc: IDXGISwapChain, rtv: ID3D11RenderTargetView, cb: ID3D11Buffer, vs: ID3D11VertexShader, ps: ID3D11PixelShader, size: (i32, i32), d2: ID2D1RenderTarget, br: ID2D1SolidColorBrush, big: IDWriteTextFormat, small: IDWriteTextFormat, tint: std::cell::Cell<Option<[f32; 28]>>, dock: std::cell::RefCell<crate::dock::Dock>, widgets: std::cell::RefCell<Option<crate::widgets::Widgets>>, back: ID3D11Texture2D, still: std::cell::RefCell<Option<(usize, ID3D11Texture2D)>>, _comp: (IDCompositionDevice, IDCompositionTarget, IDCompositionVisual) }
impl Drop for Gfx { fn drop(&mut self) { unsafe { self.ctx.ClearState(); self.ctx.Flush(); let _ = DestroyWindow(self.h); } } }
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { if m == WM_NCHITTEST { return LRESULT(-1); } DefWindowProcW(h, m, w, l) }
unsafe extern "system" fn catcher(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { if m == WM_MOUSEACTIVATE { return LRESULT(MA_NOACTIVATE as isize); } if m == WM_CLOSE { return LRESULT(0); } DefWindowProcW(h, m, w, l) }
unsafe fn screen() -> (i32, i32) { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
pub unsafe fn code(entry: PCSTR, target: PCSTR) -> Result<Vec<u8>> { static DONE: std::sync::Mutex<Vec<(usize, Vec<u8>)>> = std::sync::Mutex::new(vec![]); let id = *entry.0 as usize; if let Some(v) = DONE.lock().ok().and_then(|d| d.iter().find(|x| x.0 == id).map(|x| x.1.clone())) { return Ok(v); } let src = include_str!("wall.hlsl"); let mut b = None; D3DCompile(src.as_ptr() as _, src.len(), None, None, None, entry, target, D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut b, None)?; let b = b.unwrap(); let v = std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec(); if let Ok(mut d) = DONE.lock() { d.push((id, v.clone())); } Ok(v) }

impl Gfx {
    unsafe fn new(now: f32) -> Result<Self> {
        let prog = FindWindowW(w!("Progman"), None)?; SendMessageTimeoutW(prog, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None);
        // Windows 11 24H2 and later: icons and wallpaper are both children of Progman; before that the wallpaper window is a sibling.
        let icons = FindWindowExW(prog, None, w!("SHELLDLL_DefView"), None).ok().filter(|h| !h.is_invalid());
        let parent = if icons.is_some() { prog } else { let mut a = HWND::default(); loop { a = FindWindowExW(None, a, w!("WorkerW"), None)?; if let Ok(v) = FindWindowExW(a, None, w!("SHELLDLL_DefView"), None) { if !v.is_invalid() { break FindWindowExW(None, a, w!("WorkerW"), None)?; } } } };
        let (cw, ch) = screen(); let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("DaniWall"), ..Default::default() });
        let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, w!("DaniWall"), None, WS_POPUP, 0, 0, cw, ch, None, None, inst, None)?;
        let r = Self::build(h, (cw, ch), now); let g = match r { Ok(g) => g, Err(e) => { let _ = DestroyWindow(h); return Err(e); } };
        SetWindowLongPtrW(h, GWL_STYLE, (WS_CHILD | WS_CLIPSIBLINGS).0 as isize); SetParent(h, parent)?; g.draw(0.0, 0.0, (0.0, 0.0), now, (-1.0, -1.0), false, 0.0)?;
        SetWindowPos(h, icons.unwrap_or(HWND_BOTTOM), 0, 0, cw, ch, SWP_NOACTIVATE | SWP_SHOWWINDOW)?; Ok(g)
    }
    unsafe fn build(h: HWND, size: (i32, i32), now: f32) -> Result<Self> {
        // Windows 11 composes the desktop itself: only pictures handed over through DirectComposition show up between wallpaper and icons.
        let (mut dev, mut ctx) = (None, None); D3D11CreateDevice(None, crate::hard::driver(), None, D3D11_CREATE_DEVICE_SINGLETHREADED | D3D11_CREATE_DEVICE_BGRA_SUPPORT | crate::hard::lean(), None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx)).or_else(|_| D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, None, D3D11_CREATE_DEVICE_SINGLETHREADED | D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx)))?; let (dev, ctx): (ID3D11Device, ID3D11DeviceContext) = (dev.unwrap(), ctx.unwrap());
        let gi: IDXGIDevice = dev.cast()?; let fa: IDXGIFactory2 = gi.GetAdapter()?.GetParent()?; let sc: IDXGISwapChain = fa.CreateSwapChainForComposition(&dev, &DXGI_SWAP_CHAIN_DESC1 { Width: size.0 as u32, Height: size.1 as u32, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, AlphaMode: DXGI_ALPHA_MODE_IGNORE, ..Default::default() }, None)?.cast()?;
        let dc: IDCompositionDevice = DCompositionCreateDevice(&gi)?; let tg = dc.CreateTargetForHwnd(h, true)?; let vi = dc.CreateVisual()?; vi.SetContent(&sc)?; tg.SetRoot(&vi)?; dc.Commit()?;
        if let Ok(x) = dev.cast::<IDXGIDevice>() { let _ = x.SetGPUThreadPriority(3); }
        let t: ID3D11Texture2D = sc.GetBuffer(0)?; let (mut rtv, mut cb, mut vs, mut ps) = (None, None, None, None); dev.CreateRenderTargetView(&t, None, Some(&mut rtv))?;
        dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: 144, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cb))?;
        dev.CreateVertexShader(&code(s!("vs"), s!("vs_4_0"))?, None, Some(&mut vs))?; dev.CreatePixelShader(&code(s!("ps"), s!("ps_4_0"))?, None, Some(&mut ps))?;
        let fac: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?; let sf: IDXGISurface = sc.GetBuffer(0)?; let d2 = fac.CreateDxgiSurfaceRenderTarget(&sf, &D2D1_RENDER_TARGET_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_UNKNOWN, alphaMode: D2D1_ALPHA_MODE_IGNORE }, dpiX: 96.0, dpiY: 96.0, ..Default::default() })?; d2.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE); let br = d2.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?; let k = size.1 as f32 / 1080.0; let mk = |wt, s: f32| -> Result<IDWriteTextFormat> { let f = dw.CreateTextFormat(w!("Segoe UI Variable Display"), None, wt, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, s * k, w!("en-us"))?; f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?; Ok(f) }; let (big, small) = (mk(DWRITE_FONT_WEIGHT_SEMI_BOLD, 148.0)?, mk(DWRITE_FONT_WEIGHT_NORMAL, 27.0)?);
        let dock = std::cell::RefCell::new(crate::dock::Dock::new(&d2, &dw, k, now)?);
        let widgets = std::cell::RefCell::new(crate::widgets::Widgets::new(&d2, &dw, k).ok());
        Ok(Gfx { back: t, still: Default::default(), _comp: (dc, tg, vi), tint: Default::default(), widgets, dock, d2, br, big, small, h, ctx, sc, rtv: rtv.unwrap(), cb: cb.unwrap(), vs: vs.unwrap(), ps: ps.unwrap(), size })
    }
    unsafe fn draw(&self, t: f32, beat: f32, m: (f32, f32), now: f32, at: (f32, f32), free: bool, dt: f32) -> Result<()> {
        let look = crate::look::get(); let quick = crate::look::quick(); let c = if quick { [self.size.0 as f32, self.size.1 as f32, 21.0, 0.0, 0.0, 0.0, 40.0, 0.0] } else { [self.size.0 as f32, self.size.1 as f32, t, beat, m.0, m.1, now, if look.snow { crate::widgets::snow() } else { 0.0 }] }; let x = &self.ctx;
        // simple look: the background is one still picture, painted once for each theme and copied from then on
        let kept = if quick { self.still.borrow().as_ref().filter(|s| s.0 == look.theme).map(|s| s.1.clone()) } else { None };
        if let Some(s) = &kept { x.CopyResource(&self.back, s); } else {
        // a new theme flows in over about a second
        let to = crate::look::colours(&look); let mut tint = self.tint.get().unwrap_or(to); let q = if quick { 1.0 } else { 1.0 - (-3.5 * dt).exp() }; for (a, b) in tint.iter_mut().zip(to) { *a += (b - *a) * q; } self.tint.set(Some(tint)); let mut all = [0f32; 36]; all[..8].copy_from_slice(&c); all[8..].copy_from_slice(&tint); x.UpdateSubresource(&self.cb, 0, None, all.as_ptr() as _, 0, 0);
        x.OMSetRenderTargets(Some(&[Some(self.rtv.clone())]), None); x.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: c[0], Height: c[1], MaxDepth: 1.0, ..Default::default() }])); x.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        x.VSSetShader(&self.vs, None); x.PSSetShader(&self.ps, None); x.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())])); x.Draw(3, 0);
        if quick { let mut d = D3D11_TEXTURE2D_DESC::default(); self.back.GetDesc(&mut d); d.BindFlags = 0; d.MiscFlags = 0; let mut s = None; x.GetDevice()?.CreateTexture2D(&d, None, Some(&mut s))?; if let Some(s) = s { x.CopyResource(&s, &self.back); *self.still.borrow_mut() = Some((look.theme, s)); } }
        }
        let mut a = [0u16; 32]; let n = GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS | TIME_NOTIMEMARKER, None, PCWSTR::null(), Some(&mut a)) as usize; let d: Vec<u16> = crate::words::date(None, w!("dddd, MMMM d"), w!("dddd, d MMMM")).encode_utf16().collect(); let k = c[1] / 1080.0; let sh = |y: f32, h: f32| D2D_RECT_F { left: m.0 * -5.0, right: c[0] + m.0 * -5.0, top: y * k + m.1 * -4.0, bottom: (y + h) * k };
        self.d2.BeginDraw(); let on = look.clock as u8 as f32; let col = |a: f32| D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: a * on }; self.br.SetColor(&col(0.93)); self.d2.DrawText(&a[..n.max(1) - 1], &self.big, &sh(92.0, 200.0), &self.br, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL); self.br.SetColor(&col(if look.cal { 0.0 } else { 0.72 })); self.d2.DrawText(&d, &self.small, &sh(282.0, 50.0), &self.br, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL); if let Some(w) = self.widgets.borrow_mut().as_mut() { w.draw(&self.d2, &self.br, (c[0], c[1]), at, free, dt, now, beat); } self.dock.borrow_mut().draw(&self.d2, &self.br, (c[0], c[1]), at, free, dt, now, beat)?; self.d2.EndDraw(None, None)?;
        self.sc.Present(0, DXGI_PRESENT(0)).ok()?;
        crate::hard::trim(x);
        Ok(())
    }
}
impl Gfx { /// Saves what the card just drew (tests only).
    unsafe fn shot(&self, f: &str) -> Result<()> { grab(&self.ctx, &self.sc, f) } }
pub unsafe fn grab(ctx: &ID3D11DeviceContext, sc: &IDXGISwapChain, f: &str) -> Result<()> { let dev = ctx.GetDevice()?; let t: ID3D11Texture2D = sc.GetBuffer(0)?; let mut d = D3D11_TEXTURE2D_DESC::default(); t.GetDesc(&mut d); d.Usage = D3D11_USAGE_STAGING; d.BindFlags = 0; d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32; d.MiscFlags = 0; let mut s = None; dev.CreateTexture2D(&d, None, Some(&mut s))?; let s = s.unwrap(); ctx.CopyResource(&s, &t); let mut m = D3D11_MAPPED_SUBRESOURCE::default(); ctx.Map(&s, 0, D3D11_MAP_READ, 0, Some(&mut m))?; let (w, h) = (d.Width as usize, d.Height as usize); let mut o = b"BM".to_vec(); o.extend(((54 + w * h * 4) as u32).to_le_bytes()); o.extend([0u8; 4]); o.extend(54u32.to_le_bytes()); o.extend(40u32.to_le_bytes()); o.extend((w as i32).to_le_bytes()); o.extend((-(h as i32)).to_le_bytes()); o.extend(1u16.to_le_bytes()); o.extend(32u16.to_le_bytes()); o.extend([0u8; 24]); for y in 0..h { o.extend(std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), w * 4)); } ctx.Unmap(&s, 0); let _ = std::fs::write(f, o); Ok(()) }
#[derive(PartialEq, Clone, Copy, Debug)] enum See { Yes, Aside, Covered, Game }
/// Screenshot overlay, Start, Alt+Tab and the like also fill the screen, but they belong to Windows and are no game.
unsafe fn shell(f: HWND) -> bool {
    let mut id = 0; GetWindowThreadProcessId(f, Some(&mut id)); let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else { return false }; let mut b = [0u16; 512]; let mut n = 512; let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, windows::core::PWSTR(b.as_mut_ptr()), &mut n).is_ok(); let _ = CloseHandle(p);
    let s = String::from_utf16_lossy(&b[..n as usize]).to_lowercase(); ok && !s.ends_with("applicationframehost.exe") && (s.starts_with(crate::hard::windows_dir()) || s.ends_with("snippingtool.exe"))
}
/// Is the live desktop on screen? Only then may the Windows bar stay away.
pub fn ready() -> bool { unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("DaniWall.Ready")).map(|h| { let _ = CloseHandle(h); }).is_ok() } }
/// One bar is enough: with the dock on the desktop, the Windows bar hides and comes up when the mouse touches the bottom edge.
pub fn taskbar(hide: bool) { use windows::Win32::UI::Shell::*; unsafe {
    // never hidden by us (or already given back): the owner's setting is not ours to touch
    if !hide && crate::look::number("autohide").is_none() { return; }
    let mut d = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: FindWindowW(w!("Shell_TrayWnd"), None).unwrap_or_default(), ..Default::default() };
    // how the owner had it before us is written down once and comes back when we leave
    if hide && crate::look::number("autohide").is_none() { crate::look::set("autohide", SHAppBarMessage(ABM_GETSTATE, &mut d) & 1); } let own = crate::look::number("autohide") == Some(1);
    d.lParam = LPARAM(if hide || own { ABS_AUTOHIDE } else { ABS_ALWAYSONTOP } as isize); SHAppBarMessage(ABM_SETSTATE, &mut d);
    // given back: forget it, so a later change in Windows' settings stays (kept when explorer is away and nothing happened)
    if !hide && !d.hWnd.is_invalid() { crate::look::forget("autohide"); } } }
fn log_file() -> std::path::PathBuf { std::env::current_exe().map(|p| p.with_file_name("wall.log")).unwrap_or_default() }
/// A short diary next to the program: what the desktop saw and when it had to be built again.
fn note(s: &str) { use std::io::Write; let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }; if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(log_file()) { if f.metadata().map(|m| m.len() < 200_000).unwrap_or(false) { let _ = writeln!(f, "{:02}:{:02}:{:02}.{:03} {s}", t.wHour, t.wMinute, t.wSecond, t.wMilliseconds); } } }
/// Is any piece of the desktop in sight between the open windows?
unsafe fn peeks(w: i32, h: i32) -> bool { (0..40).any(|i| { let r = GetAncestor(WindowFromPoint(POINT { x: w * (2 * (i % 8) + 1) / 16, y: h * (2 * (i / 8) + 1) / 10 }), GA_ROOT); let mut b = [0u16; 16]; let k = GetClassNameW(r, &mut b) as usize; let n = String::from_utf16_lossy(&b[..k]); n == "Progman" || n == "WorkerW" || n == "DaniCatch" }) }
/// While a video or 3D editor is the window in use (work_apps in look.txt changes the list), the graphics card belongs to it.
unsafe fn editing(f: HWND) -> bool { let mut id = 0; GetWindowThreadProcessId(f, Some(&mut id)); let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else { return false }; let mut b = [0u16; 512]; let mut n = 512; let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, windows::core::PWSTR(b.as_mut_ptr()), &mut n).is_ok(); let _ = CloseHandle(p); let s = String::from_utf16_lossy(&b[..n as usize]).to_lowercase(); ok && crate::look::words("work_apps", "resolve, fusion, adobe premiere pro, afterfx, blender, vegas, kdenlive, obs64").iter().any(|w| s.ends_with(&format!("\\{w}.exe"))) }
pub fn game() -> bool { unsafe { see() == See::Game } }
unsafe fn see() -> See {
    let f = GetForegroundWindow(); if f.is_invalid() { return See::Yes; } let mut b = [0u16; 64]; let n = GetClassNameW(f, &mut b) as usize; let c = String::from_utf16_lossy(&b[..n]);
    if ["Progman", "WorkerW", "Shell_TrayWnd"].contains(&c.as_str()) { return See::Yes; }
    let mut r = RECT::default(); let _ = GetWindowRect(f, &mut r); let (w, h) = screen(); if r.left <= 0 && r.top <= 0 && r.right >= w && r.bottom >= h && !IsZoomed(f).as_bool() { return if shell(f) { See::Yes } else { See::Game }; } if IsZoomed(f).as_bool() || !peeks(w, h) || (editing(f) && crate::flag("work")) { See::Covered } else { See::Aside }
}
/// Mouse messages for the calm loop, also while other windows have the focus. Asked for only while the desktop can be seen.
unsafe fn listen_mouse(h: HWND, on: bool) { use windows::Win32::UI::Input::{RegisterRawInputDevices, RAWINPUTDEVICE, RIDEV_INPUTSINK, RIDEV_REMOVE}; let _ = RegisterRawInputDevices(&[RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE }, hwndTarget: if on { h } else { HWND::default() } }], std::mem::size_of::<RAWINPUTDEVICE>() as u32); }
/// Another window came to the front, or one was minimized, restored or moved: the message is enough to wake the loop.
unsafe extern "system" fn woke(_: windows::Win32::UI::Accessibility::HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) { let _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, WPARAM(0), LPARAM(0)); }
/// Simple look: what was on screen at the last picture, to draw only when something is different.
struct Calm { clicks: Vec<(bool, bool)>, keys: (bool, bool), cursor: (i32, i32), zone: bool, front: isize, look: crate::look::Look, minute: u16, seen: See, last: std::time::Instant, soon: Option<std::time::Instant>, later: Option<std::time::Instant> }
impl Calm {
    fn new() -> Calm { Calm { clicks: vec![], keys: (false, false), cursor: (-1, -1), zone: false, front: 0, look: crate::look::get(), minute: 99, seen: See::Game, last: std::time::Instant::now(), soon: None, later: None } }
    /// One look at the mouse, the keys and the clock; draws if needed. Returns how long to sleep, and false when drawing failed.
    unsafe fn step(&mut self, g: &Gfx, s: See, start: std::time::Instant) -> (u32, bool) {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
        let mut c = POINT::default(); let _ = GetCursorPos(&mut c);
        let free = { let r = GetAncestor(WindowFromPoint(c), GA_ROOT); let mut b = [0u16; 16]; let k = GetClassNameW(r, &mut b) as usize; let n = String::from_utf16_lossy(&b[..k]); n == "Progman" || n == "WorkerW" || n == "DaniCatch" };
        let keys = (GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0, GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0);
        let near = |r: D2D_RECT_F| r.right > r.left && c.x as f32 >= r.left - 40.0 && (c.x as f32) < r.right + 40.0 && c.y as f32 >= r.top - 40.0 && (c.y as f32) < r.bottom + 40.0;
        let zone = free && (near(g.dock.borrow().area) || g.widgets.borrow().as_ref().map(|w| near(w.calendar_at)).unwrap_or(false));
        let front = GetForegroundWindow().0 as isize; let look = crate::look::get(); let minute = windows::Win32::System::SystemInformation::GetLocalTime().wMinute; let now = std::time::Instant::now(); let ms = std::time::Duration::from_millis;
        let mut input = keys != self.keys || !self.clicks.is_empty() || ((c.x, c.y) != self.cursor && (zone || self.zone));
        // a moving mouse sends hundreds of messages a second: one picture for every 60 ms of them is plenty
        if input && keys == self.keys && self.clicks.is_empty() && self.last.elapsed() < ms(60) { input = false; self.soon.get_or_insert(now + ms(60)); }
        let other = look != self.look || s != self.seen || front != self.front;
        if other || (input && keys != self.keys) { self.soon = Some(now + ms(60)); }
        // open windows changed: their tiles are listed in the background, so once more a little later
        if front != self.front || s != self.seen { self.later = Some(now + ms(900)); }
        let mut due = input || other || minute != self.minute || self.last.elapsed().as_secs() >= 15;
        for t in [&mut self.soon, &mut self.later] { if t.map(|t| now >= t).unwrap_or(false) { *t = None; due = true; } }
        (self.cursor, self.zone, self.front, self.look, self.minute, self.seen) = ((c.x, c.y), zone, front, look, minute, s);
        let mut ok = true;
        if due {
            let states = if self.clicks.is_empty() { vec![keys] } else { std::mem::take(&mut self.clicks) };
            for k in states { g.dock.borrow_mut().forced = Some(k); if let Some(w) = g.widgets.borrow_mut().as_mut() { w.forced = Some(k.0); }
                let dt = self.last.elapsed().as_secs_f32().min(1.0); self.last = std::time::Instant::now(); ok &= g.draw(0.0, 0.0, (0.0, 0.0), start.elapsed().as_secs_f32(), (c.x as f32, c.y as f32), free, dt).is_ok(); self.keys = k; }
        }
        // nothing to do until something happens; the minute, the cards and the watchman need a look now and then
        let next = [self.soon, self.later].into_iter().flatten().map(|t| t.saturating_duration_since(std::time::Instant::now()).as_millis() as u32 + 1).min().unwrap_or(2000);
        (next.min(2000), ok)
    }
}
/// --calm-shot NAME: the simple look's desktop built and drawn into a window that is never shown; saves the picture and what it costs.
pub fn calm_test(out: &str) -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); let _ = CoInitializeEx(None, COINIT_MULTITHREADED); let inst: HINSTANCE = GetModuleHandleW(None)?.into(); RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("DaniWallTest"), ..Default::default() });
        let size = screen(); let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW, w!("DaniWallTest"), None, WS_POPUP, 0, 0, size.0, size.1, None, None, inst, None)?;
        let g = Gfx::build(h, size, 0.0)?; for i in 0..3 { g.draw(0.0, 0.0, (0.0, 0.0), i as f32, (-1.0, -1.0), false, 0.5)?; std::thread::sleep(std::time::Duration::from_millis(1000)); }
        let cpu = || { let (mut a, mut b, mut k, mut u) = Default::default(); let _ = GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u); let f = |x: FILETIME| (((x.dwHighDateTime as u64) << 32) | x.dwLowDateTime as u64) as f64 / 1e4; f(k) + f(u) };
        let memory = crate::hard::memory(); let c = cpu(); let t = std::time::Instant::now(); for _ in 0..50 { g.draw(0.0, 0.0, (0.0, 0.0), 5.0, (size.0 as f32 / 2.0, size.1 as f32 - 40.0), true, 0.1)?; } let (wall, used) = (t.elapsed().as_secs_f64() * 20.0, (cpu() - c) / 50.0);
        let c = cpu(); let mut calm = Calm::new(); let t = std::time::Instant::now(); let mut steps = 0; while t.elapsed().as_secs() < 30 { let (wait, _) = calm.step(&g, See::Covered, t); steps += 1; std::thread::sleep(std::time::Duration::from_millis(wait as u64)); }
        let idle = (cpu() - c) / 30.0;
        g.draw(0.0, 0.0, (0.0, 0.0), 6.0, (-1.0, -1.0), false, 0.1)?; g.shot(&format!("{out}.bmp"))?;
        let _ = std::fs::write(format!("{out}.txt"), format!("simple {}, {}x{}\n{memory}\none picture: {wall:.1} ms, {used:.1} ms processor\nthe calm loop: {idle:.2} ms processor a second ({steps} looks in 30 s)\n", crate::look::quick(), size.0, size.1));
        drop(g); Ok(())
    }
}
/// `test`: seconds to run and a log file, for measuring.
pub fn run(test: Option<(u64, String)>) -> Result<()> {
    unsafe {
        let _m = CreateMutexW(None, true, w!("DaniWall.One"))?; if GetLastError() == ERROR_ALREADY_EXISTS { return Ok(()); }
        let stop = CreateEventW(None, true, false, w!("DaniWall.Stop"))?; let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); let _ = SetPriorityClass(GetCurrentProcess(), NORMAL_PRIORITY_CLASS);
        let (mut g, mut t, mut last, mut look, mut s, mut n, start): (Option<Gfx>, f32, _, _, _, u32, _) = (None, 0.0, std::time::Instant::now(), std::time::Instant::now(), see(), 0, std::time::Instant::now()); let mut err = String::new();
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED); let quick = crate::look::quick(); let mut calm = Calm::new(); let mut hearing = false; if quick { use windows::Win32::UI::Accessibility::SetWinEventHook; for (a, b) in [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND)] { let _ = SetWinEventHook(a, b, None, Some(woke), 0, 0, WINEVENT_OUTOFCONTEXT); } } let en: Option<IMMDeviceEnumerator> = if quick { None } else { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok() }; let (mut meter, mut dev_at): (Option<IAudioMeterInformation>, Option<std::time::Instant>) = (None, None); let (mut beat, mut fast, mut avg, mut flow, mut mouse) = (0f32, 0f32, 0f32, 0f32, (0f32, 0f32)); let mut size_ok = std::time::Instant::now(); let (mut again, mut was, mut tried) = (false, See::Yes, std::time::Instant::now()); let _ = std::fs::write(log_file(), ""); let (mut moved, mut drawn, mut seen_at) = (std::time::Instant::now(), std::time::Instant::now(), (0i32, 0i32)); let mut next = std::time::Instant::now(); let clock = CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, 0x1F0003).ok(); let mut ready: Option<HANDLE> = None; let mut fails = 0u32;
        let inst: HINSTANCE = GetModuleHandleW(None)?.into(); RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(catcher), hInstance: inst, hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: w!("DaniCatch"), ..Default::default() }); let catch = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("DaniCatch"), None, WS_POPUP, 0, 0, 1, 1, None, None, inst, None)?; SetLayeredWindowAttributes(catch, COLORREF(0), 1, LWA_ALPHA)?; let mut caught = [0i32; 4]; let mut guard = crate::guard::Guard::new();
        loop {
            let mut m = MSG::default(); while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                // simple look: a click on the dock arrives here even when it is shorter than a sleep
                if quick && m.hwnd == catch { match m.message { WM_LBUTTONDOWN => calm.clicks.push((true, false)), WM_RBUTTONDOWN => calm.clicks.push((false, true)), WM_LBUTTONUP | WM_RBUTTONUP => calm.clicks.push((false, false)), _ => {} } }
                DispatchMessageW(&m); } if test.is_none() { guard.look(); }
            if s == See::Game || look.elapsed().as_millis() > if quick { 400 } else { 200 } { s = see(); look = std::time::Instant::now(); }
            // During a game everything stays ready and only the drawing stops, so the desktop is there at once after Alt+Tab.
            // Games change the resolution for a moment on the way out: only a lasting change means building it again.
            let odd = s != See::Game && g.as_ref().map(|g| g.size != screen()).unwrap_or(false); if !odd { size_ok = std::time::Instant::now(); }
            if size_ok.elapsed().as_millis() > 900 || again || g.as_ref().map(|g| !IsWindow(g.h).as_bool() || g.dock.borrow().size != crate::look::get().dock_size()).unwrap_or(false) { again = true; }
            if quick { let want = matches!(s, See::Yes | See::Aside); if want != hearing { hearing = want; listen_mouse(catch, want); } }
            if s != was { note(&format!("{was:?} -> {s:?}, screen {:?}, ready {}", screen(), g.is_some())); was = s; }
            // ready before it is needed: also when a window covers everything at the start
            if s != See::Game && (g.is_none() || (again && tried.elapsed().as_millis() > 400)) { let c = std::time::Instant::now(); tried = c; match Gfx::new(start.elapsed().as_secs_f32()) { Ok(x) => { fails = 0; crate::dock::icons(false); if ready.is_none() { taskbar(true); ready = CreateEventW(None, true, true, w!("DaniWall.Ready")).ok(); } g = Some(x); again = false; size_ok = c; note(&format!("built in {} ms at {:?}", c.elapsed().as_millis(), screen())); } Err(e) => { err = format!("{e:?}"); note(&err); fails += 1; if fails == 4 { g = None; crate::dock::icons(true); if let Some(r) = ready.take() { let _ = CloseHandle(r); taskbar(false); } } if fails > 30 { return Ok(()); } } } }
            // the entrance plays to its end even behind a window, so nothing is still missing when the desktop comes into sight
            let wait = match if s == See::Covered && g.is_some() && tried.elapsed().as_millis() < 3500 { See::Aside } else { s } { See::Yes | See::Aside if quick => { match &g { Some(x) => { let (wait, ok) = calm.step(x, s, start); if !ok { again = true; } wait } None => 400 } }
                See::Yes | See::Aside => {  
                if dev_at.map(|d| d.elapsed().as_secs() > 5).unwrap_or(true) { dev_at = Some(std::time::Instant::now()); meter = en.as_ref().and_then(|e| e.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?.Activate(CLSCTX_ALL, None).ok()); }
                // beat = how much louder than the last second it is, plus a little of the loudness itself: fast up, slow down
                let p = meter.as_ref().and_then(|m| m.GetPeakValue().ok()).unwrap_or(0.0); let step = last.elapsed().as_secs_f32().min(0.1); let q = |k: f32| 1.0 - (-k * step).exp(); avg += (p - avg) * q(1.0); let hit = ((p - avg * 0.75).max(0.0) * 1.5 + p * 0.25).min(1.0); fast += (hit - fast) * if hit > fast { q(16.0) } else { q(3.2) }; beat += (fast * crate::look::get().beat_size() - beat) * q(14.0);
                let mut c = POINT::default(); let _ = GetCursorPos(&mut c); let z = screen(); let want = (c.x as f32 / z.0 as f32 - 0.5, c.y as f32 / z.1 as f32 - 0.5); mouse = (mouse.0 + (want.0 * 2.0 - mouse.0) * q(2.2), mouse.1 + (want.1 * 2.0 - mouse.1) * q(2.2));
                let free = { let r = GetAncestor(WindowFromPoint(c), GA_ROOT); let mut b = [0u16; 16]; let k = GetClassNameW(r, &mut b) as usize; let n = String::from_utf16_lossy(&b[..k]); n == "Progman" || n == "WorkerW" || n == "DaniCatch" };
                // DANI_TEST = "file|time,x,y,open,beat;..." : simulated mouse and pictures at given seconds
                let mut fake = None; if let Ok(e) = std::env::var("DANI_TEST") { let (f, l) = e.split_once('|').unwrap_or(("", "")); let now = start.elapsed().as_secs_f32(); for (i, q) in l.split(';').enumerate() { let v: Vec<f32> = q.split(',').filter_map(|x| x.parse().ok()).collect(); if v.len() == 5 && now < v[0] + 0.05 { c = POINT { x: v[1] as i32, y: v[2] as i32 }; beat = v[4]; if let Some(g) = &g { g.dock.borrow_mut().test(v[3] as i32); } if now > v[0] - 0.02 { fake = Some(format!("{f}{i}.bmp")); } break; } } } let free = free || std::env::var("DANI_TEST").is_ok();
                // battery saver: one picture a second (the clock), full speed again while the mouse is being used on the desktop
                if (c.x, c.y) != seen_at { seen_at = (c.x, c.y); if free { moved = std::time::Instant::now(); } }
                let rest = crate::hard::saver() && moved.elapsed().as_secs() >= 5 && tried.elapsed().as_millis() > 3500 && !g.as_ref().map(|g| g.dock.borrow().busy).unwrap_or(false);
                let dt = last.elapsed().as_secs_f32().min(0.1); flow += (beat - flow) * (1.0 - (-2.5 * dt).exp()); t += dt * (1.0 + flow * 2.6); if let Some(x) = g.as_ref().filter(|_| !rest || drawn.elapsed().as_millis() >= 1000) { drawn = std::time::Instant::now(); n += 1; let bad = x.draw(t, beat, mouse, start.elapsed().as_secs_f32(), (c.x as f32, c.y as f32), free, dt).is_err(); if let Some(f) = fake { if let Err(e) = x.shot(&f) { err = format!("{e:?}"); } } if bad { if !again { note("drawing failed, building again"); } again = true; } } if g.as_ref().map(|g| g.dock.borrow().busy).unwrap_or(false) { 7 } else if g.is_none() { 400 } else if rest { 200 } else { crate::look::get().wait().max(if crate::hard::battery() { 33 } else { 0 }) } } See::Covered => { calm.seen = s; if quick { 500 } else { 150 } } See::Game => { calm.seen = s; if quick { 500 } else { 100 } } };
            last = std::time::Instant::now();
            // a clear window takes the clicks meant for the dock, otherwise the desktop's own menu would open under ours
            { let mut c = POINT::default(); let _ = GetCursorPos(&mut c); let top = { let r = GetAncestor(WindowFromPoint(c), GA_ROOT); let mut b = [0u16; 16]; let k = GetClassNameW(r, &mut b) as usize; let n = String::from_utf16_lossy(&b[..k]); n == "Progman" || n == "WorkerW" || n == "DaniCatch" }; let a = g.as_ref().map(|g| g.dock.borrow().area).unwrap_or_default(); let on = s != See::Game && s != See::Covered && top && c.x as f32 >= a.left && (c.x as f32) < a.right && c.y as f32 >= a.top && (c.y as f32) < a.bottom && a.right > a.left;
              if on { let q = [a.left as i32, a.top as i32, (a.right - a.left) as i32, (a.bottom - a.top) as i32]; if q != caught { caught = q; let _ = SetWindowPos(catch, HWND_TOP, q[0], q[1], q[2], q[3], SWP_NOACTIVATE | SWP_SHOWWINDOW); } } else if caught[2] != 0 { caught = [0; 4]; let _ = ShowWindow(catch, SW_HIDE); } }
            if let Some((sec, f)) = &test { if start.elapsed().as_secs() >= *sec { let _ = std::fs::write(f, format!("{n} pictures in {:.1} s, error: {err}", start.elapsed().as_secs_f32())); crate::dock::icons(true); taskbar(false); return Ok(()); } }
            let _ = HBRUSH::default(); // Even steps on a precise clock: a picture that comes 5 ms early or late is what looks like stutter.
            let now = std::time::Instant::now(); next += std::time::Duration::from_millis(wait as u64); if next < now || wait > 200 || quick { next = now + std::time::Duration::from_millis(if wait > 200 || quick { wait as u64 } else { 1 }); }
            let over = match &clock { Some(c) => { let due = -((next - now).as_nanos() as i64 / 100).max(1); let _ = SetWaitableTimer(*c, &due, 0, None, None, false); if quick { let w = MsgWaitForMultipleObjects(Some(&[stop, *c]), false, 5000, QS_ALLINPUT); if w.0 == WAIT_OBJECT_0.0 + 2 { std::thread::sleep(std::time::Duration::from_millis(12)); } w == WAIT_OBJECT_0 } else { WaitForMultipleObjects(&[stop, *c], false, 5000) == WAIT_OBJECT_0 } } None => WaitForSingleObject(stop, wait) == WAIT_OBJECT_0 }; if over { crate::dock::icons(true); taskbar(false); return Ok(()); }
        }
    }
}
/// Ends a running wallpaper.
pub fn stop() { unsafe { if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, w!("DaniWall.Stop")) { let _ = SetEvent(e); } } }
