//! Our own volume pill above the dock and our own notification cards top right.
//! While neither is on screen there is no graphics device, no drawing and no timer: Windows tells us about changes.
use std::{cell::RefCell, collections::HashSet, sync::{atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed}, mpsc, Mutex}, time::{Duration, Instant}};
use windows::core::{implement, w, Result, PCWSTR};
use windows::Foundation::{Numerics::Matrix3x2, TypedEventHandler};
use windows::UI::Notifications::{Management::*, *};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dwm::DwmFlush, Dxgi::{Common::*, DXGI_PRESENT}, Gdi::*};
use windows::Win32::Media::Audio::{*, Endpoints::*};
use windows::Win32::System::{Com::*, LibraryLoader::GetModuleHandleW};
use windows::Win32::UI::{HiDpi::*, Shell::PropertiesSystem::PROPERTYKEY, WindowsAndMessaging::*};
use crate::start::G;

const VOL: u32 = WM_APP + 41; const DEVICE: u32 = WM_APP + 42; const NEWS: u32 = WM_APP + 43; const CONFIG: u32 = WM_APP + 44; const KEY: u32 = WM_APP + 45;
const PW: f32 = 300.0; const PH: f32 = 60.0; const PM: f32 = 20.0; const PILL_STAYS: f32 = 1.4;
const CW: f32 = 360.0; const CH: f32 = 106.0; const CM: f32 = 14.0; const GAP: f32 = 10.0; const MOST: usize = 3; const CARD_STAYS: f32 = 6.0;

/// On or off in look.txt. Unlike crate::flag the answer for a missing line is chosen by the caller: the cards must be off until asked for.
fn on(k: &str, or: bool) -> bool { std::fs::read_to_string(crate::conf()).unwrap_or_default().lines().find_map(|l| match l.trim().strip_prefix(k)?.strip_prefix('=')? { "0" => Some(false), "1" => Some(true), _ => None }).unwrap_or(or) }
pub fn toasts_on() -> bool { on("toasts", false) }
unsafe fn post(h: isize, m: u32) { let _ = PostMessageW(HWND(h as _), m, WPARAM(0), LPARAM(0)); }

// Both listeners are called on threads of the sound system: they only post a message, so no state is shared and nothing can block or deadlock there.
#[implement(IAudioEndpointVolumeCallback)] struct Loud(isize);
impl IAudioEndpointVolumeCallback_Impl for Loud_Impl { fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> { unsafe { post(self.0, VOL); } Ok(()) } }
#[implement(IMMNotificationClient)] struct Devices(isize);
impl IMMNotificationClient_Impl for Devices_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> { Ok(()) }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> { if flow == eRender && role == eMultimedia { unsafe { post(self.0, DEVICE); } } Ok(()) }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> { Ok(()) }
}

/// Text in here comes from other programs and web pages: it is only ever drawn.
struct Toast { id: u32, app: String, aumid: String, title: String, body: String, icon: Option<(u32, Vec<u8>)> }
struct Card { t: Toast, h: f32, img: Option<ID2D1Bitmap>, k: f32, v: f32, y: f32, left: f32, stamp: Instant, leaving: bool }
/// New notifications on their way to the window. GEN changes when the reader is switched off, so a late one cannot slip in.
/// Set while the pill is wanted: then the keyboard hook hands us the volume keys, so that Windows' own indicator stays away.
static KEYS: AtomicIsize = AtomicIsize::new(0);
pub fn wants_keys() -> bool { KEYS.load(Relaxed) != 0 }
/// 0xAD mute, 0xAE down, 0xAF up. False: not ours, let Windows have the key.
pub fn key(vk: u32, down: bool) -> bool { let h = KEYS.load(Relaxed); if h == 0 || !(0xAD..=0xAF).contains(&vk) { return false; } if down { unsafe { let _ = PostMessageW(HWND(h as _), KEY, WPARAM(vk as usize), LPARAM(0)); } } true }
static FRESH: Mutex<Vec<Toast>> = Mutex::new(Vec::new()); static GEN: AtomicU32 = AtomicU32::new(0);
enum Msg { Look, Stop }

fn clean(s: &str) -> String { s.chars().take(240).map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string() }
fn read_toast(n: &UserNotification) -> Result<Option<Toast>> {
    let a = n.AppInfo()?; let app = clean(&a.DisplayInfo()?.DisplayName()?.to_string()); let aumid = a.AppUserModelId()?.to_string(); let b = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;
    let mut t: Vec<String> = b.GetTextElements()?.into_iter().filter_map(|t| t.Text().ok().map(|s| clean(&s.to_string()))).filter(|s| !s.is_empty()).collect(); if t.is_empty() { return Ok(None); }
    let title = t.remove(0); Ok(Some(Toast { id: n.Id()?, app, aumid, title, body: t.join(" "), icon: None }))
}
/// Its own thread in the multithreaded apartment, because waiting for WinRT answers is not allowed on a window's single-threaded one.
/// Asks to be told about changes; Windows may refuse that to a program without a package, then it looks once a second.
unsafe fn reader(tx: mpsc::Sender<Msg>, rx: mpsc::Receiver<Msg>, h: isize, mine: u32) -> Result<()> {
    let l = UserNotificationListener::Current()?; if l.RequestAccessAsync()?.get()? != UserNotificationListenerAccessStatus::Allowed { return Ok(()); }
    let token = l.NotificationChanged(&TypedEventHandler::<UserNotificationListener, UserNotificationChangedEventArgs>::new(move |_, _| { let _ = tx.send(Msg::Look); Ok(()) })).ok();
    let mut known: Option<HashSet<u32>> = None; // what is there at the start is not news
    loop {
        if let Ok(all) = l.GetNotificationsAsync(NotificationKinds::Toast).and_then(|a| a.get()) {
            let mut now = HashSet::new(); let mut new = vec![];
            for n in all { let Ok(id) = n.Id() else { continue }; now.insert(id); if known.as_ref().map(|k| !k.contains(&id)).unwrap_or(false) { new.push((n.CreationTime().map(|t| t.UniversalTime).unwrap_or(0), n)); } }
            known = Some(now); new.sort_by_key(|n| n.0); let skip = new.len().saturating_sub(MOST);
            let mut out = vec![]; for (_, n) in new.into_iter().skip(skip) { if let Ok(Some(mut t)) = read_toast(&n) { t.icon = crate::dock::pixels(std::path::Path::new(&format!("shell:AppsFolder\\{}", t.aumid)), 48).ok(); out.push(t); } }
            if !out.is_empty() { if let Ok(mut q) = FRESH.lock() { if GEN.load(Relaxed) == mine { q.extend(out); post(h, NEWS); } } }
        }
        let m = if token.is_some() && known.is_some() { rx.recv().ok() } else { match rx.recv_timeout(Duration::from_millis(1000)) { Ok(m) => Some(m), Err(mpsc::RecvTimeoutError::Timeout) => Some(Msg::Look), Err(_) => None } };
        if !matches!(m, Some(Msg::Look)) { break; }
    }
    if let Some(t) = token { let _ = l.RemoveNotificationChanged(t); } Ok(())
}

struct St {
    pill: HWND, stack: HWND, dw: IDWriteFactory, f: Vec<IDWriteTextFormat>,
    // volume
    en: Option<IMMDeviceEnumerator>, end: Option<IAudioEndpointVolume>, cb: IAudioEndpointVolumeCallback, watching: bool, ticks: u32,
    vol: Option<(u32, bool)>, since: Instant, open: bool, k: f32, v: f32, last: Instant, pg: Option<G>, ps: f32, dirty: bool,
    // cards, newest first
    cards: Vec<Card>, cg: Option<G>, cs: f32, over: Option<(u32, bool)>, press: Option<(u32, bool)>, region: Vec<[i32; 4]>, redraw: bool, notes: Option<mpsc::Sender<Msg>>, ticking: bool,
}
thread_local!(static S: RefCell<Option<St>> = const { RefCell::new(None) });
fn with<R>(f: impl FnOnce(&mut St) -> R) -> Option<R> { S.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f))) }
fn rc(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F { D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h } }
/// A damped spring from where it is towards `to`; false once it has arrived.
fn spring(k: &mut f32, v: &mut f32, to: f32, dt: f32, (st, da): (f32, f32)) -> bool { if crate::look::quick() { *k = to; *v = 0.0; return false; } for _ in 0..8 { let q = dt / 8.0; *v += ((to - *k) * st - *v * da) * q; *k += *v * q; } if (*k - to).abs() < 0.003 && v.abs() < 0.03 { *k = to; *v = 0.0; } *k != to }
unsafe fn work_area() -> RECT { let mut a = RECT::default(); let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut a as *mut _ as _), Default::default()); a }

// ---------- drawing ----------
unsafe fn brush(g: &G, rgb: u32, a: f32) -> &ID2D1SolidColorBrush { let q = |s: u32| ((rgb >> s) & 255) as f32 / 255.0; g.br.SetColor(&D2D1_COLOR_F { r: q(16), g: q(8), b: q(0), a }); &g.br }
unsafe fn round(g: &G, r: D2D_RECT_F, q: f32, rgb: u32, a: f32) { g.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: q, radiusY: q }, brush(g, rgb, a)); }
unsafe fn text(g: &G, s: &str, f: &IDWriteTextFormat, r: D2D_RECT_F, rgb: u32, a: f32) { let u: Vec<u16> = s.encode_utf16().collect(); g.rt.DrawText(&u, f, &r, brush(g, rgb, a), D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL); }
/// The same glass as the panel: soft shadow, the theme's two window colours, a thin light edge.
unsafe fn glass(g: &G, r: D2D_RECT_F, q: f32, soft: f32, alpha: f32) -> Result<()> {
    for i in 1..=10 { let e = i as f32 * soft; round(g, D2D_RECT_F { left: r.left - e, top: r.top - e + soft, right: r.right + e, bottom: r.bottom + e + soft }, q + e, 0x000005, 0.026 * alpha); }
    let st = |position, i, by| { let p = crate::look::pane(i, by); D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: p[0], g: p[1], b: p[2], a: 0.985 } } };
    let sc = g.rt.CreateGradientStopCollection(&[st(0.0, 0, 1.38), st(1.0, 1, 1.05)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
    let lg = g.rt.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: D2D_POINT_2F { x: r.left, y: r.top }, endPoint: D2D_POINT_2F { x: r.left + (r.right - r.left) * 0.4, y: r.bottom } }, None, &sc)?;
    lg.SetOpacity(alpha); let rr = D2D1_ROUNDED_RECT { rect: r, radiusX: q, radiusY: q }; g.rt.FillRoundedRectangle(&rr, &lg); g.rt.DrawRoundedRectangle(&rr, brush(g, 0xFFFFFF, 0.16 * alpha), 1.0, None); Ok(())
}

impl St {
    unsafe fn new(pill: HWND, stack: HWND) -> Result<St> {
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?; let (ui, ic) = (w!("Segoe UI Variable Text"), w!("Segoe Fluent Icons")); let (l, c, r) = (DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_TRAILING); let (n, b) = (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD);
        let mk = |fam: PCWSTR, wt, size, al| -> Result<IDWriteTextFormat> { let f = dw.CreateTextFormat(fam, None, wt, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us"))?; f.SetTextAlignment(al)?; f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?; f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?; let e = dw.CreateEllipsisTrimmingSign(&f)?; f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &e)?; Ok(f) };
        // 0 title, 1 app name, 2 message (two lines), 3 big icon, 4 small icon, 5 percentage
        let f = vec![mk(ui, b, 14.0, l)?, mk(ui, n, 12.5, l)?, mk(ui, n, 13.0, l)?, mk(ic, n, 20.0, c)?, mk(ic, n, 11.0, c)?, mk(ui, b, 14.5, r)?];
        f[2].SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?; f[2].SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?; f[2].SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, 18.0, 14.0)?;
        let cb: IAudioEndpointVolumeCallback = Loud(pill.0 as isize).into(); let now = Instant::now();
        Ok(St { pill, stack, dw, f, en: CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok(), end: None, cb, watching: false, ticks: 0, vol: None, since: now, open: false, k: 0.0, v: 0.0, last: now, pg: None, ps: 1.0, dirty: false, cards: vec![], cg: None, cs: 1.0, over: None, press: None, region: vec![], redraw: false, notes: None, ticking: false })
    }

    // ---------- volume ----------
    /// Listens to the default output of the moment. The first value is only remembered, never shown.
    unsafe fn bind(&mut self) {
        if let (Some(e), true) = (&self.end, self.watching) { let _ = e.UnregisterControlChangeNotify(&self.cb); }
        self.end = self.en.as_ref().and_then(|e| e.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?.Activate(CLSCTX_ALL, None).ok());
        self.watching = self.end.as_ref().map(|e| e.RegisterControlChangeNotify(&self.cb).is_ok()).unwrap_or(false);
        self.vol = self.level(); self.config();
    }
    unsafe fn level(&self) -> Option<(u32, bool)> { let e = self.end.as_ref()?; Some(((e.GetMasterVolumeLevelScalar().ok()? * 100.0).round() as u32, e.GetMute().ok()?.as_bool())) }
    unsafe fn changed(&mut self) {
        let new = self.level(); if new.is_none() || new == self.vol { return; } let had = self.vol.is_some(); self.vol = new;
        self.config(); if had && on("volume", true) && !crate::wall::game() { self.since = Instant::now(); if !self.open { self.open = true; self.last = self.since; } self.dirty = true; }
    }
    /// Two percent a step like Windows does, and the pill also shows when the end is reached.
    unsafe fn press_key(&mut self, vk: u32) {
        let Some(e) = &self.end else { return }; let me = std::ptr::null(); let Some((v, mute)) = self.level() else { return };
        if vk == 0xAD { let _ = e.SetMute(!mute, me); } else { let to = if vk == 0xAF { v + 2 } else { v.saturating_sub(2) }.min(100); let _ = e.SetMasterVolumeLevelScalar(to as f32 / 100.0, me); if mute && vk == 0xAF { let _ = e.SetMute(false, me); } }
        self.vol = Some((101, false)); self.changed();
    }
    unsafe fn draw_pill(&self) -> Result<()> {
        let Some(g) = &self.pg else { return Ok(()) }; let (v, mute) = self.vol.unwrap_or((0, false));
        g.rt.BeginDraw(); g.rt.Clear(Some(&D2D1_COLOR_F::default())); g.rt.SetTransform(&Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: PM, M32: PM });
        glass(g, rc(0.0, 0.0, PW, PH), PH / 2.0, 1.6, 1.0)?;
        let icon = rc(12.0, 12.0, 36.0, 36.0); if mute { round(g, icon, 18.0, 0xE0566B, 0.95); }
        text(g, if mute { "\u{E74F}" } else if v == 0 { "\u{E992}" } else if v < 34 { "\u{E993}" } else if v < 67 { "\u{E994}" } else { "\u{E995}" }, &self.f[3], icon, 0xFFFFFF, 1.0);
        let (x, w) = (60.0, 168.0); round(g, rc(x, 26.5, w, 7.0), 3.5, 0xFFFFFF, 0.16);
        if v > 0 { let fw = (w * v.min(100) as f32 / 100.0).max(7.0); round(g, rc(x, 26.5, fw, 7.0), 3.5, if mute { 0xFFFFFF } else { crate::look::accent() }, if mute { 0.3 } else { 1.0 }); if !mute { round(g, rc(x + fw - 7.0, 26.5, 7.0, 7.0), 3.5, 0xFFFFFF, 0.9); } }
        text(g, &format!("{v}%"), &self.f[5], rc(232.0, 0.0, 50.0, PH), 0xFFFFFF, if mute { 0.55 } else { 1.0 });
        g.rt.EndDraw(None, None)?; g.sc.Present(0, DXGI_PRESENT(0)).ok()
    }
    unsafe fn make_pill(&mut self) -> Result<()> {
        self.ps = GetDpiForWindow(self.pill).max(96) as f32 / 96.0; let s = self.ps; let (w, h) = (((PW + 2.0 * PM) * s) as i32, ((PH + 2.0 * PM) * s) as i32);
        // just above where the dock sits (it grows with the screen's height and its own size setting), and never under the Windows bar
        let (cw, ch) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)); let dock = ch as f32 - 98.0 * ch as f32 / 1080.0 * crate::look::get().dock_size(); let low = dock.min(work_area().bottom as f32 - 12.0 * s);
        let _ = SetWindowPos(self.pill, HWND_TOPMOST, (cw - w) / 2, (low - (PH + PM) * s) as i32, w, h, SWP_NOACTIVATE);
        self.pg = Some(G::new(self.pill, (w as u32, h as u32), s)?); Ok(())
    }
    unsafe fn hide_pill(&mut self) { let _ = ShowWindow(self.pill, SW_HIDE); self.pg = None; self.open = false; self.k = 0.0; self.v = 0.0; }
    /// True while it is moving.
    unsafe fn pill_step(&mut self, dt: f32, game: bool) -> bool {
        if !self.open && self.pg.is_none() { return false; }
        if game { self.hide_pill(); return false; }
        if self.open && self.since.elapsed().as_secs_f32() > PILL_STAYS { self.open = false; }
        let to = self.open as u8 as f32; let moving = spring(&mut self.k, &mut self.v, to, dt, if self.open { (420.0, 34.0) } else { (170.0, 26.0) });
        if !self.open && self.k < 0.02 { self.hide_pill(); return false; }
        if self.pg.is_none() { if self.make_pill().is_err() { self.hide_pill(); return false; } self.dirty = true; }
        if std::mem::take(&mut self.dirty) && self.draw_pill().is_err() { self.hide_pill(); return false; }
        if let Some(g) = &self.pg { let _ = g.fx.SetOpacity2(self.k.clamp(0.0, 1.0)); let _ = g.vi.SetTransform2(&Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: (1.0 - self.k) * 14.0 * self.ps }); let _ = g.dc.Commit(); }
        if !IsWindowVisible(self.pill).as_bool() { let _ = ShowWindow(self.pill, SW_SHOWNOACTIVATE); }
        moving
    }

    // ---------- notification cards ----------
    unsafe fn config(&mut self) {
        KEYS.store(if on("volume", true) && self.end.is_some() { self.pill.0 as isize } else { 0 }, Relaxed);
        match (toasts_on(), self.notes.is_some()) {
            (true, false) => { let (tx, rx) = mpsc::channel(); let (t2, h, mine) = (tx.clone(), self.pill.0 as isize, GEN.load(Relaxed)); std::thread::spawn(move || { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); let _ = reader(t2, rx, h, mine); CoUninitialize(); }); self.notes = Some(tx); }
            (false, true) => { if let Some(tx) = self.notes.take() { let _ = tx.send(Msg::Stop); } if let Ok(mut q) = FRESH.lock() { GEN.fetch_add(1, Relaxed); q.clear(); } self.cards.clear(); }
            _ => {}
        }
    }
    /// Lines the message needs (0 to 2), so that a short card is not half empty.
    unsafe fn height(&self, body: &str) -> f32 { if body.is_empty() { return 68.0; } let u: Vec<u16> = body.encode_utf16().collect(); let mut m = DWRITE_TEXT_METRICS::default(); let lines = self.dw.CreateTextLayout(&u, &self.f[2], CW - 28.0, 1000.0).and_then(|l| l.GetMetrics(&mut m)).map(|_| m.lineCount.clamp(1, 2)).unwrap_or(2); 70.0 + 18.0 * lines as f32 }
    unsafe fn add(&mut self, t: Toast) {
        // room is made by the oldest card that the mouse is not on
        while self.cards.len() >= MOST { let i = self.cards.iter().rposition(|c| Some(c.t.id) != self.over.map(|o| o.0)).unwrap_or(self.cards.len() - 1); self.cards.remove(i); }
        let h = self.height(&t.body); self.cards.insert(0, Card { t, h, img: None, k: 0.0, v: 0.0, y: 0.0, left: CARD_STAYS, stamp: Instant::now(), leaving: false }); self.redraw = true;
    }
    unsafe fn take(&mut self) { let new = FRESH.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default(); if self.notes.is_none() || crate::wall::game() { return; } for t in new { self.add(t); } }
    /// Card and whether the point is on its X; the point is in card units from the window's corner.
    fn hit(&self, x: f32, y: f32) -> Option<(u32, bool)> { let (x, y) = (x - CM, y - CM); self.cards.iter().find(|c| !c.leaving && x >= 0.0 && x < CW && y >= c.y && y < c.y + c.h).map(|c| (c.t.id, x >= CW - 38.0 && y < c.y + 36.0)) }
    unsafe fn at(&self, l: LPARAM) -> Option<(u32, bool)> { self.hit((l.0 & 0xffff) as i16 as f32 / self.cs, ((l.0 >> 16) & 0xffff) as i16 as f32 / self.cs) }
    unsafe fn click(&mut self, (id, close): (u32, bool)) {
        let Some(c) = self.cards.iter_mut().find(|c| c.t.id == id) else { return }; c.leaving = true; self.redraw = true;
        // the app's name in Windows' own list, never anything out of the message
        if !close { crate::dock::run(std::path::Path::new(&format!("shell:AppsFolder\\{}", c.t.aumid))); }
    }
    unsafe fn draw_cards(&mut self) -> Result<()> {
        let Some(g) = &self.cg else { return Ok(()) };
        for c in &mut self.cards { if c.img.is_none() { if let Some((n, v)) = &c.t.icon { c.img = g.rt.CreateBitmap(D2D_SIZE_U { width: *n, height: *n }, Some(v.as_ptr() as _), n * 4, &D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 }).ok(); } } }
        g.rt.BeginDraw(); g.rt.Clear(Some(&D2D1_COLOR_F::default()));
        for c in self.cards.iter().rev() {
            let a = c.k.clamp(0.0, 1.0); g.rt.SetTransform(&Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: CM + (1.0 - c.k) * 60.0, M32: CM + c.y });
            let over = self.over.filter(|o| o.0 == c.t.id);
            glass(g, rc(0.0, 0.0, CW, c.h), 18.0, 0.75, a)?; if over.is_some() { round(g, rc(0.0, 0.0, CW, c.h), 18.0, 0xFFFFFF, 0.05 * a); }
            if let Some(b) = &c.img { g.rt.DrawBitmap(b, Some(&rc(14.0, 11.0, 18.0, 18.0)), a, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None); } else { text(g, "\u{EA8F}", &self.f[4], rc(13.0, 10.0, 20.0, 20.0), 0xFFFFFF, 0.8 * a); }
            text(g, &c.t.app, &self.f[1], rc(40.0, 9.0, CW - 82.0, 22.0), 0xFFFFFF, 0.68 * a);
            let x = rc(CW - 34.0, 8.0, 24.0, 24.0); if over.map(|o| o.1).unwrap_or(false) { round(g, x, 12.0, 0xFFFFFF, 0.18 * a); } text(g, "\u{E711}", &self.f[4], x, 0xFFFFFF, if over.is_some() { a } else { 0.6 * a });
            text(g, &c.t.title, &self.f[0], rc(14.0, 34.0, CW - 28.0, 22.0), 0xFFFFFF, a);
            if !c.t.body.is_empty() { text(g, &c.t.body, &self.f[2], rc(14.0, 58.0, CW - 28.0, c.h - 70.0), 0xFFFFFF, 0.75 * a); }
        }
        g.rt.EndDraw(None, None)?; g.sc.Present(0, DXGI_PRESENT(0)).ok()
    }
    unsafe fn make_cards(&mut self) -> Result<()> {
        self.cs = GetDpiForWindow(self.stack).max(96) as f32 / 96.0; let s = self.cs; let (w, h) = (((CW + 2.0 * CM) * s) as i32, ((MOST as f32 * (CH + GAP) + 2.0 * CM) * s) as i32);
        let a = work_area(); let _ = SetWindowPos(self.stack, HWND_TOPMOST, a.right - w, a.top, w, h, SWP_NOACTIVATE);
        for c in &mut self.cards { c.img = None; } self.region.clear(); self.cg = Some(G::new(self.stack, (w as u32, h as u32), s)?); Ok(())
    }
    unsafe fn hide_cards(&mut self) { let _ = ShowWindow(self.stack, SW_HIDE); self.cg = None; self.cards.clear(); self.region.clear(); self.over = None; self.press = None; }
    /// Only the cards themselves catch the mouse; everything between and around them stays with the program underneath.
    unsafe fn cut(&mut self) {
        let s = self.cs; let right = ((CW + 2.0 * CM) * s) as i32;
        let now: Vec<[i32; 4]> = self.cards.iter().map(|c| [((CM - 8.0 + (1.0 - c.k).max(0.0) * 60.0) * s) as i32, ((CM + c.y - 8.0) * s) as i32, right, ((CM + c.y + c.h + 9.0) * s) as i32]).collect();
        if now == self.region { return; }
        let all = CreateRectRgn(0, 0, 0, 0); for r in &now { let one = CreateRectRgn(r[0], r[1], r[2], r[3]); let _ = CombineRgn(all, all, one, RGN_OR); let _ = DeleteObject(one); }
        SetWindowRgn(self.stack, all, false); self.region = now; // Windows owns the region from here on
    }
    unsafe fn cards_step(&mut self, dt: f32, game: bool) -> bool {
        if game || self.cards.is_empty() { if self.cg.is_some() || !self.cards.is_empty() { self.hide_cards(); } return false; }
        let mut p = POINT::default(); let _ = GetCursorPos(&mut p); let over = if IsWindowVisible(self.stack).as_bool() && WindowFromPoint(p) == self.stack { let _ = ScreenToClient(self.stack, &mut p); self.hit(p.x as f32 / self.cs, p.y as f32 / self.cs) } else { None };
        if over != self.over { self.over = over; self.redraw = true; }
        let mut moving = false; let mut slot = 0.0; let q = if crate::look::quick() { 1.0 } else { 1.0 - (-18.0 * dt).exp() };
        for c in &mut self.cards {
            let passed = c.stamp.elapsed().as_secs_f32(); c.stamp = Instant::now(); if over.map(|o| o.0) != Some(c.t.id) { c.left -= passed; } if c.left <= 0.0 { c.leaving = true; }
            moving |= spring(&mut c.k, &mut c.v, if c.leaving { 0.0 } else { 1.0 }, dt, if c.leaving { (260.0, 32.0) } else { (330.0, 30.0) });
            if !c.leaving { if (slot - c.y).abs() > 0.5 { c.y += (slot - c.y) * q; moving = true; } else { c.y = slot; } slot += c.h + GAP; }
        }
        self.cards.retain(|c| !(c.leaving && c.k < 0.02)); if self.cards.is_empty() { self.hide_cards(); return false; }
        if self.cg.is_none() { if self.make_cards().is_err() { self.hide_cards(); return false; } self.redraw = true; }
        if std::mem::take(&mut self.redraw) || moving { if self.draw_cards().is_err() { self.hide_cards(); return false; } }
        self.cut();
        if !IsWindowVisible(self.stack).as_bool() { let _ = ShowWindow(self.stack, SW_SHOWNOACTIVATE); }
        moving
    }

    /// Called after every message. True while something moves (then one picture per screen refresh).
    unsafe fn step(&mut self) -> bool {
        let dt = self.last.elapsed().as_secs_f32().min(0.05); self.last = Instant::now();
        if !self.open && self.pg.is_none() && self.cards.is_empty() && self.cg.is_none() { self.tick(false); return false; }
        let game = crate::wall::game(); let a = self.pill_step(dt, game); let b = self.cards_step(dt, game);
        self.tick(self.open || self.pg.is_some() || !self.cards.is_empty()); a || b
    }
    /// A slow tick only while something is on screen: to let it leave, and to notice a game or the mouse moving away.
    unsafe fn tick(&mut self, want: bool) { if want == self.ticking { return; } self.ticking = want; if want { SetTimer(self.pill, 1, 100, None); } else { let _ = KillTimer(self.pill, 1); } }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        VOL => { with(|s| s.changed()); }
        DEVICE => { with(|s| s.bind()); }
        KEY => { with(|s| s.press_key(w.0 as u32)); }
        NEWS => { with(|s| s.take()); }
        CONFIG => { with(|s| { s.config(); if !on("volume", true) { s.hide_pill(); } }); }
        // timer 2 only exists when Windows would not tell us about changes
        WM_TIMER => { if w.0 == 2 { with(|s| { s.ticks = s.ticks.wrapping_add(1); s.changed(); if s.ticks % 20 == 0 { s.bind(); } }); } }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => { SetCursor(LoadCursorW(None, IDC_HAND).unwrap_or_default()); return LRESULT(1); }
        WM_MOUSEMOVE => {}
        WM_LBUTTONDOWN => { with(|s| { if h == s.stack { s.press = s.at(l); } }); }
        WM_LBUTTONUP => { with(|s| { if h == s.stack { let a = s.at(l); if let Some(p) = s.press.take() { if a == Some(p) { s.click(p); } } } }); }
        WM_CLOSE => {}
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
/// The pill lets every click through; the card window takes clicks but never the focus.
unsafe fn windows_new(class: PCWSTR) -> Result<(HWND, HWND)> {
    let inst: HINSTANCE = GetModuleHandleW(None)?.into(); RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class, ..Default::default() });
    let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
    let pill = CreateWindowExW(ex | WS_EX_LAYERED | WS_EX_TRANSPARENT, class, w!("DaniVolume"), WS_POPUP, 0, 0, 10, 10, None, None, inst, None)?; SetLayeredWindowAttributes(pill, COLORREF(0), 255, LWA_ALPHA)?;
    let stack = CreateWindowExW(ex, class, w!("DaniToasts"), WS_POPUP, 0, 0, 10, 10, None, None, inst, None)?; Ok((pill, stack))
}
unsafe fn run() -> Result<()> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let (pill, stack) = windows_new(w!("DaniFlyout"))?; let st = St::new(pill, stack)?; let en = st.en.clone(); S.with(|x| *x.borrow_mut() = Some(st));
    let client: IMMNotificationClient = Devices(pill.0 as isize).into(); let told = en.as_ref().map(|e| e.RegisterEndpointNotificationCallback(&client).is_ok()).unwrap_or(false);
    with(|s| { s.bind(); if !told || (s.end.is_some() && !s.watching) { SetTimer(s.pill, 2, 250, None); } s.config(); });
    let mut m = MSG::default(); let mut moving = false;
    loop {
        if !moving { if !GetMessageW(&mut m, None, 0, 0).as_bool() { return Ok(()); } DispatchMessageW(&m); }
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { if m.message == WM_QUIT { return Ok(()); } DispatchMessageW(&m); }
        moving = with(|s| s.step()).unwrap_or(false);
        if moving && DwmFlush().is_err() { std::thread::sleep(Duration::from_millis(16)); }
    }
}
/// Its own thread; nothing is shown until the volume changes or a notification arrives.
pub fn spawn() { std::thread::spawn(|| unsafe { let _ = run(); }); }
/// A switch in look.txt was changed.
pub fn follow() { unsafe { if let Ok(h) = FindWindowW(w!("DaniFlyout"), w!("DaniVolume")) { post(h.0 as isize, CONFIG); } } }

pub fn hold() -> Result<()> { unsafe { let (pill, stack) = windows_new(w!("DaniFlyoutTest"))?; let s = St::new(pill, stack)?; S.with(|x| *x.borrow_mut() = Some(s)); } Ok(()) }
/// --flyout-shot NAME: pictures of both with made-up content, drawn without showing a window. Changes nothing.
pub fn test(out: &str) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED); let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let (pill, stack) = windows_new(w!("DaniFlyoutTest"))?; let mut s = St::new(pill, stack)?; let mut log = String::new();
        let c = Instant::now(); s.bind(); log += &format!("volume {:?}, told about changes {}, bind {:.1} ms\n", s.vol, s.watching, c.elapsed().as_secs_f32() * 1000.0);
        if let Some(e) = &s.end { let _ = e.UnregisterControlChangeNotify(&s.cb); }
        let c = Instant::now(); s.make_pill()?; log += &format!("pill device {:.1} ms\n", c.elapsed().as_secs_f32() * 1000.0);
        for (name, v) in [("volume", (64, false)), ("muted", (64, true)), ("full", (100, false))] { s.vol = Some(v); let c = Instant::now(); for _ in 0..10 { s.draw_pill()?; } log += &format!("{name}: {:.2} ms a picture\n", c.elapsed().as_secs_f32() * 100.0); let g = s.pg.as_ref().unwrap(); crate::wall::grab(&g.ctx, &g.sc, &format!("{out}-{name}.bmp"))?; }
        let icon = crate::dock::pixels(std::path::Path::new("C:\\Windows\\explorer.exe"), 48).ok();
        for (id, app, title, body, icon) in [(1, "Calendar", "Maths homework", "", None), (2, "Discord", "Alex", "see you at 8", icon.clone()), (3, "An application with a really very long name that cannot fit", "A very long title that has to end in three dots because the card is not wide enough", "This message is long on purpose: it needs more than the two lines a card has, so the second line must end cleanly and nothing may peek out underneath it, not even a sliver.", icon)] { s.add(Toast { id, app: app.into(), aumid: String::new(), title: title.into(), body: body.into(), icon }); }
        let mut y = 0.0; for c in &mut s.cards { c.k = 1.0; c.y = y; y += c.h + GAP; } s.over = Some((2, true));
        let c = Instant::now(); s.make_cards()?; log += &format!("card device {:.1} ms\n", c.elapsed().as_secs_f32() * 1000.0);
        let c = Instant::now(); for _ in 0..10 { s.draw_cards()?; } log += &format!("toasts: {:.2} ms a picture\n", c.elapsed().as_secs_f32() * 100.0); let g = s.cg.as_ref().unwrap(); crate::wall::grab(&g.ctx, &g.sc, &format!("{out}-toasts.bmp"))?;
        // does Windows tell a program without a package about new notifications, or must it look itself?
        let events = (|| -> Result<String> { let l = UserNotificationListener::Current()?; let access = l.RequestAccessAsync()?.get()?; Ok(match l.NotificationChanged(&TypedEventHandler::<UserNotificationListener, UserNotificationChangedEventArgs>::new(|_, _| Ok(()))) { Ok(t) => { let _ = l.RemoveNotificationChanged(t); format!("access {}, change event accepted", access.0) } Err(e) => format!("access {}, change event refused ({:#x}): looks once a second", access.0, e.code().0) }) })();
        log += &format!("notifications: {}\n", events.unwrap_or_else(|e| format!("not readable: {e}")));
        // the real program drops the device every time: what does the next appearance cost?
        s.pg = None; s.cg = None; let c = Instant::now(); s.make_pill()?; log += &format!("pill device again, after all were dropped {:.1} ms\n", c.elapsed().as_secs_f32() * 1000.0); s.pg = None;
        // what one look costs while the cards are switched on (only counted, nothing is kept)
        let look = || -> Result<usize> { let l = UserNotificationListener::Current()?; let mut n = 0; for _ in 0..20 { n = l.GetNotificationsAsync(NotificationKinds::Toast)?.get()?.into_iter().count(); } Ok(n) }; let c = Instant::now(); if let Ok(n) = look() { log += &format!("one look: {:.2} ms with {n} notifications in the list\n", c.elapsed().as_secs_f32() * 50.0); }
        let _ = std::fs::write(format!("{out}.txt"), log); Ok(())
    }
}
