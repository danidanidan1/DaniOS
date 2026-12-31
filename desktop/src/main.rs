//! Dani Mixer: a panel next to the clock, like the Windows 11 volume panel. Volume of every app, groups (Game / Music / Chat), whole PC, microphone, a balance slider and keys that work inside games.
//! No timers and no drawing while the window is closed: it then only waits for a key.
#![windows_subsystem = "windows"]
mod audio;
mod bar;
mod basic;
mod dock;
mod flyout;
mod front;
mod guard;
mod hard;
mod lock;
mod look;
mod panel;
mod settings;
mod start;
mod wall;
mod widgets;
mod words;
use audio::*;
use words::tr;
use std::{cell::RefCell, collections::HashMap, sync::atomic::{AtomicU64, Ordering::Relaxed}};
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Direct2D::Common::*, Direct2D::*, DirectWrite::*, Dwm::*, Dxgi::Common::*, Gdi::*};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::{Com::*, LibraryLoader::GetModuleHandleW, Registry::*, Threading::CreateMutexW};
use windows::Win32::UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*};

/// What is shown for a group; KINDS itself stays English because apps.txt is written with it.
fn kind_name(k: usize) -> &'static str { [tr("Game", "Joc"), tr("Music", "Muzică"), "Chat", tr("Other", "Altele")][k] }
pub const TRAY: u32 = WM_APP + 1;
/// The look (fancy or simple) was changed in look.txt.
pub const RELOOK: u32 = WM_APP + 3;
pub const OPEN: u32 = WM_APP + 2;
const COL: [u32; 4] = [0x5BC88A, 0xF2A65A, 0x7FA9F5, 0xA9B0BA];
const WIDTH: f32 = 400.0;
const ROW: f32 = 62.0;
const FOOT: f32 = 108.0;
const TEXT: u32 = 0xECEEF1;
const GREY: u32 = 0xA9B0BA;
const TRACK: u32 = 0x333A44;
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

#[derive(Clone, PartialEq, Debug)]
enum T { Group(usize), Balance, Master, Mic, App(String) }
#[derive(Clone, PartialEq)]
enum Act { Slide(T), Mute(T), Kind(String), Preset(usize), Opt(usize) }
struct Hit { r: D2D_RECT_F, a: Act }
struct Gfx { rt: ID2D1HwndRenderTarget, br: ID2D1SolidColorBrush, icons: HashMap<String, ID2D1Bitmap> }
struct App { hwnd: HWND, au: Audio, apps: Vec<AppSound>, master: (f32, bool), mic: Option<(f32, bool)>, bal: f32, hits: Vec<Hit>, drag: Option<T>, hover: Option<Act>, scroll: f32, over: f32, keys_ok: bool, plus: [&'static str; 3], opt: [bool; 4], size: (f32, f32), d2: ID2D1Factory, f: [IDWriteTextFormat; 5], g: Option<Gfx> }
thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });
fn rc(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F { D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h } }
fn inside(r: &D2D_RECT_F, x: f32, y: f32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }

impl Gfx {
    unsafe fn c(&self, rgb: u32, a: f32) -> &ID2D1SolidColorBrush { let f = |s: u32| ((rgb >> s) & 255) as f32 / 255.0; self.br.SetColor(&D2D1_COLOR_F { r: f(16), g: f(8), b: f(0), a }); &self.br }
    unsafe fn round(&self, r: D2D_RECT_F, rad: f32, rgb: u32, a: f32) { self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }, self.c(rgb, a)); }
    unsafe fn text(&self, s: &str, f: &IDWriteTextFormat, r: D2D_RECT_F, rgb: u32, a: f32) { let u: Vec<u16> = s.encode_utf16().collect(); self.rt.DrawText(&u, f, &r, self.c(rgb, a), D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL); }
}

impl App {
    fn new(hwnd: HWND) -> Result<Self> {
        unsafe {
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mk = |fam: PCWSTR, wt, size, al| -> Result<IDWriteTextFormat> { let f = dw.CreateTextFormat(fam, None, wt, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us"))?; f.SetTextAlignment(al)?; f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?; Ok(f) };
            let (ui, lead, right, mid) = (w!("Segoe UI"), DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_ALIGNMENT_CENTER);
            let f = [mk(ui, DWRITE_FONT_WEIGHT_SEMI_BOLD, 16.0, lead)?, mk(ui, DWRITE_FONT_WEIGHT_NORMAL, 14.0, lead)?, mk(ui, DWRITE_FONT_WEIGHT_NORMAL, 14.0, right)?, mk(ui, DWRITE_FONT_WEIGHT_NORMAL, 12.0, mid)?, mk(w!("Segoe MDL2 Assets"), DWRITE_FONT_WEIGHT_NORMAL, 15.0, mid)?];
            for x in &f[..3] { x.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?; }
            let mut a = App { hwnd, au: Audio::new()?, apps: vec![], master: (0.0, false), mic: None, bal: 0.0, hits: vec![], drag: None, hover: None, scroll: 0.0, over: 0.0, keys_ok: true, plus: [""; 3], opt: options(), size: (WIDTH, 500.0), d2: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?, f, g: None };
            a.scan(); Ok(a)
        }
    }
    /// Reads all volumes again; true when something on screen has to change.
    fn scan(&mut self) -> bool {
        let sig = |s: &Self| (s.apps.iter().map(|a| (a.key.clone(), (a.vol * 200.0) as i32, a.mute, a.kind)).collect::<Vec<_>>(), (s.master.0 * 200.0) as i32, s.master.1, s.mic.map(|m| ((m.0 * 200.0) as i32, m.1)));
        let old = sig(self);
        self.au.devices(); if let Ok(mut n) = self.au.apps() { for a in &mut n { if let Some(o) = self.apps.iter().find(|o| o.key == a.key) { a.peak = o.peak; } } self.apps = n; }
        let rd = |e: Option<windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume>| e.and_then(|e| unsafe { Some((e.GetMasterVolumeLevelScalar().ok()?, e.GetMute().ok()?.as_bool())) });
        self.master = rd(self.au.endpoint(false)).unwrap_or((0.0, false)); self.mic = rd(self.au.endpoint(true));
        if self.drag != Some(T::Balance) { self.bal = match (self.get(&T::Group(0)), self.get(&T::Group(1))) { (Some(g), Some(m)) => m - g, _ => 0.0 }; }
        old != sig(self)
    }
    fn get(&self, t: &T) -> Option<f32> { match t { T::Group(k) => self.apps.iter().filter(|a| a.kind == *k).map(|a| a.vol).reduce(f32::max), T::Balance => (self.get(&T::Group(0)).is_some() && self.get(&T::Group(1)).is_some()).then_some((self.bal + 1.0) / 2.0), T::Master => Some(self.master.0), T::Mic => self.mic.map(|m| m.0), T::App(k) => self.apps.iter().find(|a| a.key == *k).map(|a| a.vol) } }
    fn set(&mut self, t: &T, v: f32) {
        let v = (v.clamp(0.0, 1.0) * 100.0).round() / 100.0;
        match t {
            T::Group(k) => { for a in self.apps.iter_mut().filter(|a| a.kind == *k) { a.set(v); } }
            T::Balance => { let mut b = v * 2.0 - 1.0; if b.abs() < 0.04 { b = 0.0; } self.bal = b; self.set(&T::Group(0), 1.0 - b.max(0.0)); self.set(&T::Group(1), 1.0 + b.min(0.0)); self.bal = b; return; }
            T::Master | T::Mic => { let mic = *t == T::Mic; if let Some(e) = self.au.endpoint(mic) { unsafe { let _ = e.SetMasterVolumeLevelScalar(v, std::ptr::null()); } if mic { if let Some(m) = &mut self.mic { m.0 = v; } } else { self.master.0 = v; } } }
            T::App(k) => { if let Some(a) = self.apps.iter_mut().find(|a| a.key == *k) { a.set(v); } }
        }
        if let (Some(g), Some(m)) = (self.get(&T::Group(0)), self.get(&T::Group(1))) { self.bal = m - g; }
    }
    fn muted(&self, t: &T) -> bool { match t { T::Group(k) => { let mut i = self.apps.iter().filter(|a| a.kind == *k).peekable(); i.peek().is_some() && i.all(|a| a.mute) } T::Master => self.master.1, T::Mic => self.mic.map(|m| m.1).unwrap_or(false), T::App(k) => self.apps.iter().any(|a| a.key == *k && a.mute), T::Balance => false } }
    fn mute(&mut self, t: &T) {
        let on = !self.muted(t);
        match t { T::Group(k) => self.apps.iter_mut().filter(|a| a.kind == *k).for_each(|a| a.set_mute(on)), T::App(k) => self.apps.iter_mut().filter(|a| a.key == *k).for_each(|a| a.set_mute(on)), T::Balance => {}
            T::Master | T::Mic => { if let Some(e) = self.au.endpoint(*t == T::Mic) { unsafe { let _ = e.SetMute(on, std::ptr::null()); } } self.scan(); } }
    }
    fn redraw(&self) { unsafe { let _ = InvalidateRect(self.hwnd, None, false); } }
    fn dpi(&self) -> f32 { unsafe { GetDpiForWindow(self.hwnd).max(96) as f32 / 96.0 } }

    unsafe fn gfx(&mut self) -> Result<()> {
        if self.g.is_some() { return Ok(()); }
        let mut r = RECT::default(); GetClientRect(self.hwnd, &mut r)?; let d = self.dpi() * 96.0;
        let rt = self.d2.CreateHwndRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES { r#type: if look::quick() { D2D1_RENDER_TARGET_TYPE_SOFTWARE } else { D2D1_RENDER_TARGET_TYPE_DEFAULT }, dpiX: d, dpiY: d, pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, ..Default::default() }, &D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: self.hwnd, pixelSize: D2D_SIZE_U { width: r.right as u32, height: r.bottom as u32 }, presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY })?;
        let br = rt.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?; rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE); self.g = Some(Gfx { rt, br, icons: HashMap::new() }); Ok(())
    }
    /// One slider: track, filled part, live level, knob.
    unsafe fn slider(&mut self, t: T, x: f32, y: f32, w: f32, rgb: u32, peak: f32, clip: Option<D2D_RECT_F>) {
        let v = self.get(&t); let hot = self.drag.as_ref() == Some(&t) || self.hover == Some(Act::Slide(t.clone())); let g = self.g.as_ref().unwrap(); let (on, v) = (v.is_some(), v.unwrap_or(0.0)); let kx = x + 9.0 + v * (w - 18.0); let a = if on { 1.0 } else { 0.35 };
        g.round(rc(x, y + 11.0, w, 6.0), 3.0, TRACK, a);
        if t == T::Balance { g.round(rc(x + w / 2.0 - 1.0, y + 6.0, 2.0, 16.0), 1.0, 0x5A6472, a); if on { let m = x + w / 2.0; let c = if kx < m { COL[0] } else { COL[1] }; g.round(rc(kx.min(m), y + 11.0, (kx - m).abs(), 6.0), 3.0, c, 1.0); } }
        else if on { let dim = if self.muted(&t) { 0.3 } else { 1.0 }; g.round(rc(x, y + 11.0, kx - x, 6.0), 3.0, rgb, 0.55 * dim); if peak > 0.0 { g.round(rc(x, y + 11.0, (kx - x) * peak.min(1.0), 6.0), 3.0, rgb, dim); } }
        if on { let r = if hot { 10.0 } else { 9.0 }; g.rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: kx, y: y + 14.0 }, radiusX: r, radiusY: r }, g.c(if hot { 0xFFFFFF } else { 0xDFE3E8 }, 1.0)); self.hit(rc(x, y, w, 28.0), Act::Slide(t), clip); }
    }
    fn hit(&mut self, mut r: D2D_RECT_F, a: Act, clip: Option<D2D_RECT_F>) { if let Some(c) = clip { r.top = r.top.max(c.top); r.bottom = r.bottom.min(c.bottom); if r.bottom <= r.top { return; } } self.hits.push(Hit { r, a }); }
    unsafe fn mute_btn(&mut self, t: T, x: f32, y: f32, clip: Option<D2D_RECT_F>) { let m = self.muted(&t); let a = Act::Mute(t); let g = self.g.as_ref().unwrap(); let r = rc(x, y, 30.0, 28.0); if self.hover.as_ref() == Some(&a) { g.round(r, 6.0, 0x2F3640, 1.0); } g.text(if m { "\u{E74F}" } else { "\u{E767}" }, &self.f[4], r, if m { 0xF07C74 } else { TEXT }, 1.0); self.hit(r, a, clip); }
    unsafe fn big(&mut self, t: T, name: &str, y: f32, w: f32, rgb: u32) {
        let v = self.get(&t); let on = v.is_some(); let peak = match &t { T::Group(k) => self.apps.iter().filter(|a| a.kind == *k).map(|a| a.peak).fold(0.0, f32::max), _ => 0.0 };
        { let g = self.g.as_ref().unwrap(); g.text(name, &self.f[0], rc(20.0, y, 92.0, 28.0), rgb, if on { 1.0 } else { 0.4 }); g.text(&v.map(|v| format!("{:.0}%", v * 100.0)).unwrap_or(tr("off", "oprit").into()), &self.f[2], rc(w - 102.0, y, 48.0, 28.0), TEXT, if on { 1.0 } else { 0.4 }); }
        self.slider(t.clone(), 114.0, y, w - 220.0, rgb, peak, None); if on { self.mute_btn(t, w - 48.0, y, None); }
    }
    fn chat(&self) -> bool { self.apps.iter().any(|a| a.kind == 2) }
    /// Height of everything above the list, and of the whole panel when nothing has to scroll.
    fn heights(&self) -> (f32, f32) { let top = 12.0 + 72.0 + 13.0 + if self.chat() { 108.0 } else { 72.0 } + 66.0 + 12.0; (top, top + self.apps.len().max(1) as f32 * ROW + 8.0 + FOOT) }
    unsafe fn line(&self, y: f32, w: f32) { self.g.as_ref().unwrap().round(rc(20.0, y, w - 40.0, 1.0), 0.0, 0xFFFFFF, 0.09); }
    unsafe fn draw(&mut self) -> Result<()> {
        self.gfx()?; self.hits.clear(); let rt = self.g.as_ref().unwrap().rt.clone(); let s = rt.GetSize(); let (w, h) = (s.width, s.height);
        rt.BeginDraw(); rt.Clear(Some(&D2D1_COLOR_F { r: 0.110 * 0.86, g: 0.122 * 0.86, b: 0.149 * 0.86, a: 0.86 }));
        let mut y = 12.0;
        self.big(T::Master, tr("Whole PC", "Tot PC-ul"), y, w, 0xE3E6EB); y += 36.0; self.big(T::Mic, tr("Mic", "Microfon"), y, w, 0xE3E6EB); y += 40.0; self.line(y, w); y += 9.0;
        for k in 0..3 { if k < 2 || self.chat() { self.big(T::Group(k), kind_name(k), y, w, COL[k]); y += 36.0; } }
        self.slider(T::Balance, 20.0, y, w - 40.0, GREY, 0.0, None); y += 30.0;
        let bw = (w - 40.0 - 16.0) / 3.0; let both = self.get(&T::Balance).is_some();
        for (i, (n, c)) in [(tr("Game focus", "Pe joc"), COL[0]), (tr("Even", "Egal"), TEXT), (tr("Music focus", "Pe muzică"), COL[1])].into_iter().enumerate() { let r = rc(20.0 + i as f32 * (bw + 8.0), y, bw, 28.0); let a = Act::Preset(i); let g = self.g.as_ref().unwrap(); g.round(r, 6.0, 0xFFFFFF, if self.hover.as_ref() == Some(&a) { 0.15 } else { 0.08 }); g.text(n, &self.f[3], r, c, if both { 1.0 } else { 0.4 }); if both { self.hit(r, a, None); } }
        y += 40.0; self.line(y, w); y = self.heights().0;
        let foot = FOOT; let clip = rc(0.0, y, w, (h - foot - y).max(0.0)); self.over = (self.apps.len() as f32 * ROW + 8.0 - (clip.bottom - clip.top)).max(0.0); self.scroll = self.scroll.clamp(0.0, self.over);
        rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
        if self.apps.is_empty() { self.g.as_ref().unwrap().text(tr("No app is playing sound yet.", "Nicio aplicație nu scoate sunet acum."), &self.f[1], rc(20.0, y + 14.0, w - 40.0, 28.0), GREY, 1.0); }
        let rows: Vec<_> = self.apps.iter().map(|a| (a.key.clone(), if a.key == "windows sounds" { tr("Windows sounds", "Sunete Windows").into() } else { a.name.clone() }, a.kind, a.vol, a.peak)).collect();
        for (i, (key, name, kind, vol, peak)) in rows.into_iter().enumerate() {
            let ry = y + 2.0 + i as f32 * ROW - self.scroll; if ry > clip.bottom || ry < clip.top - ROW { continue; }
            let g = self.g.as_mut().unwrap();
            if !g.icons.contains_key(&key) { if let Some((_, Some(p))) = self.au.info.get(&key) { if let Ok(b) = rt.CreateBitmap(D2D_SIZE_U { width: p.size, height: p.size }, Some(p.bgra.as_ptr() as _), p.size * 4, &D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 }) { g.icons.insert(key.clone(), b); } } }
            if let Some(b) = g.icons.get(&key) { rt.DrawBitmap(b, Some(&rc(20.0, ry + 15.0, 28.0, 28.0)), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None); } else { let r = rc(20.0, ry + 15.0, 28.0, 28.0); g.round(r, 7.0, 0xFFFFFF, 0.1); g.text("\u{E767}", &self.f[4], r, TEXT, 1.0); }
            let act = Act::Kind(key.clone()); let kr = rc(w - 178.0, ry + 4.0, 68.0, 22.0);
            g.text(&name, &self.f[1], rc(60.0, ry, w - 246.0, 30.0), TEXT, 1.0); g.round(kr, 6.0, 0xFFFFFF, if self.hover.as_ref() == Some(&act) { 0.17 } else { 0.08 }); g.text(&format!("{} \u{25BE}", kind_name(kind)), &self.f[3], kr, COL[kind], 1.0); g.text(&format!("{:.0}%", vol * 100.0), &self.f[2], rc(w - 102.0, ry, 48.0, 30.0), TEXT, 1.0);
            self.hit(kr, act, Some(clip)); self.mute_btn(T::App(key.clone()), w - 48.0, ry + 1.0, Some(clip)); self.slider(T::App(key), 60.0, ry + 28.0, w - 80.0, COL[kind], peak, Some(clip));
        }
        rt.PopAxisAlignedClip();
        if self.over > 0.0 { let v = clip.bottom - clip.top; let th = (v * v / (v + self.over)).max(24.0); self.g.as_ref().unwrap().round(rc(w - 6.0, clip.top + (v - th) * self.scroll / self.over, 3.0, th), 1.5, 0xFFFFFF, 0.3); }
        self.line(h - foot, w);
        { let g = self.g.as_ref().unwrap(); let [pm, pv, pt] = self.plus; let gap = if self.plus.concat().is_empty() { "   " } else { " " }; let keys = if words::ro() { format!("Ctrl + Alt, și în jocuri:{gap}\u{2191}\u{2193} joc{gap} \u{2190}\u{2192} muzică{gap} {pm}M fără muzică\nPgUp / PgDn chat    {pv}V panoul    {pt}T manager de activități") } else { format!("Ctrl + Alt, also in games:{gap}\u{2191}\u{2193} game{gap} \u{2190}\u{2192} music{gap} {pm}M mute music\nPgUp / PgDn chat    {pv}V this panel    {pt}T task manager") }; g.text(if self.keys_ok { &keys } else { tr("Some Ctrl + Alt keys are already used by another program.", "Unele taste Ctrl + Alt sunt folosite de alt program.") }, &self.f[3], rc(12.0, h - foot + 7.0, w - 24.0, 36.0), GREY, 1.0);
        }
        for (i, n) in [tr("Clear taskbar", "Bară transparentă"), tr("Live desktop", "Desktop viu"), tr("Start with Windows", "Pornește cu PC-ul"), tr("Dani Start menu", "Meniu Start Dani")].into_iter().enumerate() { let r = rc(if i % 2 == 1 { w / 2.0 + 6.0 } else { 16.0 }, h - if i < 2 { 62.0 } else { 34.0 }, w / 2.0 - 24.0, 27.0); let on = self.opt[i]; let g = self.g.as_ref().unwrap(); if self.hover == Some(Act::Opt(i)) { g.round(r, 6.0, 0xFFFFFF, 0.08); } g.round(rc(r.left + 6.0, r.top + 5.5, 32.0, 16.0), 8.0, if on { COL[0] } else { 0x5A6472 }, 1.0); g.rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: r.left + if on { 30.0 } else { 14.0 }, y: r.top + 13.5 }, radiusX: 5.5, radiusY: 5.5 }, g.c(0xFFFFFF, 1.0)); g.text(n, &self.f[1], rc(r.left + 46.0, r.top, r.right - r.left - 46.0, 27.0), TEXT, 1.0); self.hit(r, Act::Opt(i), None); }
        if rt.EndDraw(None, None).is_err() { self.g = None; } Ok(())
    }
    fn at(&self, x: f32, y: f32) -> Option<(Act, D2D_RECT_F)> { self.hits.iter().rev().find(|h| inside(&h.r, x, y)).map(|h| (h.a.clone(), h.r)) }
    fn drag_to(&mut self, x: f32) { if let Some(t) = self.drag.clone() { if let Some(r) = self.hits.iter().find(|h| h.a == Act::Slide(t.clone())).map(|h| h.r) { self.set(&t, (x - r.left - 9.0) / (r.right - r.left - 18.0)); self.redraw(); } } }
    fn key(&mut self, id: usize) { if unsafe { !IsWindowVisible(self.hwnd).as_bool() } { self.au.age(); } self.scan(); let mut st = |k, d: f32| if let Some(v) = self.get(&T::Group(k)) { self.set(&T::Group(k), v + d) }; match id { 1 => st(0, 0.05), 2 => st(0, -0.05), 3 => st(1, 0.05), 4 => st(1, -0.05), 5 => st(2, 0.05), 6 => st(2, -0.05), 7 => self.mute(&T::Group(1)), _ => {} } self.redraw(); }
}

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f))) }
unsafe fn timers(h: HWND, on: bool) { if on { SetTimer(h, 1, 1000, None); if !look::quick() { SetTimer(h, 2, 66, None); } } else { let _ = KillTimer(h, 1); let _ = KillTimer(h, 2); } }
static CREATED: AtomicU64 = AtomicU64::new(0);
static CLOSED: AtomicU64 = AtomicU64::new(0);
unsafe fn now() -> u64 { windows::Win32::System::SystemInformation::GetTickCount64() }
/// Puts the panel above the clock; `drop` = how far it still has to slide up.
unsafe fn place(h: HWND, drop: f32) {
    let mut a = RECT::default(); let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut a as *mut _ as _), Default::default()); let s = GetDpiForWindow(h).max(96) as f32 / 96.0;
    let Some(hh) = with(|a| a.heights().1) else { return }; let (w, hh) = ((WIDTH * s) as i32, ((hh * s) as i32).min(a.bottom - a.top - (24.0 * s) as i32)); let m = (12.0 * s) as i32;
    let _ = SetWindowPos(h, HWND_TOPMOST, a.right - w - m, a.bottom - hh - m + (drop * s) as i32, w, hh, SWP_NOACTIVATE);
}
unsafe fn open(h: HWND) { with(|a| { a.au.age(); a.scan(); a.scroll = 0.0; a.opt = options(); }); let slide = !look::quick(); place(h, if slide { 24.0 } else { 0.0 }); SLIDE.store(now(), Relaxed); let _ = ShowWindow(h, SW_SHOW); let _ = SetForegroundWindow(h); with(|a| a.redraw()); timers(h, true); if slide { SetTimer(h, 3, 10, None); } }
unsafe fn close(h: HWND) { if IsWindowVisible(h).as_bool() { timers(h, false); let _ = ShowWindow(h, SW_HIDE); CLOSED.store(now(), Relaxed); with(|a| { a.g = None; a.drag = None; a.hover = None; }); } }
unsafe fn set_autostart(on: bool) { if !on { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("DaniMixer")); } else { let v: Vec<u16> = exe().encode_utf16().chain([0]).collect(); let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("DaniMixer"), REG_SZ.0, Some(v.as_ptr() as _), (v.len() * 2) as u32); } with(|a| { a.opt = options(); a.redraw(); }); }
static SLIDE: AtomicU64 = AtomicU64::new(0);
static INJECTED: AtomicU64 = AtomicU64::new(0);
/// basic::plan() at the start of this program.
static RUNNING: std::sync::OnceLock<(usize, bool, bool)> = std::sync::OnceLock::new();
fn conf() -> std::path::PathBuf { std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("look.txt"))).unwrap_or_default() }
fn options() -> [bool; 4] { let s = std::fs::read_to_string(conf()).unwrap_or_default(); [s.contains("bar=1"), s.contains("wall=1"), unsafe { autostart() }, !s.contains("start=0")] }
fn bar_on(wait: u64) { std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(wait)); unsafe { INJECTED.store(now(), Relaxed); } bar::set(true); }); }
fn wall_on() { use std::os::windows::process::CommandExt; if let Ok(e) = std::env::current_exe() { let _ = std::process::Command::new(e).arg("--wall").creation_flags(0x0800_0000).spawn(); } }
/// Live desktop on? Then our dock takes the place of the Windows bar.
pub fn live() -> bool { wall::ready() && std::fs::read_to_string(conf()).map(|s| s.contains("wall=1")).unwrap_or(false) }
fn save(bar: bool, wall: bool, start: bool) { let rest: String = std::fs::read_to_string(conf()).unwrap_or_default().lines().filter(|l| !["bar=", "wall=", "start="].iter().any(|k| l.starts_with(k)) && !l.trim().is_empty()).map(|l| format!("{l}\n")).collect(); let _ = std::fs::write(conf(), format!("bar={}\nwall={}\nstart={}\n{rest}", bar as u8, wall as u8, start as u8)); }
/// Smaller switches, on unless switched off; the lock screen is Windows' own, so that one waits for a yes.
pub fn flag(k: &str) -> bool { if k == "lock" { return std::fs::read_to_string(conf()).unwrap_or_default().lines().any(|l| l == "lock=1"); } !std::fs::read_to_string(conf()).unwrap_or_default().lines().any(|l| l == format!("{k}=0")) }
pub fn drop_value(k: &str) { let Ok(s) = std::fs::read_to_string(conf()) else { return }; let k = format!("{k}="); if !s.lines().any(|l| l.starts_with(&k)) { return; } let t = conf().with_extension(format!("{}.new", std::process::id())); let s: String = s.lines().filter(|l| !l.starts_with(&k)).map(|l| format!("{l}\n")).collect(); if std::fs::write(&t, s).is_ok() && std::fs::rename(&t, conf()).is_err() { let _ = std::fs::remove_file(&t); } }
pub fn set_flag(k: &str, on: bool) { set_value(k, on as usize); }
pub fn set_value(k: &str, on: usize) { let s: String = std::fs::read_to_string(conf()).unwrap_or_default().lines().filter(|l| !l.starts_with(&format!("{k}="))).map(|l| format!("{l}\n")).collect(); let _ = std::fs::write(conf(), format!("{s}{k}={on}\n")); }
fn tasks() { if let Some(f) = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("DaniTasks.exe"))) { if std::process::Command::new(f).spawn().is_err() { let _ = std::process::Command::new("taskmgr.exe").spawn(); } } }
unsafe fn toggle(i: usize) { let o = options(); match i { 0 => { save(!o[0], o[1], o[3]); basic::windows_mode(); if o[0] { std::thread::spawn(|| bar::set(false)); } else { bar_on(0); } } 1 => { save(o[0], !o[1], o[3]); if o[1] { wall::stop(); } else { wall_on(); } } 3 => { save(o[0], o[1], !o[3]); start::set(!o[3]); } _ => set_autostart(!o[2]) } with(|a| { a.opt = options(); a.redraw(); }); }
/// Explorer started again: icon back, taskbar clear again. If explorer died right after our part went in, leave the taskbar alone.
unsafe fn explorer_back(h: HWND) { tray(h, true); let o = options(); if o[0] { let i = INJECTED.load(Relaxed); if i > 0 && now() - i < 60_000 { save(false, o[1], o[3]); } else { bar_on(4000); } } }
fn exe() -> String { std::env::current_exe().map(|p| format!("\"{}\" --hidden", p.display())).unwrap_or_default() }
unsafe fn autostart() -> bool { let mut n = 0u32; RegGetValueW(HKEY_CURRENT_USER, RUN, w!("DaniMixer"), RRF_RT_REG_SZ, None, None, Some(&mut n)).is_ok() }
pub unsafe fn tray(h: HWND, add: bool) { let mut n = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: TRAY, hIcon: ico(), ..Default::default() }; for (i, c) in "Dani Mixer".encode_utf16().enumerate() { n.szTip[i] = c; } let _ = Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &n); }
unsafe fn ico() -> HICON { GetModuleHandleW(None).ok().and_then(|m| LoadIconW(m, PCWSTR(1 as _)).ok()).or_else(|| LoadIconW(None, IDI_APPLICATION).ok()).unwrap_or_default() }

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let pt = |a: &App| { let s = a.dpi(); ((lp.0 & 0xffff) as i16 as f32 / s, ((lp.0 >> 16) & 0xffff) as i16 as f32 / s) };
    match m {
        WM_PAINT => { with(|a| a.draw()); let _ = ValidateRect(h, None); }
        WM_ERASEBKGND => return LRESULT(1),
        WM_SIZE => { with(|a| { if let Some(g) = &a.g { let _ = g.rt.Resize(&D2D_SIZE_U { width: (lp.0 & 0xffff) as u32, height: ((lp.0 >> 16) & 0xffff) as u32 }); } a.redraw(); }); }
        WM_ACTIVATE => { if (wp.0 & 0xffff) == 0 && with(|a| a.size.0 > 0.0).unwrap_or(false) { close(h); } }
        WM_KEYDOWN => { if wp.0 == 0x1B { close(h); } }
        WM_DPICHANGED => { with(|a| a.g = None); let r = &*(lp.0 as *const RECT); let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); }
        WM_TIMER => { if wp.0 == 3 { let p = ((now() - SLIDE.load(Relaxed)) as f32 / 140.0).min(1.0); place(h, 24.0 * (1.0 - p).powi(3)); if p >= 1.0 { let _ = KillTimer(h, 3); } return LRESULT(0); } let n = with(|a| a.heights().1); with(|a| { if wp.0 == 1 { if a.drag.is_none() && a.scan() { a.redraw(); } } else { let mut c = false; for x in &mut a.apps { c |= x.meter(); } if c { a.redraw(); } } }); if wp.0 == 1 && n != with(|a| a.heights().1) { place(h, 0.0); } }
        WM_LBUTTONDOWN => { let hit = with(|a| { let (x, y) = pt(a); a.at(x, y).map(|r| (r.0, r.1, x, a.dpi())) }).flatten(); match hit {
            Some((Act::Slide(t), _, x, _)) => { SetCapture(h); with(|a| { a.drag = Some(t); a.drag_to(x); }); }
            Some((Act::Mute(t), ..)) => { with(|a| { a.mute(&t); a.redraw(); }); }
            Some((Act::Preset(i), ..)) => { with(|a| { let (g, m) = [(1.0, 0.3), (1.0, 1.0), (0.3, 1.0)][i]; a.set(&T::Group(0), g); a.set(&T::Group(1), m); a.redraw(); }); }
            Some((Act::Opt(i), ..)) => toggle(i),
            Some((Act::Kind(k), r, _, s)) => { let cur = with(|a| a.au.kind(&k)).unwrap_or(0); if let Ok(mn) = CreatePopupMenu() { for (i, n) in [0, 1, 2, 3].map(|k| windows::core::HSTRING::from(kind_name(k))).iter().enumerate() { let _ = AppendMenuW(mn, if i == cur { MF_STRING | MF_CHECKED } else { MF_STRING }, i + 1, n); } let mut p = POINT { x: (r.left * s) as i32, y: (r.bottom * s) as i32 }; let _ = ClientToScreen(h, &mut p); let c = TrackPopupMenu(mn, TPM_RETURNCMD, p.x, p.y, 0, h, None).0; let _ = DestroyMenu(mn); if c > 0 { with(|a| { a.au.set_kind(&k, c as usize - 1); a.scan(); a.redraw(); }); place(h, 0.0); } } }
            None => {} } }
        WM_LBUTTONUP => { let _ = ReleaseCapture(); with(|a| { a.drag = None; a.redraw(); }); }
        WM_CAPTURECHANGED => { with(|a| a.drag = None); }
        WM_MOUSEMOVE => { with(|a| { let (x, y) = pt(a); if a.drag.is_some() { a.drag_to(x); } else { let n = a.at(x, y).map(|r| r.0); if n != a.hover { a.hover = n; a.redraw(); } } }); let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }; let _ = TrackMouseEvent(&mut t); }
        0x02A3 => { with(|a| { a.hover = None; a.redraw(); }); }
        WM_SETCURSOR if (lp.0 & 0xffff) as u32 == HTCLIENT => { let hand = with(|a| a.hover.is_some() || a.drag.is_some()).unwrap_or(false); SetCursor(LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).unwrap_or_default()); return LRESULT(1); }
        WM_MOUSEWHEEL => { let mut p = POINT { x: (lp.0 & 0xffff) as i16 as i32, y: ((lp.0 >> 16) & 0xffff) as i16 as i32 }; let _ = ScreenToClient(h, &mut p); let d = ((wp.0 >> 16) & 0xffff) as i16 as f32 / 120.0; with(|a| { let s = a.dpi(); match a.at(p.x as f32 / s, p.y as f32 / s) { Some((Act::Slide(t), _)) => { if let Some(v) = a.get(&t) { a.set(&t, v + d * 0.05); } } _ => a.scroll -= d * ROW } a.redraw(); }); }
        WM_HOTKEY => { if wp.0 == 9 { tasks(); } else if wp.0 == 8 { if IsWindowVisible(h).as_bool() { close(h) } else { open(h) } } else { with(|a| a.key(wp.0)); } }
        OPEN => open(h),
        RELOOK => { if lp.0 == 1 || basic::plan() != *RUNNING.get_or_init(basic::plan) { again(h, if wp.0 > 0 { wp.0 } else { settings::open_page() }); } }
        _ if m == CREATED.load(Relaxed) as u32 && m != 0 => explorer_back(h),
        TRAY => match lp.0 as u32 { WM_LBUTTONUP => { if !IsWindowVisible(h).as_bool() && now() - CLOSED.load(Relaxed) > 250 { open(h) } } WM_RBUTTONUP => { if let Ok(mn) = CreatePopupMenu() { let on = autostart(); let h_ = |s: &str| windows::core::HSTRING::from(s); let _ = AppendMenuW(mn, MF_STRING, 1, &h_(tr("Open", "Deschide"))); let _ = AppendMenuW(mn, if on { MF_STRING | MF_CHECKED } else { MF_STRING }, 2, &h_(tr("Start with Windows", "Pornește cu Windows"))); let _ = AppendMenuW(mn, MF_STRING, 3, &h_(tr("Quit", "Ieșire"))); let mut p = POINT::default(); let _ = GetCursorPos(&mut p); let _ = SetForegroundWindow(h);
            let c = TrackPopupMenu(mn, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, h, None).0; let _ = DestroyMenu(mn); match c { 1 => open(h), 2 => set_autostart(!on), 3 => { let _ = DestroyWindow(h); } _ => {} } } } _ => {} },
        WM_CLOSE => close(h),
        WM_COMMAND if wp.0 == 3 => { let _ = DestroyWindow(h); }
        WM_DESTROY => { tray(h, false); if h == FindWindowW(w!("DaniMixer"), None).unwrap_or_default() { wall::stop(); front::restore(); } PostQuitMessage(0); }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

/// A new look takes a fresh start: only then is the graphics driver's memory given back. The new program waits for this one to end.
pub unsafe fn again(h: HWND, page: usize) {
    let Ok(e) = std::env::current_exe() else { return };
    if let Ok(c) = std::process::Command::new(e).args(["--hidden", "--after", &std::process::id().to_string(), "--page", &page.to_string()]).spawn() { let _ = AllowSetForegroundWindow(c.id()); let _ = DestroyWindow(h); }
}
/// Started by `again`: waits until the old program and its wallpaper are gone.
unsafe fn after(pid: u32) {
    use windows::Win32::System::Threading::{OpenMutexW, OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, SYNCHRONIZATION_SYNCHRONIZE};
    if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) { WaitForSingleObject(p, 10_000); let _ = CloseHandle(p); }
    for _ in 0..100 { let Ok(m) = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("DaniWall.One")) else { break }; let _ = CloseHandle(m); std::thread::sleep(std::time::Duration::from_millis(50)); }
}
fn main() -> Result<()> {
    unsafe {
        let args: Vec<String> = std::env::args().collect(); let test = args.get(1).map(|a| a == "--test").unwrap_or(false); let hidden = args.get(1).map(|a| a == "--hidden").unwrap_or(false);
        guard::watch_crashes(); if args.get(1).map(|a| a == "--crash-test").unwrap_or(false) { if args.get(2).is_some() { panic!("test"); } std::ptr::null_mut::<u32>().write_volatile(1); }
        if args.get(1).map(|a| a == "--bar").unwrap_or(false) { let s = bar::set(args.get(2).map(|a| a == "on").unwrap_or(false)); if let Some(f) = args.get(3) { let _ = std::fs::write(f, s); } return Ok(()); }
        if args.get(1).map(|a| a == "--start").unwrap_or(false) { return start::test(args.get(2).map(String::as_str).unwrap_or("start"), args.get(3).map(String::as_str).unwrap_or("")); }
        if args.get(1).map(|a| a == "--quit").unwrap_or(false) { if let Ok(h) = FindWindowW(w!("DaniMixer"), None) { let _ = PostMessageW(h, WM_COMMAND, WPARAM(3), LPARAM(0)); } else { wall::stop(); } return Ok(()); }
        if args.get(1).map(|a| a == "--taskbar").unwrap_or(false) { front::restore(); return Ok(()); }
        // --look basic|simple|fancy and --simple on|off: for scripts; a running desktop changes right away
        if args.get(1).map(|a| a == "--look" || a == "--simple").unwrap_or(false) { let v = args.get(2).map(|a| a.to_lowercase()).unwrap_or_default(); let new = if args[1] == "--look" { basic::NAMES.iter().position(|n| *n == v) } else { match v.as_str() { "on" => Some(1), "off" => Some(0), _ => None } }; let Some(new) = new else { std::process::exit(2) }; let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); basic::apply(new); basic::tell_new(0); return Ok(()); }
        if args.get(1).map(|a| a == "--wallpaper-back").unwrap_or(false) { std::process::exit(if basic::give_back() { 0 } else { 1 }); }
        if args.get(1).map(|a| a == "--settings-window").unwrap_or(false) { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); basic::settings_alone(args.get(2).and_then(|a| a.parse().ok()).unwrap_or(0)); return Ok(()); }
        if args.get(1).map(|a| a == "--apps").unwrap_or(false) { start::list_apps(); return Ok(()); }
        if args.get(1).map(|a| a == "--calm-shot").unwrap_or(false) { return wall::calm_test(args.get(2).map(String::as_str).unwrap_or("calm")); }
        if args.get(1).map(|a| a == "--keeper-memory").unwrap_or(false) { return basic::keeper_memory(args.get(2).map(String::as_str).unwrap_or("keeper.txt")); }
        if args.get(1).map(|a| a == "--calm-memory").unwrap_or(false) { return calm_memory(args.get(2).map(String::as_str).unwrap_or("memory.txt")); }
        if args.get(1).map(|a| a == "--icons").unwrap_or(false) { dock::icons(true); return Ok(()); }
        if args.get(1).map(|a| a == "--flyout-shot").unwrap_or(false) { return flyout::test(args.get(2).map(String::as_str).unwrap_or("flyout")); }
        if args.get(1).map(|a| a == "--panel").unwrap_or(false) { return panel::test(args.get(2).map(String::as_str).unwrap_or("panel")); }
        if args.get(1).map(|a| a == "--lock-picture").unwrap_or(false) { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); return lock::picture(args.get(2).map(String::as_str).unwrap_or("lock.png"), (1920, 1080)); }
        if args.get(1).map(|a| a == "--settings-shot").unwrap_or(false) { return settings::test(args.get(2).map(String::as_str).unwrap_or("settings")); }
        if args.get(1).map(|a| a == "--settings").unwrap_or(false) { if FindWindowW(w!("DaniSettings"), None).is_ok() { settings::open(); } else { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); basic::settings_alone(0); } return Ok(()); }
        if args.get(1).map(|a| a == "--widgets-shot").unwrap_or(false) { return widgets::shot(&args[2..]); }
        if args.get(1).map(|a| a == "--dock").unwrap_or(false) { return front::test(args.get(2).map(String::as_str).unwrap_or("dock")); }
        if args.get(1).map(|a| a == "--wall").unwrap_or(false) { return wall::run(args.get(2).and_then(|a| Some((a.parse().ok()?, args.get(3)?.clone())))); }
        let value = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<u32>().ok());
        if let Some(pid) = value("--after") { after(pid); }
        let _m = CreateMutexW(None, true, w!("DaniMixer.One"))?; if !test && GetLastError() == ERROR_ALREADY_EXISTS { if let Ok(h) = FindWindowW(w!("DaniMixer"), None) { let _ = PostMessageW(h, OPEN, WPARAM(0), LPARAM(0)); } return Ok(()); }
        // a first start on a weak PC begins with the simple look (the welcome page and settings change it)
        if !test && look::number("welcome").is_none() && look::number("simple").is_none() && look::number("basic").is_none() && hard::weak() { set_value("simple", 1); }
        if !test { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); let (look_now, whole, _) = *RUNNING.get_or_init(basic::plan); if look_now == 2 && !whole { return basic::keeper(hidden, value("--page")); } }
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?; let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst: HINSTANCE = GetModuleHandleW(None)?.into(); let class = if test { w!("DaniMixerTest") } else { w!("DaniMixer") };
        RegisterClassExW(&WNDCLASSEXW { cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32, style: CS_HREDRAW | CS_VREDRAW, lpfnWndProc: Some(wndproc), hInstance: inst, hIcon: ico(), hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: class, ..Default::default() });
        let s = GetDpiForSystem().max(96) as i32; let (x, y) = (if test { -6000 } else { 0 }, 0);
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | if test { WS_EX_NOACTIVATE } else { WS_EX_TOPMOST }, class, w!("Dani Mixer"), WS_POPUP, x, y, WIDTH as i32 * s / 96, 600 * s / 96, None, None, inst, None)?;
        let (round, acrylic) = (2i32, 3i32); let _ = DwmExtendFrameIntoClientArea(h, &windows::Win32::UI::Controls::MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 }); let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4); let _ = DwmSetWindowAttribute(h, DWMWA_SYSTEMBACKDROP_TYPE, &acrylic as *const _ as _, 4);
        let dark = BOOL(1); let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
        let app = App::new(h)?; APP.with(|a| *a.borrow_mut() = Some(app));
        if test { return selftest(h, args.get(2).map(String::as_str).unwrap_or("test")); }
        tray(h, true); let keys = [VK_UP, VK_DOWN, VK_RIGHT, VK_LEFT, VK_PRIOR, VK_NEXT, VK_M, VK_V, VK_T]; let mut ok = true; for (i, k) in keys.iter().enumerate().filter(|_| basic::keys()) { let win = if hard::writes(k.0) { MOD_WIN } else { Default::default() }; ok &= RegisterHotKey(h, i as i32 + 1, if i >= 6 { MOD_CONTROL | MOD_ALT | MOD_NOREPEAT } else { MOD_CONTROL | MOD_ALT } | win, k.0 as u32).is_ok(); } with(|a| { a.keys_ok = ok; a.plus = [VK_M, VK_V, VK_T].map(|k| if hard::writes(k.0) { "Win+" } else { "" }); });
        CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")) as u64, Relaxed); let o = options(); if o[0] { bar_on(if hidden { 6000 } else { 0 }); } if o[1] { wall_on(); } start::spawn(o[3]); front::spawn(); panel::spawn(); flyout::spawn(); settings::spawn(); lock::follow();
        std::thread::spawn(|| { std::thread::sleep(std::time::Duration::from_millis(900)); settings::welcome(); });
        if !hidden && look::number("welcome").is_some() { open(h); }
        // back on the settings page the look was changed on (the welcome page comes by itself)
        if let Some(p @ 1..=8) = value("--page") { std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(900)); settings::open_day(p); }); }
        let mut m = MSG::default(); while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
        APP.with(|a| *a.borrow_mut() = None); Ok(())
    }
}

/// --calm-memory FILE: what the main program holds at rest, with windows that are never shown. No hooks, keys or tray icon.
unsafe fn calm_memory(out: &str) -> Result<()> {
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?; let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let inst: HINSTANCE = GetModuleHandleW(None)?.into(); RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: w!("DaniMixerTest"), ..Default::default() });
    let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("DaniMixerTest"), None, WS_POPUP, 0, 0, 10, 10, None, None, inst, None)?;
    let app = App::new(h)?; APP.with(|a| *a.borrow_mut() = Some(app)); panel::hold()?; settings::hold()?; flyout::hold()?;
    let mut log = format!("simple {}\nat rest: {}\n", look::quick(), hard::memory()); start::hold(&mut log)?; let _ = std::fs::write(out, log); Ok(())
}
/// --test NAME: writes every volume back unchanged, reads it again, and saves a picture of the window (drawn outside the screen).
unsafe fn selftest(h: HWND, out: &str) -> Result<()> {
    let mut log = String::new(); let s = GetDpiForWindow(h).max(96) as f32 / 96.0; let hh = with(|a| { a.size.0 = 0.0; a.heights().1 }).unwrap_or(600.0); let _ = SetWindowPos(h, None, -6000, 0, (WIDTH * s) as i32, (hh * s) as i32, SWP_NOZORDER | SWP_NOACTIVATE); let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
    with(|a| { for i in 0..a.apps.len() { let (v, m) = (a.apps[i].vol, a.apps[i].mute); a.apps[i].set(v); a.apps[i].set_mute(m); a.apps[i].meter(); } let before: Vec<_> = a.apps.iter().map(|x| (x.key.clone(), x.vol, x.mute)).collect(); let t = std::time::Instant::now(); for _ in 0..50 { a.scan(); } log += &format!("scan {:.2} ms on average\n", t.elapsed().as_secs_f64() * 20.0); if a.get(&T::App("windows sounds".into())) == Some(1.0) { let w = T::App("windows sounds".into()); a.set(&w, 0.9); a.scan(); let v = a.get(&w); a.set(&w, 1.0); a.scan(); log += &format!("change test: 0.90 -> {v:?}, back -> {:?}\n", a.get(&w)); }
        for x in &a.apps { let b = before.iter().find(|b| b.0 == x.key); log += &format!("{} | {} | {} | {:.2} mute {} | unchanged {} | {} sessions | icon {}\n", x.key, x.name, KINDS[x.kind], x.vol, x.mute, b.map(|b| (b.1 - x.vol).abs() < 0.001 && b.2 == x.mute).unwrap_or(false), x.sessions(), a.au.info.get(&x.key).map(|i| i.1.is_some()).unwrap_or(false)); }
        log += &format!("whole pc {:?} | mic {:?}\n", a.master, a.mic); let t = std::time::Instant::now(); let r = a.draw(); let t2 = std::time::Instant::now(); for _ in 0..10 { let _ = a.draw(); } log += &format!("draw {r:?} first {:.0} ms, then {:.2} ms\n", (t2 - t).as_secs_f64() * 1000.0, t2.elapsed().as_secs_f64() * 100.0); });
    let ws = T::App("windows sounds".into()); if with(|a| a.get(&ws)).flatten() == Some(1.0) { if let Some((l, m, s)) = with(|a| a.hits.iter().find(|x| x.a == Act::Slide(ws.clone())).map(|x| ((x.r.left, x.r.right), (x.r.top + x.r.bottom) / 2.0, a.dpi()))).flatten() {
        let at = |f: f32| LPARAM((((m * s) as isize) << 16) | (((l.0 + 9.0 + f * (l.1 - l.0 - 18.0)) * s) as isize & 0xffff)); let q = || with(|a| { a.scan(); (a.get(&ws), a.hover == Some(Act::Slide(ws.clone()))) });
        SendMessageW(h, WM_MOUSEMOVE, WPARAM(0), at(0.9)); log += &format!("mouse over: {:?}\n", q()); SendMessageW(h, WM_LBUTTONDOWN, WPARAM(1), at(0.9)); log += &format!("click at 90%: {:?}\n", q()); SendMessageW(h, WM_MOUSEMOVE, WPARAM(1), at(0.8)); log += &format!("drag to 80%: {:?}\n", q()); SendMessageW(h, WM_MOUSEMOVE, WPARAM(1), at(1.0)); SendMessageW(h, WM_LBUTTONUP, WPARAM(0), at(1.0)); SendMessageW(h, WM_MOUSEMOVE, WPARAM(0), at(0.5)); log += &format!("back, released, moved away: {:?}\n", q());
    } }
    let mut r = RECT::default(); GetClientRect(h, &mut r)?; let (w, ht) = (r.right, r.bottom); let dc = GetDC(None); let md = CreateCompatibleDC(dc); let bm = CreateCompatibleBitmap(dc, w, ht); SelectObject(md, bm); let ok = PrintWindow(h, md, PRINT_WINDOW_FLAGS(3)); log += &format!("picture {}\n", ok.as_bool());
    let mut bi = BITMAPINFO::default(); bi.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -ht, biPlanes: 1, biBitCount: 32, ..Default::default() }; let mut px = vec![0u8; (w * ht * 4) as usize]; GetDIBits(md, bm, 0, ht as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
    let mut f = b"BM".to_vec(); f.extend(((54 + px.len()) as u32).to_le_bytes()); f.extend([0u8; 4]); f.extend(54u32.to_le_bytes()); f.extend(40u32.to_le_bytes()); f.extend(w.to_le_bytes()); f.extend((-ht).to_le_bytes()); f.extend(1u16.to_le_bytes()); f.extend(32u16.to_le_bytes()); f.extend([0u8; 24]); f.extend(px);
    let _ = std::fs::write(format!("{out}.bmp"), f); let _ = std::fs::write(format!("{out}.txt"), log); APP.with(|a| *a.borrow_mut() = None); let _ = DestroyWindow(h); Ok(())
}
