//! Dani Tasks: what is using the PC right now, per app and in plain words. Reads once a second; stops completely while minimized.
#![windows_subsystem = "windows"]
mod blocks;
mod parts;
mod data;
mod demo;
mod words;
use words::{num, tr};
use blocks::Blocks;
use data::*;
use std::{cell::RefCell, collections::{HashMap, HashSet}, sync::atomic::{AtomicBool, AtomicIsize, Ordering::*}, time::Instant};
use windows::core::{w, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Direct2D::Common::*, Direct2D::*, DirectWrite::*, Dwm::*, Dxgi::Common::*, Gdi::*};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::*};
use windows::Win32::UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*};
const NEW: u32 = WM_APP;
const TEXT: u32 = 0xFFFFFF; const MIST: u32 = 0x9BA3BA; const HOT: u32 = 0xFF6B6B; const WARN: u32 = 0xF7B955; const M: f32 = 24.0; const CARD: f32 = 88.0; const TOP: f32 = 276.0;
/// Processor, memory, graphics, video memory, disks: the ring and the bars of one thing share its colour.
const INK: [u32; 5] = [0x4FD1C5, 0x5B9DFF, 0xA78BFA, 0xF59FC0, 0x8FD46A];
#[derive(Clone, PartialEq)] enum Act { Sort(usize), Tab(u8), Row(String), Search, End, Folder, Low, Clear, View(u8), Rest }
struct Gfx { rt: ID2D1HwndRenderTarget, br: ID2D1SolidColorBrush, icons: HashMap<String, ID2D1Bitmap>, fills: HashMap<u64, ID2D1LinearGradientBrush> }
struct App { parts: parts::Parts, hwnd: HWND, s: Snap, pix: HashMap<String, Pixels>, ring: [(f32, f32); 8], cols: usize, sort: usize, find: String, tab: u8, scroll: f32, over: f32, sel: Option<String>, order: Vec<String>, low: HashSet<String>, sure: Option<Instant>, note: Option<(String, Instant)>, hover: Option<Act>, mouse: (f32, f32), list: D2D_RECT_F, hits: Vec<(D2D_RECT_F, Act)>, d2: ID2D1Factory, f: [IDWriteTextFormat; 8], g: Option<Gfx>, view: u8, bl: Blocks, clicked: Option<Act>, keep: bool, dw: IDWriteFactory, bf: [IDWriteTextFormat; 8] }
thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });
fn rc(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F { D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h } }
fn hit(r: &D2D_RECT_F, x: f32, y: f32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }
fn size(b: f64) -> String { num(if b >= 1073741824.0 { format!("{:.1} GB", b / 1073741824.0) } else if b >= 1048576.0 { format!("{:.0} MB", b / 1048576.0) } else if b >= 1024.0 { format!("{:.0} KB", b / 1024.0) } else { format!("{b:.0} B") }) }
/// Where the chosen view is remembered: view.txt beside the program.
fn view_file() -> Option<std::path::PathBuf> { Some(std::env::current_exe().ok()?.with_file_name("view.txt")) }
impl Gfx {
    unsafe fn icon(&mut self, path: &str, pix: &HashMap<String, Pixels>) { if !self.icons.contains_key(path) { if let Some(p) = pix.get(path) { if let Ok(b) = self.rt.CreateBitmap(D2D_SIZE_U { width: p.size, height: p.size }, Some(p.bgra.as_ptr() as _), p.size * 4, &D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 }) { self.icons.insert(path.to_string(), b); } } } }
    unsafe fn c(&self, rgb: u32, a: f32) -> &ID2D1SolidColorBrush { let f = |s: u32| ((rgb >> s) & 255) as f32 / 255.0; self.br.SetColor(&D2D1_COLOR_F { r: f(16), g: f(8), b: f(0), a }); &self.br }
    unsafe fn round(&self, r: D2D_RECT_F, rad: f32, rgb: u32, a: f32) { self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }, self.c(rgb, a)); }
    unsafe fn text(&self, s: &str, f: &IDWriteTextFormat, r: D2D_RECT_F, rgb: u32, a: f32) { let u: Vec<u16> = s.encode_utf16().collect(); self.rt.DrawText(&u, f, &r, self.c(rgb, a), D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL); }
}
impl App {
    fn new(hwnd: HWND) -> Result<Self> { unsafe {
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let mk = |fam: PCWSTR, wt, sz, al| -> Result<IDWriteTextFormat> { let f = dw.CreateTextFormat(fam, None, wt, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, sz, w!("en-us"))?; f.SetTextAlignment(al)?; f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?; f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?; let e = dw.CreateEllipsisTrimmingSign(&f)?; f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &e)?; Ok(f) };
        let (ui, big, l, r, m, n, b) = (w!("Segoe UI Variable Text"), w!("Segoe UI Variable Display"), DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD);
        let f = [mk(ui, b, 15.5, l)?, mk(ui, n, 13.5, r)?, mk(ui, n, 13.0, l)?, mk(big, DWRITE_FONT_WEIGHT_BOLD, 33.0, m)?, mk(ui, b, 15.0, m)?, mk(ui, n, 13.5, m)?, mk(w!("Segoe Fluent Icons"), n, 11.0, m)?, mk(w!("Segoe Fluent Icons"), n, 20.0, m)?];
        let bk = |fam: PCWSTR, wt, sz| -> Result<IDWriteTextFormat> { let f = dw.CreateTextFormat(fam, None, wt, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, sz, w!("en-us"))?; f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?; Ok(f) };
        // block texts: 0 spare, 1 small title, 2 medium title, 3 medium value, 4 small, 5 large title, 6 large value, 7 large title when narrower
        let bf = [bk(ui, n, 13.0)?, bk(ui, b, 14.0)?, bk(ui, b, 15.0)?, bk(ui, n, 15.0)?, bk(ui, n, 12.5)?, bk(big, b, 25.0)?, bk(ui, n, 17.0)?, bk(big, b, 22.0)?];
        Ok(App { parts: parts::read(), view: 0, bl: Blocks::default(), clicked: None, keep: false, bf, dw: dw.clone(), hwnd, s: Snap::default(), pix: HashMap::new(), ring: [(0.0, 0.0); 8], cols: 2, sort: 2, find: String::new(), tab: 0, scroll: 0.0, over: 0.0, sel: None, order: vec![], low: HashSet::new(), sure: None, note: None, hover: None, mouse: (-1.0, -1.0), list: rc(0.0, 0.0, 0.0, 0.0), hits: vec![], d2: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?, f, g: None })
    } }
    fn feed(&mut self, mut s: Snap) {
        for (k, p) in s.icons.drain(..) { self.pix.insert(k, p); }
        let g0 = s.gpu.first().cloned().unwrap_or_default(); let of = |a: u64, b: u64| a as f32 / b.max(1) as f32 * 100.0; for (r, v) in self.ring.iter_mut().zip([s.cpu, g0.load, of(s.mem.0, s.mem.1), of(g0.used, g0.total)].into_iter().chain(s.disk.iter().take(4).map(|d| d.busy))) { r.1 = v; }
        self.s = s; if let Some(k) = &self.sel { if !self.s.groups.iter().any(|g| g.key == *k) { self.sel = None; self.sure = None; } }
        self.arrange(!hit(&self.list, self.mouse.0, self.mouse.1)); self.redraw();
    }
    /// New order; while the mouse is over the list nothing jumps away, only the numbers change.
    fn arrange(&mut self, sort: bool) {
        let f = words::plain(&self.find); let ok = |g: &Group| (self.tab == 0 || g.kind == self.tab - 1) && (f.is_empty() || words::plain(&g.name).contains(&f) || words::plain(&g.path).contains(&f) || g.p.iter().any(|p| words::plain(&p.label).contains(&f) || p.pid.to_string() == f));
        let mut v: Vec<&Group> = self.s.groups.iter().filter(|g| ok(g)).collect(); let c = self.sort;
        v.sort_by(|a, b| { let o = if c == 0 { a.name.to_lowercase().cmp(&b.name.to_lowercase()) } else { b.u.col(c).total_cmp(&a.u.col(c)).then(b.u.mem.cmp(&a.u.mem)) }; o });
        let new: Vec<String> = v.iter().map(|g| g.key.clone()).collect();
        if sort { self.order = new; } else { let have: HashSet<&String> = new.iter().collect(); let old: HashSet<String> = self.order.iter().cloned().collect(); self.order.retain(|k| have.contains(k)); self.order.extend(new.iter().filter(|k| !old.contains(*k)).cloned()); }
        let have: HashSet<&str> = self.order.iter().map(|k| k.as_str()).collect(); let list: Vec<&Group> = self.s.groups.iter().filter(|g| have.contains(g.key.as_str())).collect(); self.bl.plan(self.sort, &list, sort);
    }
    fn redraw(&self) { unsafe { let _ = InvalidateRect(self.hwnd, None, false); } }
    fn dpi(&self) -> f32 { unsafe { GetDpiForWindow(self.hwnd).max(96) as f32 / 96.0 } }
    fn say(&mut self, s: String) { self.note = Some((s, Instant::now())); self.redraw(); }
    unsafe fn gfx(&mut self) -> Result<()> { if self.g.is_some() { return Ok(()); } let mut r = RECT::default(); GetClientRect(self.hwnd, &mut r)?; let d = self.dpi() * 96.0;
        let rt = self.d2.CreateHwndRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES { dpiX: d, dpiY: d, pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, ..Default::default() }, &D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: self.hwnd, pixelSize: D2D_SIZE_U { width: r.right as u32, height: r.bottom as u32 }, presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY })?; let br = rt.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?; rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE); self.g = Some(Gfx { rt, br, icons: HashMap::new(), fills: HashMap::new() }); Ok(()) }
    /// Rings glide to their new value; true while one is still moving.
    fn glide(&mut self) -> bool { let mut m = false; for r in &mut self.ring { let d = r.1 - r.0; if d.abs() > 0.6 { r.0 += d * 0.22; m = true; } else { r.0 = r.1; } } m }
    unsafe fn arc(&self, x: f32, y: f32, rad: f32, p: f32) -> Result<ID2D1PathGeometry> { let a = |q: f32| { let t = (135.0 + 270.0 * q).to_radians(); D2D_POINT_2F { x: x + rad * t.cos(), y: y + rad * t.sin() } }; let g = self.d2.CreatePathGeometry()?; let k = g.Open()?; k.BeginFigure(a(0.0), D2D1_FIGURE_BEGIN_HOLLOW); k.AddArc(&D2D1_ARC_SEGMENT { point: a(p), size: D2D_SIZE_F { width: rad, height: rad }, rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: if p > 2.0 / 3.0 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL } }); k.EndFigure(D2D1_FIGURE_END_OPEN); k.Close()?; Ok(g) }
    unsafe fn rings(&mut self, w: f32) -> Result<()> {
        let s = &self.s; let g0 = s.gpu.first().cloned().unwrap_or_default(); let gb = 1073741824.0; let v = self.ring.map(|r| r.0); let cn = self.cpu_name(); let gn = if g0.name.is_empty() || g0.name == "Graphics" { tr("Graphics", "Grafică").to_string() } else { parts::short(&g0.name) }; let mut t: Vec<(&str, String, usize, u32)> = vec![(if cn.is_empty() { tr("Processor", "Procesor") } else { &cn }, num(format!("{:.1} GHz", s.ghz)), 1, if v[0] > 95.0 { HOT } else { INK[0] }), (&gn, if g0.temp > 0 { format!("{}\u{00B0}C, {:.0} W", g0.temp, g0.watt) } else { tr("Graphics card", "Placă video").to_string() }, 3, if g0.temp >= 83 { HOT } else { INK[2] }), (tr("Memory", "Memorie"), num(format!("{:.1} {} {:.0} GB", s.mem.0 as f64 / gb, tr("of", "din"), s.mem.1 as f64 / gb)), 2, if v[2] > 88.0 { WARN } else { INK[1] }), (tr("Video memory", "Memorie video"), num(format!("{:.1} {} {:.0} GB", g0.used as f64 / gb, tr("of", "din"), g0.total as f64 / gb)), 4, if v[3] > 94.0 { WARN } else { INK[3] })];
        // one ring for every disk, with its kind and letters: "SSD  C"
        let disks: Vec<(String, String)> = s.disk.iter().take(4).map(|d| { let at: Vec<char> = d.name.chars().skip_while(|c| c.is_ascii_digit()).filter(|c| c.is_ascii_uppercase()).collect(); let kind = self.parts.drives.iter().find(|x| x.letters.iter().any(|l| at.contains(l))).map(|x| if x.ssd { "SSD" } else { "HDD" }).unwrap_or(tr("Disk", "Disc")); (format!("{kind}  {}", at.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(" ")), format!("{}/s", size(d.rate))) }).collect();
        for (i, d) in disks.iter().enumerate() { t.push((&d.0, d.1.clone(), 5, if v[4 + i] > 90.0 { WARN } else { INK[4] })); } let count = t.len() as f32;
        let cap = self.d2.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, dashStyle: D2D1_DASH_STYLE_SOLID, dashOffset: 0.0 }, None)?; let cw = (w - 2.0 * M) / count; let q = (cw / 152.0).min(1.0);
        for (i, (name, sub, col, ink)) in t.into_iter().enumerate() { let (x, y) = (M + cw * (i as f32 + 0.5), 88.0); let r = rc(M + cw * i as f32 + 5.0, 8.0, cw - 10.0, 204.0); let on = self.sort == col; { let g = self.g.as_ref().unwrap(); if on || self.hover == Some(Act::Sort(col)) { g.round(r, 18.0, 0xFFFFFF, if on { 0.07 } else { 0.035 }); }
              let track = self.arc(x, y, 62.0 * q, 1.0)?; g.rt.DrawGeometry(&track, g.c(0xFFFFFF, 0.085), 13.0, &cap); let p = (v[i] / 100.0).clamp(0.004, 1.0); let a = self.arc(x, y, 62.0 * q, p)?; for (tw, al) in [(31.0, 0.05), (25.0, 0.07), (19.0, 0.11)] { g.rt.DrawGeometry(&a, g.c(ink, al), tw, &cap); } g.rt.DrawGeometry(&a, g.c(ink, 1.0), 13.0, &cap);
              g.text(&format!("{:.0}%", v[i]), &self.f[3], rc(x - 60.0, y - 24.0, 120.0, 46.0), TEXT, 1.0); g.text(name, &self.f[4], rc(x - cw / 2.0 + 4.0, 148.0, cw - 8.0, 24.0), TEXT, 1.0); g.text(&sub, &self.f[5], rc(x - cw / 2.0 + 4.0, 171.0, cw - 8.0, 22.0), MIST, 1.0); }
            self.hits.push((r, Act::Sort(col))); }
        Ok(())
    }
    unsafe fn button(&mut self, r: D2D_RECT_F, s: &str, a: Act, on: bool, rgb: u32) { let g = self.g.as_ref().unwrap(); let hv = self.hover.as_ref() == Some(&a); g.round(r, 7.0, 0xFFFFFF, if on { 0.16 } else if hv { 0.11 } else { 0.05 }); g.text(s, &self.f[5], r, rgb, 1.0); self.hits.push((r, a)); }
    unsafe fn draw(&mut self) -> Result<()> {
        self.gfx()?; self.hits.clear(); let rt = self.g.as_ref().unwrap().rt.clone(); let z = rt.GetSize(); let (w, h) = (z.width, z.height); rt.BeginDraw(); rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        { let c = |rgb: u32, a: f32| { let f = |s: u32| ((rgb >> s) & 255) as f32 / 255.0; D2D1_COLOR_F { r: f(16), g: f(8), b: f(0), a } }; let st = rt.CreateGradientStopCollection(&[D2D1_GRADIENT_STOP { position: 0.0, color: c(0x171D36, 0.84) }, D2D1_GRADIENT_STOP { position: 1.0, color: c(0x0C0F1C, 0.93) }], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?; let b = rt.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: D2D_POINT_2F { x: 0.0, y: 0.0 }, endPoint: D2D_POINT_2F { x: 0.0, y: h } }, None, &st)?; rt.FillRectangle(&rc(0.0, 0.0, w, h), &b); }
        self.rings(w)?; let ty = 226.0;
        { let g = self.g.as_ref().unwrap(); let narrow = w < 1180.0; let sw = if narrow { 170.0 } else { 230.0 }; let r = rc(M, ty, sw, 34.0); g.round(r, 17.0, 0xFFFFFF, if self.hover == Some(Act::Search) { 0.11 } else { 0.07 }); g.text("\u{E721}", &self.f[6], rc(M + 8.0, ty, 24.0, 34.0), MIST, 1.0); g.text(&if self.find.is_empty() { tr("Type to search", "Scrie și caută").to_string() } else { format!("{}|", self.find) }, &self.f[2], rc(M + 36.0, ty, sw - 66.0, 34.0), if self.find.is_empty() { MIST } else { TEXT }, 1.0); if !self.find.is_empty() { let c = rc(M + sw - 34.0, ty, 30.0, 34.0); g.text("\u{E711}", &self.f[6], c, TEXT, 1.0); self.hits.push((c, Act::Clear)); } }
        let narrow = w < 1180.0; let mut x = M + if narrow { 180.0 } else { 242.0 }; for (i, n) in [tr("Everything", "Toate"), tr("Open apps", "Deschise"), tr("Background", "Fundal"), "Windows"].into_iter().enumerate() { let on = self.tab == i as u8; let bw = if narrow { 80.0 } else { 92.0 }; let r = rc(x, ty, bw, 34.0); let a = Act::Tab(i as u8); let g = self.g.as_ref().unwrap(); if on { g.round(r, 17.0, 0xFFFFFF, 0.13); } g.text(n, &self.f[5], r, if on || self.hover.as_ref() == Some(&a) { TEXT } else { MIST }, 1.0); self.hits.push((r, a)); x += bw + 2.0; }
        { let s = &self.s; let g = self.g.as_ref().unwrap(); let right = w - M - 197.0; let iw = if narrow { 112.0 } else { 128.0 }; let r = rc(right - iw, ty, iw, 34.0); g.text(&format!("Internet {}/s", size(s.net.0 + s.net.1)), &self.f[1], r, MIST, 1.0); }
        { let x = w - M - 189.0; self.g.as_ref().unwrap().round(rc(x, ty, 189.0, 34.0), 17.0, 0xFFFFFF, 0.06); for (i, n) in [tr("Blocks", "Blocuri"), tr("Cards", "Carduri"), tr("This PC", "Acest PC")].into_iter().enumerate() { let r = rc(x + 3.0 + i as f32 * 61.0, ty + 3.0, 61.0, 28.0); let a = Act::View(i as u8); let on = self.view == i as u8; let hv = self.hover.as_ref() == Some(&a); let g = self.g.as_ref().unwrap(); if on { g.round(r, 14.0, 0xFFFFFF, 0.17); } g.text(n, &self.f[5], r, if on || hv { TEXT } else { MIST }, 1.0); self.hits.push((r, a)); } }
        let foot = if self.sel.is_some() { 92.0 } else { 0.0 }; let clip = rc(M, TOP, w - 2.0 * M, (h - foot - TOP - if self.view == 0 { 16.0 } else { 0.0 }).max(0.0)); self.list = clip;
        if self.view == 0 { self.over = 0.0; self.map(clip, (w, h))?; } else if self.view == 2 { self.over = 0.0; self.sel = None; let mut c = clip; c.bottom = h - 16.0; self.inside(c); }
        else { let gm: HashMap<&str, &Group> = self.s.groups.iter().map(|g| (g.key.as_str(), g)).collect(); let cols = if w > 1500.0 { 3 } else { 2 }; self.cols = cols; let cw = (w - 2.0 * M - 12.0 * (cols - 1) as f32) / cols as f32;
        let tall = self.order.len().div_ceil(cols) as f32 * (CARD + 12.0) + 12.0; let view = clip.bottom - clip.top; self.over = (tall - view).max(0.0); self.scroll = self.scroll.clamp(0.0, self.over); rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED); let mut hits = vec![]; let g = self.g.as_mut().unwrap();
        for (i, k) in self.order.iter().enumerate() { let Some(a) = gm.get(k.as_str()) else { continue }; let (x, y) = (M + (i % cols) as f32 * (cw + 12.0), clip.top + (i / cols) as f32 * (CARD + 12.0) - self.scroll); let r = rc(x, y, cw, CARD); if r.bottom < clip.top || r.top > clip.bottom { continue; } let sel = self.sel.as_ref() == Some(k); let hv = self.hover == Some(Act::Row(k.clone())); g.round(r, 16.0, 0xFFFFFF, if sel { 0.13 } else if hv { 0.075 } else { 0.042 });
            g.icon(&a.path, &self.pix);
            let ir = rc(x + 16.0, y + 21.0, 46.0, 46.0); if let Some(b) = g.icons.get(&a.path) { rt.DrawBitmap(b, Some(&ir), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None); } else { g.round(ir, 13.0, 0xFFFFFF, 0.08); g.text("\u{E713}", &self.f[7], ir, MIST, 1.0); }
            let lx = x + 78.0; let rw = cw - 78.0 - 18.0; let right = match self.sort { 4 => format!("{} video", size(a.u.vram as f64)), 5 => format!("{}/s", size(a.u.disk)), _ => size(a.u.mem as f64) }; g.text(&a.name, &self.f[0], rc(lx, y + 11.0, rw - 96.0, 24.0), TEXT, 1.0); g.text(&right, &self.f[1], rc(lx + rw - 96.0, y + 11.0, 96.0, 24.0), if self.sort > 3 || self.sort == 2 { TEXT } else { MIST }, 1.0);
            for (n, (l, v, c)) in [("CPU", a.u.cpu, INK[0]), ("GPU", a.u.gpu, INK[2])].into_iter().enumerate() { let by = y + 39.0 + n as f32 * 19.0; g.text(l, &self.f[2], rc(lx, by, 34.0, 18.0), MIST, 1.0); let (bx, bw) = (lx + 40.0, rw - 40.0 - 46.0); g.round(rc(bx, by + 6.0, bw, 6.0), 3.0, 0xFFFFFF, 0.08); if v >= 0.05 { g.round(rc(bx, by + 6.0, (bw * (v / 100.0).min(1.0)).max(6.0), 6.0), 3.0, c, 1.0); } g.text(&if v < 0.05 { "0%".into() } else if v < 10.0 { num(format!("{v:.1}%")) } else { format!("{v:.0}%") }, &self.f[1], rc(lx + rw - 44.0, by, 44.0, 18.0), if v >= 0.05 { TEXT } else { MIST }, 1.0); }
            hits.push((r, Act::Row(k.clone()))); }
        if self.order.is_empty() { g.text(tr("No app matches. Press Esc to clear the search.", "Nicio aplicație găsită. Apasă Esc ca să ștergi căutarea."), &self.f[0], rc(M + 8.0, clip.top + 10.0, 500.0, 30.0), MIST, 1.0); }
        rt.PopAxisAlignedClip(); if self.over > 0.0 { let th = (view * view / tall).max(30.0); g.round(rc(w - 12.0, clip.top + (view - th - 8.0) * self.scroll / self.over, 4.0, th), 2.0, 0xFFFFFF, 0.22); }
        for (mut r, a) in hits { r.top = r.top.max(clip.top); r.bottom = r.bottom.min(clip.bottom); if r.bottom > r.top { self.hits.push((r, a)); } } }
        let gm: HashMap<&str, &Group> = self.s.groups.iter().map(|g| (g.key.as_str(), g)).collect();
        let det = self.sel.as_ref().and_then(|k| gm.get(k.as_str())).map(|a| { let n = a.p.len(); let parts = if n == 1 { a.p[0].label.clone() } else { (if words::ro() { format!("{n} {}procese: ", words::de(n)) } else { format!("{n} processes: ") }) + &a.p.iter().take(4).map(|p| format!("{} {}", if p.label.is_empty() { tr("main", "principal") } else { &p.label }, size(p.u.mem as f64))).collect::<Vec<_>>().join(", ") }; (a.name.clone(), a.about.clone(), a.path.clone(), a.locked, a.p.iter().map(|p| p.started).filter(|t| *t > 0).min().unwrap_or(0), self.low.contains(&a.key), parts) });
        if let Some((name, about, path, locked, st, low, parts)) = det { let y = h - foot; { let g = self.g.as_ref().unwrap(); rt.FillRectangle(&rc(0.0, y, w, foot), g.c(0x1D2442, 1.0)); let f = windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime(); let now = ((f.dwHighDateTime as i64) << 32) | f.dwLowDateTime as i64; let m = ((now - st) / 600_000_000).max(0); let run = if st == 0 { String::new() } else if m < 60 { format!("{} {m} min", tr("Running for", "Merge de")) } else { format!("{} {} h {} min", tr("Running for", "Merge de"), m / 60, m % 60) };
              g.text(&if about.is_empty() { name.clone() } else { format!("{name}, {} {about}", tr("made by", "făcut de")) }, &self.f[0], rc(M, y + 10.0, w - 440.0, 24.0), TEXT, 1.0); g.text(&if parts.is_empty() { run } else { format!("{run}. {parts}") }, &self.f[2], rc(M, y + 35.0, w - 440.0, 20.0), MIST, 1.0); g.text(&if path.is_empty() { if locked { tr("Part of Windows", "Face parte din Windows").into() } else { tr("Runs as administrator, so Windows hides where it is", "Rulează ca administrator, așa că Windows ascunde unde se află").into() } } else { path.clone() }, &self.f[2], rc(M, y + 57.0, w - 440.0, 20.0), MIST, 1.0); }
            if !path.is_empty() { self.button(rc(w - M - 374.0, y + 28.0, 110.0, 36.0), tr("Open folder", "Vezi dosarul"), Act::Folder, false, TEXT); } if locked { self.g.as_ref().unwrap().text(tr("Windows needs this one", "Necesar pentru Windows"), &self.f[5], rc(w - M - 250.0, y + 28.0, 250.0, 36.0), MIST, 1.0); } else { let sure = self.sure.map(|t| t.elapsed().as_secs() < 5).unwrap_or(false); self.button(rc(w - M - 256.0, y + 28.0, 112.0, 36.0), if low { tr("Normal priority", "Revino la normal") } else { tr("Low priority", "Prioritate mică") }, Act::Low, low, TEXT); self.button(rc(w - M - 136.0, y + 28.0, 136.0, 36.0), if sure { tr("Click again to end", "Apasă iar: oprește") } else { tr("End app", "Oprește aplicația") }, Act::End, sure, HOT); } }
        if let Some((n, t)) = &self.note { if t.elapsed().as_secs() < 5 { let r = rc(w / 2.0 - 260.0, h - foot - 54.0, 520.0, 40.0); let g = self.g.as_ref().unwrap(); g.round(r, 20.0, 0x2C3560, 1.0); g.text(n, &self.f[5], r, TEXT, 1.0); } }
        self.tip(w, h - foot);
        if rt.EndDraw(None, None).is_err() { self.g = None; }
        // the 25 ms timer runs only while something is still moving
        if self.view == 0 && self.bl.busy { SetTimer(self.hwnd, 1, 25, None); }
        Ok(())
    }
    fn at(&self, x: f32, y: f32) -> Option<Act> { self.hits.iter().rev().find(|h| hit(&h.0, x, y)).map(|h| h.1.clone()) }
    fn act(&mut self, a: Act) {
        match a { Act::Sort(c) => { self.sort = c; self.scroll = 0.0; self.arrange(true); } Act::Tab(t) => { self.tab = t; self.scroll = 0.0; self.arrange(true); }
            Act::View(v) => { if v != self.view { self.view = v; self.scroll = 0.0; self.bl.regroup(); if self.keep { if let Some(p) = view_file() { let _ = std::fs::write(p, ["blocks", "cards", "pc"][v as usize % 3]); } } } }
            Act::Rest => { // a look at the small apps: the switch is not remembered
                let first = self.order.iter().position(|k| !self.bl.keys().contains(k)).unwrap_or(0); self.view = 1; self.hover = None; let cols = self.cols.max(1); self.scroll = (first / cols) as f32 * (CARD + 12.0); }
            Act::Row(k) => { self.sure = None; self.sel = if self.sel.as_ref() == Some(&k) { None } else { Some(k) }; } Act::Clear => { self.find.clear(); self.arrange(true); } Act::Search => {}
            Act::Folder => { if let Some(g) = self.picked() { let p = HSTRING::from(format!("/select,\"{}\"", g.path)); unsafe { ShellExecuteW(None, w!("open"), w!("explorer.exe"), &p, None, SW_SHOWNORMAL); } } }
            Act::Low => { if let Some(g) = self.picked() { let on = !self.low.contains(&g.key); let bad = slow(&g.p.iter().map(|p| p.pid).collect::<Vec<_>>(), on); if on { self.low.insert(g.key.clone()); } else { self.low.remove(&g.key); } let n = g.name.clone(); self.say(if words::ro() { if bad > 0 { format!("Windows nu a permis asta pentru {bad} din {} procese: {n}", g.p.len()) } else if on { format!("{n} lasă acum alte aplicații înainte") } else { format!("{n} are iar prioritate normală") } } else if bad > 0 { format!("Windows did not allow this for {bad} of {} processes of {n}", g.p.len()) } else if on { format!("{n} now lets other apps go first") } else { format!("{n} has normal priority again") }); } }
            Act::End => { if let Some(g) = self.picked() { if g.locked { return; } if self.sure.map(|t| t.elapsed().as_secs() < 5).unwrap_or(false) { self.sure = None; let bad = end(&g.p.iter().map(|p| p.pid).collect::<Vec<_>>()); let n = &g.name; self.say(match (words::ro(), bad > 0) { (false, true) => format!("{n} needs administrator rights to be ended"), (false, false) => format!("{n} was ended"), (true, true) => format!("Pentru a opri {n} e nevoie de drepturi de administrator"), (true, false) => format!("Am oprit {n}") }); } else { self.sure = Some(Instant::now()); } } } }
        self.redraw();
    }
    fn picked(&self) -> Option<Group> { let k = self.sel.as_ref()?; self.s.groups.iter().find(|g| g.key == *k).cloned() }
    fn arrow(&mut self, dx: i32, dy: i32) { if self.view == 1 { self.step(dx + dy * self.cols as i32); } else if let Some(k) = self.bl.neighbour(self.sel.as_deref(), dx as f32, dy as f32) { self.sel = Some(k); self.sure = None; self.redraw(); } }
    fn step(&mut self, d: i32) { if self.order.is_empty() { return; } let i = self.sel.as_ref().and_then(|k| self.order.iter().position(|x| x == k)).map(|i| i as i32 + d).unwrap_or(0).clamp(0, self.order.len() as i32 - 1) as usize; self.sel = Some(self.order[i].clone()); self.sure = None; let y = (i / self.cols) as f32 * (CARD + 12.0); let v = self.list.bottom - self.list.top - 92.0; if y < self.scroll { self.scroll = y; } else if y + CARD > self.scroll + v { self.scroll = y + CARD - v; } self.redraw(); }
}
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f))) }
static WAKE: AtomicIsize = AtomicIsize::new(0);
static SLEEP: AtomicBool = AtomicBool::new(false);
fn worker(h: isize) { std::thread::spawn(move || unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); let mut r = Reader::new(); let ev = HANDLE(WAKE.load(SeqCst) as _); WaitForSingleObject(ev, 250); loop { let b = Box::into_raw(Box::new(r.read())); if PostMessageW(HWND(h as _), NEW, WPARAM(0), LPARAM(b as isize)).is_err() { drop(Box::from_raw(b)); return; } WaitForSingleObject(ev, if SLEEP.load(SeqCst) { INFINITE } else { 1000 }); } }); }

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let xy = |a: &App| { let s = a.dpi(); ((lp.0 & 0xffff) as i16 as f32 / s, ((lp.0 >> 16) & 0xffff) as i16 as f32 / s) };
    match m {
        WM_ACTIVATE => { if (wp.0 & 0xffff) != 0 && words::load() { with(|a| { a.arrange(true); a.redraw(); }); } return DefWindowProcW(h, m, wp, lp); }
        NEW => { let s = Box::from_raw(lp.0 as *mut Snap); with(|a| { a.feed(*s); a.bl.snap = false; if GetForegroundWindow() != h { a.bl.snap = !hit(&a.list, a.mouse.0, a.mouse.1); for r in &mut a.ring { r.0 = r.1; } } }); SetTimer(h, 1, 25, None); }
        WM_PAINT => { with(|a| a.draw()); let _ = ValidateRect(h, None); }
        WM_ERASEBKGND => return LRESULT(1),
        WM_SIZE => { let min = wp.0 == 1; let was = SLEEP.swap(min, SeqCst); if was && !min { let _ = SetEvent(HANDLE(WAKE.load(SeqCst) as _)); } if !min { with(|a| { if let Some(g) = &a.g { let _ = g.rt.Resize(&D2D_SIZE_U { width: (lp.0 & 0xffff) as u32, height: ((lp.0 >> 16) & 0xffff) as u32 }); } a.redraw(); }); } }
        WM_DPICHANGED => { with(|a| a.g = None); let r = &*(lp.0 as *const RECT); let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); }
        WM_GETMINMAXINFO => { let s = GetDpiForWindow(h).max(96) as i32; (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (960 * s / 96).min(GetSystemMetrics(SM_CXSCREEN) * 9 / 10), y: (640 * s / 96).min(GetSystemMetrics(SM_CYSCREEN) * 8 / 10) }; }
        WM_MOUSEMOVE => { with(|a| { a.mouse = xy(a); let n = a.at(a.mouse.0, a.mouse.1); a.bl.snap = false; if n != a.hover { a.hover = n; a.redraw(); } else if a.view == 0 && matches!(n, Some(Act::Row(_) | Act::Rest)) { a.redraw(); } }); let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }; let _ = TrackMouseEvent(&mut t); }
        0x02A3 => { with(|a| { a.mouse = (-1.0, -1.0); a.hover = None; a.arrange(true); a.redraw(); }); }
        WM_LBUTTONDOWN => { with(|a| { let (x, y) = xy(a); let c = a.at(x, y); a.clicked = c.clone(); a.bl.snap = false; if let Some(c) = c { a.act(c); } }); SetTimer(h, 1, 25, None); }
        WM_LBUTTONDBLCLK => { with(|a| { let (x, y) = xy(a); let now = a.at(x, y);
            // in the blocks the first click may have moved things: the second click means what the first one hit
            let now = match a.clicked.clone() { Some(Act::Rest) => None, Some(Act::Row(k)) if a.view == 0 => Some(Act::Row(k)), _ => now };
            match now { Some(Act::Row(k)) => { a.sel = Some(k); a.act(Act::Folder); } Some(c) => a.act(c), None => {} } }); }
        WM_TIMER => { if !with(|a| { let m = a.glide(); a.redraw(); m }).unwrap_or(false) { let _ = KillTimer(h, 1); } }
        WM_MOUSEWHEEL => { let d = ((wp.0 >> 16) & 0xffff) as i16 as f32 / 120.0; with(|a| { a.scroll = (a.scroll - d * 100.0).clamp(0.0, a.over); a.redraw(); }); }
        WM_SETCURSOR if (lp.0 & 0xffff) as u32 == HTCLIENT => { let hand = with(|a| matches!(a.hover, Some(ref x) if !matches!(x, Act::Row(_)))).unwrap_or(false); SetCursor(LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).unwrap_or_default()); return LRESULT(1); }
        WM_CHAR => { with(|a| { match char::from_u32(wp.0 as u32) { Some('\u{8}') => { a.find.pop(); } Some('\u{1b}') => { if a.find.is_empty() { a.sel = None; } a.find.clear(); } Some(c) if !c.is_control() && a.find.chars().count() < 26 => a.find.push(c), _ => return } a.scroll = 0.0; a.arrange(true); a.redraw(); }); }
        WM_KEYDOWN => { with(|a| match VIRTUAL_KEY(wp.0 as u16) { VK_DOWN => a.arrow(0, 1), VK_UP => a.arrow(0, -1), VK_RIGHT => a.arrow(1, 0), VK_LEFT => a.arrow(-1, 0), VK_DELETE => a.act(Act::End), _ => {} }); }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}
fn main() -> Result<()> { unsafe {
    words::load();
    let args: Vec<String> = std::env::args().collect(); let shot = args.get(1).map(|a| a == "--shot").unwrap_or(false);
    if args.get(1).map(|a| a == "--end").unwrap_or(false) { std::process::exit(end(&[args.get(2).and_then(|a| a.parse().ok()).unwrap_or(0)]) as i32); }
    let _m = CreateMutexW(None, true, w!("DaniTasks.One"))?; if !shot && GetLastError() == ERROR_ALREADY_EXISTS { if let Ok(h) = FindWindowW(w!("DaniTasks"), None) { let _ = ShowWindow(h, SW_RESTORE); let _ = SetForegroundWindow(h); } return Ok(()); }
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?; let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); let inst: HINSTANCE = GetModuleHandleW(None)?.into(); let ico = LoadIconW(inst, PCWSTR(1 as _)).unwrap_or_default(); let class = if shot { w!("DaniTasksShot") } else { w!("DaniTasks") };
    RegisterClassExW(&WNDCLASSEXW { cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32, style: CS_DBLCLKS, lpfnWndProc: Some(wndproc), hInstance: inst, hIcon: ico, hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: class, ..Default::default() });
    let s = GetDpiForSystem().max(96) as i32; let (w, h) = if shot { (1120 * s / 96, 820 * s / 96) } else { ((1120 * s / 96).min(GetSystemMetrics(SM_CXSCREEN) * 96 / 100), (820 * s / 96).min((GetSystemMetrics(SM_CYSCREEN) - 60) * 96 / 100)) }; let (x, y) = if shot { (-6000, 0) } else { ((GetSystemMetrics(SM_CXSCREEN) - w) / 2, ((GetSystemMetrics(SM_CYSCREEN) - 48 - h) / 2).max(0)) };
    let hw = CreateWindowExW(if shot { WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW } else { Default::default() }, class, w!("Dani Tasks"), WS_OVERLAPPEDWINDOW, x, y, w, h, None, None, inst, None)?; let on = BOOL(1); let _ = DwmSetWindowAttribute(hw, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4); let _ = DwmExtendFrameIntoClientArea(hw, &windows::Win32::UI::Controls::MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 }); let acrylic = 3i32; let _ = DwmSetWindowAttribute(hw, DWMWA_SYSTEMBACKDROP_TYPE, &acrylic as *const _ as _, 4);
    let app = App::new(hw)?; APP.with(|a| *a.borrow_mut() = Some(app)); if shot { return picture(hw, &args); }
    with(|a| { a.keep = true; if view_file().and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|t| { a.view = match t.trim() { "cards" => 1, "pc" => 2, _ => 0 }; false }) {} });
    WAKE.store(CreateEventW(None, false, false, None)?.0 as isize, SeqCst); worker(hw.0 as isize); let _ = ShowWindow(hw, SW_SHOW); let mut m = MSG::default(); while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); } APP.with(|a| *a.borrow_mut() = None); Ok(())
} }
/// --shot NAME [app to open] [1-5: what to sort by]: measures, saves a picture of the window (outside the screen) and the numbers as text.
/// Extras: --demo (made-up gaming apps), --quiet (no app uses graphics), --cards, --size WIDTHxHEIGHT, --hover APP, --mid (picture while blocks glide), --run SECONDS (measures the cost of running).
unsafe fn picture(h: HWND, all: &[String]) -> Result<()> {
    let has = |f: &str| all.iter().any(|a| a == f); let after = |f: &str| all.iter().position(|a| a == f).and_then(|i| all.get(i + 1)).cloned();
    let mut args: Vec<String> = vec![]; let mut it = all.iter(); while let Some(a) = it.next() { match a.as_str() { "--size" | "--hover" | "--run" => { it.next(); } "--demo" | "--quiet" | "--cards" | "--mid" | "--pc" => {} _ => args.push(a.clone()) } }
    let (demo, quiet) = (has("--demo"), has("--quiet"));
    let out = args.get(2).cloned().unwrap_or("shot".into()); let mut r = Reader::new(); let mut log = String::new();
    if let Some((w, ht)) = after("--size").and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse::<i32>().ok()?, b.parse::<i32>().ok()?)))) { let s = GetDpiForWindow(h).max(96) as i32; let _ = SetWindowPos(h, None, -6000, 0, w * s / 96, ht * s / 96, SWP_NOZORDER | SWP_NOACTIVATE); }
    if has("--cards") { with(|a| a.view = 1); } if has("--pc") { with(|a| a.view = 2); }
    let _ = ShowWindow(h, SW_SHOWNOACTIVATE); let mut ms = vec![];
    for i in 0..4 { std::thread::sleep(std::time::Duration::from_millis(1000)); let s = r.read(); ms.push(s.ms); if !demo { with(|a| a.feed(s)); } else if i == 0 { with(|a| a.feed(demo::snap(0, quiet))); } }
    let cpu = || { let (mut c, mut e, mut k, mut u) = Default::default(); let _ = GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u); let f = |x: FILETIME| (((x.dwHighDateTime as u64) << 32) | x.dwLowDateTime as u64) as f64 / 1e4; f(k) + f(u) };
    let c = cpu(); for _ in 0..20 { r.read(); } log += &format!("cpu per read {:.1} ms", (cpu() - c) / 20.0);
    with(|a| { let _ = a.draw(); a.bl.settle(); let _ = a.draw(); }); let c = cpu(); for _ in 0..200 { with(|a| { let _ = a.draw(); }); } log += &format!(", per draw {:.2} ms cpu", (cpu() - c) / 200.0);
    let c = cpu(); std::thread::sleep(std::time::Duration::from_millis(2000)); log += &format!(", idle {:.1} ms/s\n", (cpu() - c) / 2.0);
    with(|a| {
        if let Some(k) = args.get(3).filter(|n| !n.is_empty() && *n != "-").and_then(|n| a.s.groups.iter().find(|g| g.name.to_lowercase().contains(&n.to_lowercase())).map(|g| g.key.clone())) { a.sel = Some(k); }
        if let Some(v) = args.get(4).and_then(|v| v.parse::<u8>().ok()) { a.act(Act::Sort(v.clamp(1, 5) as usize)); }
        for r in &mut a.ring { r.0 = r.1; } let _ = a.draw(); a.bl.settle(); let e = a.draw();
        let t = Instant::now(); for _ in 0..50 { let _ = a.draw(); } log += &format!("read ms {ms:.1?}, draw {e:?} {:.2?} each\n", t.elapsed() / 50);
        let list = |a: &App| a.bl.keys().iter().map(|k| { let r = a.bl.rect(k).unwrap_or_default(); format!("  {:?} x {:.0} y {:.0} w {:.0} h {:.0}", k.rsplit('\\').next().unwrap_or(k), r.left, r.top, r.right - r.left, r.bottom - r.top) }).collect::<Vec<_>>().join("\n");
        log += &format!("area {:?}\nblocks:\n{}\n", a.list, list(a));
        if let Some(n) = after("--hover") {
            let key = a.bl.keys().iter().find(|k| k.to_lowercase().contains(&n.to_lowercase()) || (n == "rest" && *k == blocks::REST)).cloned();
            if let Some(b) = key.as_ref().and_then(|k| a.bl.rect(k)) {
                a.mouse = (b.left + (b.right - b.left) * 0.4, b.top + (b.bottom - b.top) * 0.4); a.hover = a.at(a.mouse.0, a.mouse.1);
                let before = a.bl.keys().to_vec(); let step = if demo { demo::snap(1, quiet) } else { std::thread::sleep(std::time::Duration::from_millis(1000)); r.read() }; a.feed(step);
                for _ in 0..30 { let _ = a.draw(); } std::thread::sleep(std::time::Duration::from_millis(300)); let _ = a.draw();
                let kept: Vec<&String> = before.iter().filter(|k| a.bl.keys().contains(k)).collect(); let same = kept.iter().copied().eq(a.bl.keys().iter());
                log += &format!("hover {:?}: order kept after new numbers: {same}; still moving: {}\nafter:\n{}\n", a.hover.as_ref().map(|h| match h { Act::Row(k) => k.clone(), _ => "rest or button".into() }), a.bl.busy, list(a));
            }
        }
        if has("--mid") { a.feed(demo::snap(1, quiet)); let _ = a.draw(); std::thread::sleep(std::time::Duration::from_millis(70)); let _ = a.draw(); log += &format!("mid glide, moving: {}\n", a.bl.busy); }
        // the running program for a while: one reading a second, then a picture every 31 ms for as long as something moves
        if let Some(n) = after("--run").and_then(|v| v.parse::<u32>().ok()) {
            a.hover = None; a.mouse = (-1.0, -1.0); let (mut frames, mut glides) = (0, 0); let c = cpu(); let t = Instant::now();
            for _ in 0..n { let second = Instant::now(); a.feed(r.read()); let _ = a.draw(); frames += 1; glides += a.bl.busy as u32; while (a.glide() || a.bl.busy) && second.elapsed().as_millis() < 960 { std::thread::sleep(std::time::Duration::from_millis(31)); let _ = a.draw(); frames += 1; } std::thread::sleep(std::time::Duration::from_millis(1000).saturating_sub(second.elapsed())); }
            log += &format!("running {n} s sorted by {}: {:.1} ms cpu per second, {:.1} pictures per second, {glides} of {n} readings moved blocks\n", a.sort, (cpu() - c) / t.elapsed().as_secs_f64(), frames as f64 / t.elapsed().as_secs_f64());
        }
        // arrow keys: walk right, down, left, up from the first block
        if a.view == 0 { let mut cur: Option<String> = None; let mut walk = vec![]; for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)] { if let Some(k) = a.bl.neighbour(cur.as_deref(), dx, dy) { cur = Some(k); } walk.push(cur.clone().unwrap_or_default().rsplit('\\').next().unwrap_or("").to_string()); } log += &format!("arrows: {walk:?}\n"); }
        log += &format!("cpu {:.1} ghz {:.2} cores {} mem {} of {} procs {} net {:?}\n", a.s.cpu, a.s.ghz, a.s.cores.len(), size(a.s.mem.0 as f64), size(a.s.mem.1 as f64), a.s.procs, a.s.net);
        for g in &a.s.gpu { log += &format!("gpu {} {}% {} of {} {}C {}W\n", g.name, g.load, size(g.used as f64), size(g.total as f64), g.temp, g.watt); }
        for d in &a.s.disk { log += &format!("disk {} {:.1}% {}/s\n", d.name, d.busy, size(d.rate)); }
        for k in a.order.iter().take(20) { if let Some(g) = a.s.groups.iter().find(|g| g.key == *k) { log += &format!("{} | cpu {:.2} mem {} gpu {:.1} vram {} disk {}/s\n", g.name, g.u.cpu, size(g.u.mem as f64), g.u.gpu, size(g.u.vram as f64), size(g.u.disk)); } } });
    let mut r = RECT::default(); GetClientRect(h, &mut r)?; let (w, ht) = (r.right, r.bottom); let dc = GetDC(None); let md = CreateCompatibleDC(dc); let bm = CreateCompatibleBitmap(dc, w, ht); SelectObject(md, bm); let _ = PrintWindow(h, md, PRINT_WINDOW_FLAGS(3)); let mut bi = BITMAPINFO::default(); bi.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -ht, biPlanes: 1, biBitCount: 32, ..Default::default() }; let mut px = vec![0u8; (w * ht * 4) as usize]; GetDIBits(md, bm, 0, ht as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
    let mut f = b"BM".to_vec(); f.extend(((54 + px.len()) as u32).to_le_bytes()); f.extend([0u8; 4]); f.extend(54u32.to_le_bytes()); f.extend(40u32.to_le_bytes()); f.extend(w.to_le_bytes()); f.extend((-ht).to_le_bytes()); f.extend(1u16.to_le_bytes()); f.extend(32u16.to_le_bytes()); f.extend([0u8; 24]); f.extend(px); let _ = std::fs::write(format!("{out}.bmp"), f); let _ = std::fs::write(format!("{out}.txt"), log); APP.with(|a| *a.borrow_mut() = None); let _ = DestroyWindow(h); Ok(())
}
