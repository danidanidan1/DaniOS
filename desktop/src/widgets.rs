//! Cards at the left and right of the wallpaper: this PC, drives, music, calendar and the year.
//! Everything slow (graphics card, disks, files, Windows media, sound capture) lives on background threads; the drawing thread only copies their results.
//! The threads sleep when nothing is drawn and end when the wallpaper closes its window (full-screen games).
use std::collections::{VecDeque};
use std::sync::{atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}, mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{s, w, Interface, Result, GUID, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Media::Control::{GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status};
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dxgi::Common::*, Imaging::*};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::{Com::*, LibraryLoader::*, SystemInformation::*, Threading::*};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};

const BANDS: usize = 28;
const WIDTH: f32 = 340.0;
const PLAYER: f32 = 224.0;
const BUTTONS: [(f32, f32); 3] = [(150.0, 17.0), (200.0, 21.0), (250.0, 17.0)];
const TEAL: u32 = 0x4FD1C5;
const VIOLET: u32 = 0xA78BFA;
const BLUE: u32 = 0x5B9DFF;
const PINK: u32 = 0xF59FC0;
const WHITE: u32 = 0xFFFFFF;
const MUTED: u32 = 0x9BA3BA;

use crate::words::{self, tr};
// ---------------------------------------------------------------- dates

/// Days since 1 January 1970.
pub fn day_number(y: i32, m: u32, d: u32) -> i32 { let y = if m <= 2 { y - 1 } else { y }; let era = y.div_euclid(400); let yoe = y - era * 400; let mp = (m as i32 + 9) % 12; let doy = (153 * mp + 2) / 5 + d as i32 - 1; era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468 }
fn today() -> SYSTEMTIME { unsafe { GetLocalTime() } }
/// 1 from 1 December to 10 January, else 0 (the shader lets it snow).
pub fn snow() -> f32 { let t = today(); (t.wMonth == 12 || (t.wMonth == 1 && t.wDay <= 10)) as u8 as f32 }

// ---------------------------------------------------------------- shared data

#[derive(Clone, Default)]
struct Sys { cpu: f32, gpu: Option<(f32, u32)>, mem: (u64, u64), drives: Vec<(char, u64, u64)>, up: u64, history: VecDeque<(f32, f32)>, at: Option<Instant> }
#[derive(Clone, Default)]
struct Music { title: String, artist: String, playing: bool, pos: f64, dur: f64, at: Option<Instant>, art: Option<Arc<(u32, Vec<u8>)>>, art_id: u64 }
#[derive(Default)]
struct Data { sys: Sys, music: Music, version: u64 }
struct Link { data: Mutex<Data>, bands: Mutex<[f32; BANDS]>, stop: AtomicBool, seen: AtomicU64, listen: AtomicBool, start: Instant }
impl Link {
    fn over(&self) -> bool { self.stop.load(Relaxed) }
    /// Was a picture drawn in the last two seconds?
    fn watched(&self) -> bool { (self.start.elapsed().as_millis() as u64).saturating_sub(self.seen.load(Relaxed)) < 2000 }
    fn change(&self, f: impl FnOnce(&mut Data)) { if let Ok(mut d) = self.data.lock() { f(&mut d); d.version += 1; } }
}

// ---------------------------------------------------------------- system thread

/// The graphics card with the most memory, through the driver's nvml.dll.
struct Nv { card: *mut std::ffi::c_void, load: unsafe extern "C" fn(*mut std::ffi::c_void, *mut u32) -> i32, temp: unsafe extern "C" fn(*mut std::ffi::c_void, u32, *mut u32) -> i32, end: unsafe extern "C" fn() -> i32 }
impl Nv {
    unsafe fn open() -> Option<Nv> { if std::env::var_os("DANI_NO_NVIDIA").is_some() { return None; }
        let m = LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?; let f = |n| GetProcAddress(m, n).map(|f| f as usize);
        let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(f(s!("nvmlInit_v2"))?);
        let count: unsafe extern "C" fn(*mut u32) -> i32 = std::mem::transmute(f(s!("nvmlDeviceGetCount_v2"))?);
        let by: unsafe extern "C" fn(u32, *mut *mut std::ffi::c_void) -> i32 = std::mem::transmute(f(s!("nvmlDeviceGetHandleByIndex_v2"))?);
        let memory: unsafe extern "C" fn(*mut std::ffi::c_void, *mut u64) -> i32 = std::mem::transmute(f(s!("nvmlDeviceGetMemoryInfo"))?);
        type Load = unsafe extern "C" fn(*mut std::ffi::c_void, *mut u32) -> i32; type Temp = unsafe extern "C" fn(*mut std::ffi::c_void, u32, *mut u32) -> i32; type End = unsafe extern "C" fn() -> i32;
        let (load, temp, end): (Load, Temp, End) = (std::mem::transmute(f(s!("nvmlDeviceGetUtilizationRates"))?), std::mem::transmute(f(s!("nvmlDeviceGetTemperature"))?), std::mem::transmute(f(s!("nvmlShutdown"))?));
        if init() != 0 { return None; }
        let mut n = 0; count(&mut n); let mut best = (0u64, std::ptr::null_mut());
        for i in 0..n { let mut h = std::ptr::null_mut(); if by(i, &mut h) == 0 { let mut m = [0u64; 3]; if memory(h, m.as_mut_ptr()) == 0 && m[0] > best.0 { best = (m[0], h); } } }
        if best.0 == 0 { end(); return None; }
        Some(Nv { card: best.1, load, temp, end })
    }
    unsafe fn read(&self) -> Option<(f32, u32)> { let mut u = [0u32; 2]; let mut t = 0; if (self.load)(self.card, u.as_mut_ptr()) != 0 || (self.temp)(self.card, 0, &mut t) != 0 { return None; } Some((u[0] as f32, t)) }
}
impl Drop for Nv { fn drop(&mut self) { unsafe { (self.end)(); } } }


fn system_thread(link: Arc<Link>) {
    unsafe {
        let nv = Nv::open(); let other = if nv.is_none() { crate::hard::Engines::open() } else { None }; let mut last: Option<(u64, u64)> = None; let mut tick = 0u32; let mut seen = None;
        let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
        let mut drives_at: Option<Instant> = None;
        while !link.over() {
            if tick > 1 && !link.watched() { std::thread::park_timeout(Duration::from_millis(500)); last = None; continue; }
            let drives = if drives_at.map(|a| a.elapsed().as_secs() >= 15).unwrap_or(true) {
                drives_at = Some(Instant::now());
                Some(crate::hard::disks().into_iter().take(8).collect::<Vec<_>>())
            } else { None };
            let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default()); let mut cpu = None;
            if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() { let now = (t(idle), t(kernel) + t(user)); if let Some(o) = last { let all = now.1.saturating_sub(o.1).max(1) as f32; cpu = Some((100.0 * (1.0 - now.0.saturating_sub(o.0) as f32 / all)).clamp(0.0, 100.0)); } last = Some(now); }
            let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() }; let mem = if GlobalMemoryStatusEx(&mut m).is_ok() { (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys) } else { (0, 0) };
            let gpu = if crate::hard::battery() && tick % 10 != 0 { seen } else { None }.or_else(|| nv.as_ref().and_then(|n| n.read()).or_else(|| other.as_ref().and_then(|o| o.read()).map(|l| (l, 0)))); seen = gpu; let up = GetTickCount64() / 1000;
            link.change(|d| { let s = &mut d.sys; if let Some(c) = cpu { s.cpu = c; s.history.push_back((c, gpu.map(|g| g.0).unwrap_or(0.0))); while s.history.len() > 62 { s.history.pop_front(); } s.at = Some(Instant::now()); } s.gpu = gpu; s.mem = mem; s.up = up; if let Some(v) = drives { s.drives = v; } });
            tick += 1; std::thread::park_timeout(Duration::from_millis(if tick < 2 { 250 } else { 1000 }));
        }
    }
}

// ---------------------------------------------------------------- music thread

/// Album art of any format, as a 192 pixel premultiplied picture.
unsafe fn decode(bytes: &[u8]) -> Result<(u32, Vec<u8>)> {
    const N: u32 = 192;
    let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL)?; let st = f.CreateStream()?; st.InitializeFromMemory(bytes)?;
    let frame = f.CreateDecoderFromStream(&st, std::ptr::null::<GUID>(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
    let (mut w, mut h) = (0, 0); frame.GetSize(&mut w, &mut h)?; let side = w.min(h).max(1);
    let cut = f.CreateBitmapClipper()?; cut.Initialize(&frame, &WICRect { X: ((w - side) / 2) as i32, Y: ((h - side) / 2) as i32, Width: side as i32, Height: side as i32 })?;
    let small = f.CreateBitmapScaler()?; small.Initialize(&cut, N, N, WICBitmapInterpolationModeFant)?;
    let c = f.CreateFormatConverter()?; c.Initialize(&small, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    let mut v = vec![0u8; (N * N * 4) as usize]; c.CopyPixels(std::ptr::null(), N * 4, &mut v)?; Ok((N, v))
}
pub unsafe fn thumbnail(r: windows::Storage::Streams::IRandomAccessStreamReference) -> Result<(u32, Vec<u8>)> {
    let st = r.OpenReadAsync()?.get()?; let n = st.Size()?.min(16 << 20) as u32;
    let rd = windows::Storage::Streams::DataReader::CreateDataReader(&st)?; let got = rd.LoadAsync(n)?.get()?; let mut v = vec![0u8; got as usize]; rd.ReadBytes(&mut v)?; decode(&v)
}
fn music_thread(link: Arc<Link>, orders: mpsc::Receiver<u8>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut manager: Option<Manager> = None; let (mut key, mut art, mut art_id, mut tries): (String, Option<Arc<(u32, Vec<u8>)>>, u64, u32) = (String::new(), None, 0, 0);
        while !link.over() {
            if manager.is_none() { manager = Manager::RequestAsync().and_then(|a| a.get()).ok(); }
            let session = manager.as_ref().and_then(|m| m.GetCurrentSession().ok());
            match orders.recv_timeout(Duration::from_millis(if link.watched() { 1000 } else { 500 })) {
                Ok(o) => { if let Some(s) = &session { let _ = match o { 0 => s.TrySkipPreviousAsync(), 1 => s.TryTogglePlayPauseAsync(), _ => s.TrySkipNextAsync() }.and_then(|a| a.get()); } std::thread::sleep(Duration::from_millis(120)); }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => {}
            }
            if link.over() { break; }
            if !link.watched() { continue; }
            let session = manager.as_ref().and_then(|m| m.GetCurrentSession().ok());
            let mut m = Music::default();
            if let Some(s) = session {
                if let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|a| a.get()) {
                    m.title = p.Title().map(|x| x.to_string()).unwrap_or_default(); m.artist = p.Artist().map(|x| x.to_string()).unwrap_or_default();
                    let now = format!("{}\n{}", m.title, m.artist); if now != key { key = now; art = None; art_id += 1; tries = 0; }
                    // some players hand over the picture a moment after the title
                    if art.is_none() && tries < 4 && !m.title.is_empty() { tries += 1; if let Some(a) = p.Thumbnail().ok().and_then(|t| thumbnail(t).ok()) { art = Some(Arc::new(a)); art_id += 1; } }
                }
                m.playing = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).map(|x| x == Status::Playing).unwrap_or(false);
                if let Ok(t) = s.GetTimelineProperties() {
                    let sec = |x: windows::core::Result<windows::Foundation::TimeSpan>| x.map(|v| v.Duration as f64 / 1e7).unwrap_or(0.0);
                    let start = sec(t.StartTime()); m.dur = (sec(t.EndTime()) - start).max(0.0); m.pos = (sec(t.Position()) - start).max(0.0);
                    if m.playing { let f = GetSystemTimeAsFileTime(); let now = ((f.dwHighDateTime as i64) << 32) | f.dwLowDateTime as i64; let age = t.LastUpdatedTime().map(|u| (now - u.UniversalTime) as f64 / 1e7).unwrap_or(0.0); if age > 0.0 && age < 36000.0 { m.pos += age; } }
                }
                m.at = Some(Instant::now());
            }
            m.art = art.clone(); m.art_id = art_id; link.change(|d| d.music = m);
        }
    }
}

// ---------------------------------------------------------------- sound capture thread

fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len(); let mut j = 0;
    for i in 1..n { let mut bit = n >> 1; while j & bit != 0 { j ^= bit; bit >>= 1; } j |= bit; if i < j { re.swap(i, j); im.swap(i, j); } }
    let mut len = 2;
    while len <= n { let a = -std::f32::consts::TAU / len as f32; let (ws, wc) = a.sin_cos(); for start in (0..n).step_by(len) { let (mut cr, mut ci) = (1.0f32, 0.0f32); for k in 0..len / 2 { let (x, y) = (start + k, start + k + len / 2); let (tr, ti) = (re[y] * cr - im[y] * ci, re[y] * ci + im[y] * cr); re[y] = re[x] - tr; im[y] = im[x] - ti; re[x] += tr; im[x] += ti; (cr, ci) = (cr * wc - ci * ws, cr * ws + ci * wc); } } len <<= 1; }
}
/// Loudness of 28 bands, spaced like the ear hears them, each 0 to 1.
fn spectrum(ring: &[f32], rate: f32) -> [f32; BANDS] {
    let n = ring.len(); let mut re: Vec<f32> = ring.iter().enumerate().map(|(i, v)| v * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos())).collect(); let mut im = vec![0.0; n]; fft(&mut re, &mut im);
    let mut out = [0.0; BANDS]; let edge = |i: usize| (45.0 * (15000.0f32 / 45.0).powf(i as f32 / BANDS as f32) * n as f32 / rate) as usize; let mut from = edge(0).max(1);
    for (i, o) in out.iter_mut().enumerate() { let to = edge(i + 1).clamp(from + 1, n / 2); let p = (from..to).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).fold(0.0f32, f32::max) * 4.0 / n as f32; let db = 20.0 * (p + 1e-9).log10() + i as f32 * 0.55; *o = ((db + 52.0) / 44.0).clamp(0.0, 1.0); from = to.min(n / 2 - 1); }
    out
}
unsafe fn capture(link: &Link) -> Result<()> {
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let id = |d: &IMMDevice| d.GetId().map(|p| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s }).unwrap_or_default();
    let dev = en.GetDefaultAudioEndpoint(eRender, eMultimedia)?; let mine = id(&dev); let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
    let f = client.GetMixFormat()?; let (channels, rate, bits) = ((*f).nChannels as usize, (*f).nSamplesPerSec as f32, (*f).wBitsPerSample);
    let ok = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, f, None); CoTaskMemFree(Some(f as _)); ok?;
    if channels == 0 || (bits != 32 && bits != 16) { return Ok(()); }
    let cap: IAudioCaptureClient = client.GetService()?; client.Start()?;
    let mut ring = vec![0.0f32; 1024]; let mut heard = Instant::now(); let mut checked = Instant::now();
    while !link.over() && link.listen.load(Relaxed) && link.watched() {
        std::thread::sleep(Duration::from_millis(16));
        let mut fresh = false;
        while cap.GetNextPacketSize()? > 0 {
            let (mut p, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32); cap.GetBuffer(&mut p, &mut frames, &mut flags, None, None)?;
            let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0; let n = frames as usize; let take = n.min(ring.len()); ring.rotate_left(take); let at = ring.len() - take;
            for i in 0..take { let fr = n - take + i; ring[at + i] = if silent || p.is_null() { 0.0 } else if bits == 32 { (0..channels).map(|c| (p as *const f32).add(fr * channels + c).read_unaligned()).sum::<f32>() / channels as f32 } else { (0..channels).map(|c| (p as *const i16).add(fr * channels + c).read_unaligned() as f32 / 32768.0).sum::<f32>() / channels as f32 }; }
            cap.ReleaseBuffer(frames)?; fresh = true;
        }
        if fresh { heard = Instant::now(); let b = spectrum(&ring, rate); if let Ok(mut x) = link.bands.lock() { *x = b; } }
        else if heard.elapsed().as_millis() > 120 { ring.fill(0.0); if let Ok(mut x) = link.bands.lock() { *x = [0.0; BANDS]; } }
        if checked.elapsed().as_secs() >= 5 { checked = Instant::now(); if id(&en.GetDefaultAudioEndpoint(eRender, eMultimedia)?) != mine { break; } }
    }
    client.Stop()
}
fn sound_thread(link: Arc<Link>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        while !link.over() {
            if link.listen.load(Relaxed) && link.watched() { let failed = capture(&link).is_err(); if let Ok(mut x) = link.bands.lock() { *x = [0.0; BANDS]; } if failed { std::thread::park_timeout(Duration::from_secs(3)); continue; } }
            std::thread::park_timeout(Duration::from_millis(250));
        }
    }
}

#[test] fn low_rates() { for rate in [8000.0, 16000.0, 22050.0, 44100.0, 192000.0] { let ring: Vec<f32> = (0..1024).map(|i| (i as f32 * 0.7).sin()).collect(); assert!(spectrum(&ring, rate).iter().all(|v| (0.0..=1.0).contains(v)), "{rate}"); } }

// ---------------------------------------------------------------- drawing

fn rc(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F { D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h } }
fn pt(x: f32, y: f32) -> D2D_POINT_2F { D2D_POINT_2F { x, y } }
fn color(c: u32, a: f32) -> D2D1_COLOR_F { let f = |s: u32| ((c >> s) & 255) as f32 / 255.0; D2D1_COLOR_F { r: f(16), g: f(8), b: f(0), a } }
/// 0 to 1 with a small overshoot.
fn pop(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); 1.0 + 2.2 * (t - 1.0).powi(3) + 1.2 * (t - 1.0).powi(2) }

struct Fonts { head: IDWriteTextFormat, small: IDWriteTextFormat, small_right: IDWriteTextFormat, small_mid: IDWriteTextFormat, song: IDWriteTextFormat, number: IDWriteTextFormat, day: IDWriteTextFormat, day_bold: IDWriteTextFormat, hello: IDWriteTextFormat, icon: IDWriteTextFormat, icon_big: IDWriteTextFormat, arrow: IDWriteTextFormat }

/// One card being drawn: origin on screen, scale and how visible it is.
struct Card<'a> { rt: &'a ID2D1RenderTarget, br: &'a ID2D1SolidColorBrush, x: f32, y: f32, k: f32, a: f32 }
impl Card<'_> {
    fn r(&self, x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F { rc(self.x + x * self.k, self.y + y * self.k, w * self.k, h * self.k) }
    fn p(&self, x: f32, y: f32) -> D2D_POINT_2F { pt(self.x + x * self.k, self.y + y * self.k) }
    unsafe fn ink(&self, c: u32, a: f32) -> &ID2D1SolidColorBrush { self.br.SetColor(&color(c, a * self.a)); self.br }
    unsafe fn round(&self, x: f32, y: f32, w: f32, h: f32, q: f32, c: u32, a: f32) { self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: self.r(x, y, w, h), radiusX: q * self.k, radiusY: q * self.k }, self.ink(c, a)); }
    unsafe fn dot(&self, x: f32, y: f32, q: f32, c: u32, a: f32) { self.rt.FillEllipse(&D2D1_ELLIPSE { point: self.p(x, y), radiusX: q * self.k, radiusY: q * self.k }, self.ink(c, a)); }
    unsafe fn text(&self, s: &str, f: &IDWriteTextFormat, x: f32, y: f32, w: f32, h: f32, c: u32, a: f32) { let u: Vec<u16> = s.encode_utf16().collect(); self.rt.DrawText(&u, f, &self.r(x, y, w, h), self.ink(c, a), D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL); }
    /// The night blue glass of the dock: soft shadow, fill, thin light edge.
    unsafe fn glass(&self, h: f32) {
        for q in 1..5 { let e = q as f32 * 5.0; self.round(-e, -e + 7.0, WIDTH + 2.0 * e, h + 2.0 * e, 24.0 + e, 0x000008, 0.075); }
        self.round(0.0, 0.0, WIDTH, h, 24.0, crate::look::card(), 0.60);
        self.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: self.r(0.5, 0.5, WIDTH - 1.0, h - 1.0), radiusX: 24.0 * self.k, radiusY: 24.0 * self.k }, self.ink(WHITE, 0.14), 1.0, None);
    }
}

/// A card kept as a picture and painted again only when what it shows changes: text and shadows cost far too much for every frame.
struct Layer { rt: ID2D1BitmapRenderTarget, bmp: ID2D1Bitmap, key: u64, at: Instant }
const EDGE: f32 = 30.0;
fn key(v: impl std::hash::Hash) -> u64 { use std::hash::Hasher; let mut h = std::collections::hash_map::DefaultHasher::new(); v.hash(&mut h); h.finish() | 1 }

/// Puts card number `i` on screen; `paint` runs only when `key` differs, at most every `gap` milliseconds.
unsafe fn layer(slot: &mut Option<Layer>, c: &Card, h: f32, key: u64, gap: u128, paint: impl FnOnce(&Card)) {
    let size = D2D_SIZE_F { width: ((WIDTH + 2.0 * EDGE) * c.k).ceil(), height: ((h + 2.0 * EDGE) * c.k).ceil() };
    if slot.as_ref().map(|l| l.bmp.GetSize().height != size.height).unwrap_or(true) {
        *slot = (|| -> Result<Layer> { let rt = c.rt.CreateCompatibleRenderTarget(Some(&size), None, Some(&D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }), D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE)?; rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE); let bmp = rt.GetBitmap()?; Ok(Layer { rt, bmp, key: 0, at: Instant::now() }) })().ok();
    }
    let Some(l) = slot else { return };
    if l.key == 0 || (l.key != key && l.at.elapsed().as_millis() >= gap) {
        l.rt.BeginDraw(); l.rt.Clear(Some(&color(0, 0.0)));
        paint(&Card { rt: &l.rt, br: c.br, x: EDGE * c.k, y: EDGE * c.k, k: c.k, a: 1.0 });
        if l.rt.EndDraw(None, None).is_ok() { l.key = key; l.at = Instant::now(); }
    }
    // whole pixels, so that the letters stay sharp
    let (x, y) = ((c.x - EDGE * c.k).round(), (c.y - EDGE * c.k).round());
    c.rt.DrawBitmap(&l.bmp, Some(&rc(x, y, size.width, size.height)), c.a, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
}

pub struct Widgets {
    link: Arc<Link>, threads: Vec<std::thread::Thread>, orders: mpsc::Sender<u8>,
    k: f32, f: Fonts, round: ID2D1StrokeStyle, year: Option<(ID2D1GradientStopCollection, ID2D1LinearGradientBrush)>,
    d: Sys, music: Music, version: u64,
    art: Option<(ID2D1BitmapBrush, f32)>, art_id: u64, tint: u32, tint_now: [f32; 3],
    age: f32, ring: [f32; 3], mouse: (f32, f32), bars: [f32; BANDS],
    show: f32, speed: f32, idle: f32, month: i32, tap: Option<i32>, theme: usize, hover: [f32; 3], press: Option<usize>, was: bool,
    fake: bool, had: bool, top: f32, layers: [Option<Layer>; 6],
    /// simple look: no threads, the numbers are read while drawing, every quarter of a minute
    still: bool, polled: Option<Instant>, times: (u64, u64), pub forced: Option<bool>, pub calendar_at: D2D_RECT_F,
}
impl Drop for Widgets { fn drop(&mut self) { self.link.stop.store(true, Relaxed); for t in &self.threads { t.unpark(); } } }

impl Widgets {
    pub unsafe fn new(rt: &ID2D1RenderTarget, dw: &IDWriteFactory, k: f32) -> Result<Self> {
        let mk = |family: PCWSTR, weight, size: f32, align| -> Result<IDWriteTextFormat> {
            let f = dw.CreateTextFormat(family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size * k, w!("en-us"))?; f.SetTextAlignment(align)?; f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?; f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let e = dw.CreateEllipsisTrimmingSign(&f)?; f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &e)?; Ok(f) };
        let (text, big, icons) = (w!("Segoe UI Variable Text"), w!("Segoe UI Variable Display"), w!("Segoe Fluent Icons"));
        let (l, r, c) = (DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_ALIGNMENT_CENTER);
        let (n, sb) = (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD);
        let f = Fonts { head: mk(text, sb, 15.5, l)?, small: mk(text, n, 13.0, l)?, small_right: mk(text, n, 13.0, r)?, small_mid: mk(text, n, 13.0, c)?, song: mk(big, sb, 18.0, l)?, number: mk(big, sb, 20.0, c)?, day: mk(text, n, 13.5, c)?, day_bold: mk(text, DWRITE_FONT_WEIGHT_BOLD, 13.5, c)?, hello: mk(big, sb, 22.0, l)?, icon: mk(icons, n, 15.0, c)?, icon_big: mk(icons, n, 34.0, c)?, arrow: mk(icons, n, 11.0, c)? };
        let factory: ID2D1Factory = rt.GetFactory()?;
        let round = factory.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, dashStyle: D2D1_DASH_STYLE_SOLID, dashOffset: 0.0 }, None)?;
        let year = (|| -> Result<_> { let s = |p, c| D2D1_GRADIENT_STOP { position: p, color: color(c, 1.0) }; let st = rt.CreateGradientStopCollection(&[s(0.0, TEAL), s(0.55, VIOLET), s(1.0, PINK)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?; let b = rt.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: pt(0.0, 0.0), endPoint: pt(1.0, 0.0) }, None, &st)?; Ok((st, b)) })().ok();
        let link = Arc::new(Link { data: Mutex::new(Data::default()), bands: Mutex::new([0.0; BANDS]), stop: AtomicBool::new(false), seen: AtomicU64::new(0), listen: AtomicBool::new(false), start: Instant::now() });
        let fake = std::env::var("DANI_FAKE_MUSIC").map(|v| v == "1").unwrap_or(false);
        let (orders, inbox) = mpsc::channel(); let mut threads = vec![];
        let mut go = |f: Box<dyn FnOnce() + Send>| { if let Ok(h) = std::thread::Builder::new().spawn(f) { threads.push(h.thread().clone()); } };
        let still = crate::look::quick();
        let l1 = link.clone(); if !still { go(Box::new(move || system_thread(l1))); }
        if !fake && !still { let l2 = link.clone(); go(Box::new(move || music_thread(l2, inbox))); let l3 = link.clone(); go(Box::new(move || sound_thread(l3))); }
        Ok(Widgets { link, threads, orders, k, f, round, year, d: Sys::default(), music: Music::default(), version: 0, art: None, art_id: 0, tint: VIOLET, tint_now: [0.65, 0.55, 0.98], age: 0.0, ring: [0.0; 3], mouse: (0.0, 0.0), bars: [0.0; BANDS], show: 0.0, speed: 0.0, idle: 99.0, month: 0, tap: None, theme: 0, hover: [0.0; 3], press: None, was: true, fake, had: false, top: 30.0, layers: Default::default(), still, polled: None, times: (0, 0), forced: None, calendar_at: D2D_RECT_F::default() })
    }

    /// What the system thread does, without the thread and without the graphics card.
    unsafe fn poll(&mut self) {
        if self.polled.map(|p| p.elapsed().as_secs() < 14).unwrap_or(false) { return; } self.polled = Some(Instant::now());
        let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64; let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() { let now = (t(idle), t(kernel) + t(user)); let all = now.1.saturating_sub(self.times.1).max(1) as f32; self.d.cpu = (100.0 * (1.0 - now.0.saturating_sub(self.times.0) as f32 / all)).clamp(0.0, 100.0); self.times = now; }
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() }; if GlobalMemoryStatusEx(&mut m).is_ok() { self.d.mem = (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys); }
        self.d.up = GetTickCount64() / 1000; self.d.drives = crate::hard::disks().into_iter().take(8).collect();
    }

    /// Takes over what the threads found, without ever waiting for them.
    unsafe fn gather(&mut self, rt: &ID2D1RenderTarget, now: f32) {
        if let Ok(d) = self.link.data.try_lock() { if d.version != self.version { self.version = d.version; self.d = d.sys.clone(); if !self.fake { if d.music.title.is_empty() { let p = self.position(); self.music.pos = p; self.music.playing = false; } else { self.music = d.music.clone(); } } } }
        if self.fake {
            if self.music.art.is_none() {
                const N: usize = 192; let mut v = vec![255u8; N * N * 4];
                for y in 0..N { for x in 0..N { let (u, w) = (x as f32 / N as f32, y as f32 / N as f32); let sun = ((0.23 - ((u - 0.62).powi(2) + (w - 0.40).powi(2)).sqrt()) * 90.0).clamp(0.0, 1.0); let hill = ((w - 0.70 - 0.09 * (u * 7.0).sin()) * 90.0).clamp(0.0, 1.0); let mix = |a: f32, b: f32, t: f32| a + (b - a) * t; let sky = [mix(40.0, 236.0, w), mix(30.0, 110.0, w), mix(96.0, 150.0, w)]; let p = &mut v[(y * N + x) * 4..][..3]; for c in 0..3 { p[2 - c] = mix(mix(sky[c], [255.0, 214.0, 170.0][c], sun), [34.0, 24.0, 66.0][c], hill) as u8; } } }
                self.music = Music { title: "Harbour lights".into(), artist: "Paper Lanterns".into(), playing: true, pos: 42.0, dur: 195.0, at: Some(Instant::now()), art: Some(Arc::new((N as u32, v))), art_id: 1 };
            }
            if let Ok(mut b) = self.link.bands.try_lock() { for (i, v) in b.iter_mut().enumerate() { let x = i as f32; *v = (0.62 - x * 0.012 + 0.30 * (now * 5.1 + x * 0.55).sin() * (now * 1.7 + x * 0.21).sin() + 0.12 * (now * 11.0 + x * 1.9).sin()).clamp(0.02, 1.0); } }
        }
        if self.music.art_id != self.art_id {
            self.art_id = self.music.art_id; self.art = None; self.tint = VIOLET;
            if let Some(a) = &self.music.art {
                let (n, v) = (a.0, &a.1);
                if let Ok(b) = rt.CreateBitmap(D2D_SIZE_U { width: n, height: n }, Some(v.as_ptr() as _), n * 4, &D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 }) {
                    self.art = rt.CreateBitmapBrush(&b, Some(&D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR }), None).ok().map(|x| (x, n as f32));
                }
                // average colour, colourful pixels count more; then lifted so that it shows on the dark glass
                let mut s = [0f32; 4]; for p in v.chunks_exact(4) { let hi = p[..3].iter().max().copied().unwrap_or(0) as f32; let lo = p[..3].iter().min().copied().unwrap_or(0) as f32; let w = (hi - lo) + 6.0; for c in 0..3 { s[c] += p[c] as f32 * w; } s[3] += w; }
                let m = [s[2] / s[3], s[1] / s[3], s[0] / s[3]]; let top = m.iter().copied().fold(1.0f32, f32::max); let c = m.map(|x| ((x / top) * 0.78 + 0.22).min(1.0) * 255.0);
                if top > 24.0 { self.tint = ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32; }
            }
        }
    }

    unsafe fn arc(&self, rt: &ID2D1RenderTarget, c: D2D_POINT_2F, r: f32, p: f32) -> Result<ID2D1PathGeometry> {
        let a = |q: f32| { let t = (135.0 + 270.0 * q).to_radians(); pt(c.x + r * t.cos(), c.y + r * t.sin()) };
        let factory: ID2D1Factory = rt.GetFactory()?; let g = factory.CreatePathGeometry()?; let s = g.Open()?; s.BeginFigure(a(0.0), D2D1_FIGURE_BEGIN_HOLLOW);
        s.AddArc(&D2D1_ARC_SEGMENT { point: a(p), size: D2D_SIZE_F { width: r, height: r }, rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: if p > 2.0 / 3.0 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL } }); s.EndFigure(D2D1_FIGURE_END_OPEN); s.Close()?; Ok(g)
    }

    /// A line through the last minute, filled underneath.
    unsafe fn graph(&self, c: &Card, v: &[f32], shift: f32, (x, y, w, h): (f32, f32, f32, f32), ink: u32) -> Result<()> {
        if v.len() < 2 { return Ok(()); }
        let step = w / 59.0; let n = v.len();
        let at = |i: usize| c.p(x + w - ((n - 1 - i) as f32 + shift - 1.0) * step, y + h - 2.0 - v[i].clamp(0.0, self.top) / self.top * (h - 4.0));
        let factory: ID2D1Factory = c.rt.GetFactory()?;
        let path = |closed: bool| -> Result<ID2D1PathGeometry> {
            let g = factory.CreatePathGeometry()?; let s = g.Open()?; let first = at(0);
            s.BeginFigure(if closed { pt(first.x, c.p(x, y + h).y) } else { first }, if closed { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
            if closed { s.AddLine(first); }
            for i in 1..n { s.AddLine(at(i)); }
            if closed { s.AddLine(pt(at(n - 1).x, c.p(x, y + h).y)); }
            s.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN }); s.Close()?; Ok(g) };
        c.rt.PushAxisAlignedClip(&c.r(x, y - 3.0, w, h + 3.0), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        if let (Ok(area), Ok(line)) = (path(true), path(false)) { c.rt.FillGeometry(&area, c.ink(ink, 0.13), None); c.rt.DrawGeometry(&line, c.ink(ink, 0.95), 1.8 * c.k, &self.round); }
        c.rt.PopAxisAlignedClip(); Ok(())
    }

    unsafe fn system(&self, c: &Card) {
        let f = &self.f; c.glass(if self.still { 200.0 } else { 292.0 });
        c.text(tr("This PC", "Acest PC"), &f.head, 22.0, 14.0, 140.0, 24.0, WHITE, 0.95);
        let up = self.d.up; if up > 0 { let (days, h, m) = (up / 86400, up / 3600 % 24, up / 60 % 60); let on = tr("On for", "Pornit de"); let s = if days > 0 { format!("{on} {days} {} {h} h", tr("d", "z")) } else if h > 0 { format!("{on} {h} h {m} min") } else { format!("{on} {m} min") }; c.text(&s, &f.small_right, 150.0, 14.0, 168.0, 24.0, MUTED, 1.0); }
        let gb = 1073741824.0;
        for (i, (name, ink)) in [(tr("Processor", "Procesor"), TEAL), (tr("Graphics", "Grafică"), VIOLET), (tr("Memory", "Memorie"), BLUE)].into_iter().enumerate() {
            if self.still && i == 1 { continue; } let x = if self.still { 116.0 + i as f32 * 54.0 } else { 62.0 + i as f32 * 108.0 }; let y = 90.0; let v = self.ring[i]; let known = i != 1 || self.d.gpu.is_some();
            if let Ok(track) = self.arc(c.rt, c.p(x, y), 40.0 * c.k, 1.0) { c.rt.DrawGeometry(&track, c.ink(WHITE, 0.085), 8.0 * c.k, &self.round); }
            if known { if let Ok(a) = self.arc(c.rt, c.p(x, y), 40.0 * c.k, (v / 100.0).clamp(0.006, 1.0)) { for (w, al) in [(19.0, 0.055), (15.0, 0.08), (11.5, 0.12)] { c.rt.DrawGeometry(&a, c.ink(ink, al), w * c.k, &self.round); } c.rt.DrawGeometry(&a, c.ink(ink, 1.0), 8.0 * c.k, &self.round); } }
            c.text(&if known { format!("{:.0}%", v) } else { "?".into() }, &f.number, x - 40.0, y - 15.0, 80.0, 30.0, WHITE, 0.96);
            c.text(name, &f.small_mid, x - 54.0, 130.0, 108.0, 20.0, MUTED, 1.0);
        }
        if self.still {
            c.round(22.0, 163.0, 296.0, 1.0, 0.0, WHITE, 0.09);
            if self.d.mem.1 > 0 { c.text(&if words::ro() { format!("{} din {:.0} GB memorie", format!("{:.1}", self.d.mem.0 as f64 / gb).replace('.', ","), self.d.mem.1 as f64 / gb) } else { format!("{:.1} of {:.0} GB memory", self.d.mem.0 as f64 / gb, self.d.mem.1 as f64 / gb) }, &f.small, 22.0, 172.0, 160.0, 20.0, MUTED, 1.0); }
            self.free_space(c, 172.0); return;
        }
        // the last minute
        for q in 0..3 { c.round(22.0, 164.0 + q as f32 * 29.0, 296.0, 1.0, 0.0, WHITE, 0.055); }
        let shift = self.d.at.map(|a| a.elapsed().as_secs_f32().min(1.0)).unwrap_or(0.0);
        let cpu: Vec<f32> = self.d.history.iter().map(|x| x.0).collect(); let gpu: Vec<f32> = self.d.history.iter().map(|x| x.1).collect();
        let area = (22.0, 164.0, 296.0, 58.0);
        if self.d.gpu.is_some() { let _ = self.graph(c, &gpu, shift, area, VIOLET); }
        let _ = self.graph(c, &cpu, shift, area, TEAL);
        let f = &self.f;
        c.text(tr("Last minute", "Ultimul minut"), &f.small, 22.0, 226.0, 140.0, 20.0, MUTED, 0.75);
        if self.d.mem.1 > 0 { c.text(&if words::ro() { format!("{} din {:.0} GB memorie", format!("{:.1}", self.d.mem.0 as f64 / gb).replace('.', ","), self.d.mem.1 as f64 / gb) } else { format!("{:.1} of {:.0} GB memory", self.d.mem.0 as f64 / gb, self.d.mem.1 as f64 / gb) }, &f.small_right, 130.0, 226.0, 188.0, 20.0, MUTED, 0.75); }
        c.round(22.0, 253.0, 296.0, 1.0, 0.0, WHITE, 0.09);
        if let Some((_, t)) = self.d.gpu { c.dot(27.0, 272.0, 3.5, if t >= 83 { 0xFF8A70 } else { VIOLET }, 1.0); c.text(&if t > 0 { format!("{} {t} \u{00B0}C", tr("Graphics card", "Placă video")) } else { tr("Graphics card", "Placă video").to_string() }, &f.small, 38.0, 262.0, 150.0, 20.0, WHITE, 0.88); }
        self.free_space(c, 262.0);
    }
    unsafe fn free_space(&self, c: &Card, y: f32) { let sys = crate::hard::system_drive(); if let Some((_, free, _)) = self.d.drives.iter().find(|d| d.0 == sys) { c.text(&format!("{:.0} {} {sys}", *free as f64 / 1073741824.0, tr("GB free on", "GB liberi pe")), &self.f.small_right, 170.0, y, 148.0, 20.0, WHITE, 0.88); } }

    fn glide(&mut self, dt: f32) {
        let want = [self.d.cpu, self.d.gpu.map(|g| g.0).unwrap_or(0.0), if self.d.mem.1 > 0 { self.d.mem.0 as f32 / self.d.mem.1 as f32 * 100.0 } else { 0.0 }];
        for i in 0..3 { self.ring[i] += (want[i] - self.ring[i]) * (1.0 - (-4.0 * dt).exp()); }
        // the graph's ceiling follows the busiest moment, so quiet minutes still have a shape
        let peak = self.d.history.iter().fold(0.0f32, |a, x| a.max(x.0).max(x.1)); self.top += ((peak * 1.15).clamp(30.0, 100.0) - self.top) * (1.0 - (-3.0 * dt).exp());
    }

    unsafe fn drives(&self, c: &Card) {
        let f = &self.f; let h = 50.0 + self.d.drives.len() as f32 * 44.0; c.glass(h);
        c.text(tr("Drives", "Discuri"), &f.head, 22.0, 14.0, 140.0, 24.0, WHITE, 0.95);
        for (i, (name, free, all)) in self.d.drives.iter().enumerate() {
            let y = 46.0 + i as f32 * 44.0; let used = 1.0 - *free as f32 / *all as f32; let ink = if used > 0.92 { 0xFF8A70 } else { [BLUE, PINK, VIOLET, TEAL][i % 4] };
            c.text(&format!("{} {name}", tr("Drive", "Disc")), &f.small, 22.0, y, 100.0, 18.0, WHITE, 0.9);
            let gb = |v: u64| v as f64 / 1073741824.0;
            c.text(&format!("{:.0} {} {:.0} {}", gb(all - free), tr("of", "din"), gb(*all), tr("GB used", "GB ocupați")), &f.small_right, 118.0, y, 200.0, 18.0, MUTED, 1.0);
            c.round(22.0, y + 24.0, 296.0, 7.0, 3.5, WHITE, 0.09);
            let w = (296.0 * used.clamp(0.0, 1.0) * pop((self.age - 0.4) / 0.9).min(1.02)).max(7.0);
            c.round(20.0, y + 22.0, w + 4.0, 11.0, 5.5, ink, 0.14); c.round(22.0, y + 24.0, w, 7.0, 3.5, ink, 0.95);
        }
    }


    /// The parts of the music card that change only now and then.
    unsafe fn player(&self, c: &Card, ink: u32, pos: f64, hot: Option<usize>) {
        c.glass(PLAYER);
        // cover
        let cover = c.r(20.0, 20.0, 96.0, 96.0); let round = D2D1_ROUNDED_RECT { rect: cover, radiusX: 16.0 * c.k, radiusY: 16.0 * c.k };
        for q in 1..4 { let e = q as f32 * 3.5; c.round(20.0 - e, 20.0 - e + 2.0, 96.0 + 2.0 * e, 96.0 + 2.0 * e, 16.0 + e, ink, 0.05); }
        if let Some((brush, n)) = &self.art { let s = (cover.right - cover.left) / n; brush.SetTransform(&Matrix3x2 { M11: s, M12: 0.0, M21: 0.0, M22: s, M31: cover.left, M32: cover.top }); c.rt.FillRoundedRectangle(&round, brush); }
        else { c.round(20.0, 20.0, 96.0, 96.0, 16.0, ink, 0.22); c.text("\u{E8D6}", &self.f.icon_big, 20.0, 20.0, 96.0, 96.0, WHITE, 0.85); }
        c.rt.DrawRoundedRectangle(&round, c.ink(WHITE, 0.14), 1.0, None);
        c.text(&self.music.title, &self.f.song, 132.0, 22.0, 190.0, 26.0, WHITE, 0.96);
        c.text(&self.music.artist, &self.f.small, 132.0, 48.0, 188.0, 20.0, MUTED, 1.0);
        for (i, (x, r)) in BUTTONS.into_iter().enumerate() {
            let y = 95.0; let h = self.hover[i]; let pressed = if hot == Some(i) && self.press == Some(i) { 0.90 } else { 1.0 }; let q = r * (1.0 + 0.10 * h) * pressed;
            let icon = match i { 0 => "\u{E892}", 2 => "\u{E893}", _ => if self.music.playing { "\u{E769}" } else { "\u{E768}" } };
            if i == 1 { c.dot(x, y, q + 4.0, WHITE, 0.07 + 0.08 * h); c.dot(x, y, q, WHITE, 0.94); c.text(icon, &self.f.icon, x - 20.0, y - 20.0, 40.0, 40.0, 0x1B2140, 1.0); }
            else { c.dot(x, y, q, WHITE, 0.05 + 0.12 * h); c.text(icon, &self.f.icon, x - 20.0, y - 20.0, 40.0, 40.0, WHITE, 0.85 + 0.15 * h); }
        }
        if self.music.dur > 1.0 {
            let time = |s: f64| { let s = s as u64; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } };
            c.text(&time(pos), &self.f.small, 22.0, 141.0, 80.0, 18.0, MUTED, 1.0); c.text(&time(self.music.dur), &self.f.small_right, 238.0, 141.0, 80.0, 18.0, MUTED, 1.0);
        }
    }

    /// Buttons, spectrum and progress line of the music card.
    unsafe fn playing(&mut self, c: &Card, mouse: (f32, f32), free: bool, dt: f32) {
        let ease = |a: f32, b: f32, q: f32| a + (b - a) * (1.0 - (-q * dt).exp());
        // the colour glides from one cover to the next
        let goal = [(self.tint >> 16) & 255, (self.tint >> 8) & 255, self.tint & 255].map(|v| v as f32 / 255.0); for i in 0..3 { self.tint_now[i] = ease(self.tint_now[i], goal[i], 4.0); }
        let ink = self.tint_now.iter().fold(0u32, |a, v| (a << 8) | (v * 255.0).round() as u32);
        let down = self.forced.unwrap_or_else(|| GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0); let mut hot = None;
        for (i, (x, r)) in BUTTONS.into_iter().enumerate() {
            let p = c.p(x, 95.0); if free && c.a > 0.8 && (mouse.0 - p.x).hypot(mouse.1 - p.y) < (r + 3.0) * c.k { hot = Some(i); }
            self.hover[i] = ease(self.hover[i], (hot == Some(i)) as u8 as f32, 16.0);
        }
        if down && !self.was { self.press = hot; }
        if !down && self.was { if let (Some(p), true) = (self.press.take(), free) { if hot == Some(p) { let _ = self.orders.send(p as u8); if p == 1 { let pos = self.position(); self.music.pos = pos; self.music.at = Some(Instant::now()); self.music.playing = !self.music.playing; } } } }
        let pos = self.position();
        let k = key((&self.music.title, &self.music.artist, self.art_id, self.music.playing, ink, pos as u64, self.music.dur as u64, self.hover.map(|h| (h * 24.0).round() as u8), (self.press, hot)));
        let mut slot = self.layers[5].take(); layer(&mut slot, c, PLAYER, k, 30, |c| self.player(c, ink, pos, hot)); self.layers[5] = slot;
        // spectrum: quick up, slow down
        let b = self.link.bands.try_lock().map(|b| *b).ok();
        for i in 0..BANDS { let t = b.map(|b| b[i]).unwrap_or(self.bars[i]); self.bars[i] = if t > self.bars[i] { ease(self.bars[i], t, 30.0) } else { ease(self.bars[i], t, 5.0) }; let h = 6.0 + self.bars[i] * 46.0; let x = 22.0 + i as f32 * 10.68; c.round(x, PLAYER - 14.0 - h, 7.0, h, 3.5, ink, 0.30 + 0.45 * self.bars[i]); }
        if self.music.dur > 1.0 {
            let q = (pos / self.music.dur) as f32;
            c.round(22.0, 132.0, 296.0, 4.0, 2.0, WHITE, 0.12); c.round(22.0, 132.0, (296.0 * q).max(4.0), 4.0, 2.0, ink, 1.0); c.dot(22.0 + 296.0 * q, 134.0, 8.0, ink, 0.22); c.dot(22.0 + 296.0 * q, 134.0, 4.5, WHITE, 1.0);
        }
    }
    fn position(&self) -> f64 { (self.music.pos + if self.music.playing { self.music.at.map(|a| a.elapsed().as_secs_f64()).unwrap_or(0.0) } else { 0.0 }).clamp(0.0, self.music.dur) }

    unsafe fn calendar(&self, c: &Card, t: &SYSTEMTIME, (y, m): (i32, u32), hot: Option<i32>, marks: &[u32]) {
        let f = &self.f; let here = (y * 12 + m as i32) - (t.wYear as i32 * 12 + t.wMonth as i32);
        let first = day_number(y, m, 1); let next = if m == 12 { day_number(y + 1, 1, 1) } else { day_number(y, m + 1, 1) };
        let lead = (first + 3).rem_euclid(7); let days = next - first; let rows = (lead + days + 6) / 7; // 1 January 1970 was a Thursday
        c.glass(84.0 + rows as f32 * 33.0);
        let day_id = |d: i32| y as u32 * 10000 + m * 100 + d as u32; let name = hot.filter(|d| *d > 0).and_then(|d| crate::look::holiday(day_id(d))).map(|h| h.0.to_string()); c.text(&name.unwrap_or_else(|| format!("{} {y}", words::cap(words::pick(words::MONTHS[(m as usize + 11) % 12])))), &f.head, 22.0, 14.0, 230.0, 24.0, WHITE, if hot == Some(-3) { 1.0 } else { 0.92 });
        for (i, x, s) in [(-1, WIDTH - 66.0, "\u{E76B}"), (-2, WIDTH - 34.0, "\u{E76C}")] { let on = hot == Some(i); c.dot(x, 26.0, 14.0, WHITE, if on { 0.20 } else { 0.07 }); c.text(s, &f.arrow, x - 15.0, 11.0, 30.0, 30.0, WHITE, if on { 1.0 } else { 0.75 }); }
        const COL: f32 = 42.0;
        for (i, d) in (if words::ro() { ["Lu", "Ma", "Mi", "Jo", "Vi", "Sâ", "Du"] } else { ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] }).into_iter().enumerate() { c.text(d, &f.small_mid, 23.0 + i as f32 * COL, 46.0, COL, 20.0, if i >= 5 { PINK } else { MUTED }, 0.8); }
        for d in 0..days {
            let cell = lead + d; let (col, row) = (cell % 7, cell / 7); let x = 23.0 + col as f32 * COL + COL / 2.0; let cy = 86.0 + row as f32 * 33.0; let now = here == 0 && d + 1 == t.wDay as i32; if hot == Some(d + 1) && !now { c.dot(x, cy, 15.5, WHITE, 0.13); }
            if now { c.dot(x, cy, 18.0, TEAL, 0.16); c.dot(x, cy, 14.5, TEAL, 1.0); }
            let feast = crate::look::holiday(day_id(d + 1)).is_some(); let past = here < 0 || (here == 0 && d + 1 < t.wDay as i32); if marks.contains(&(d as u32 + 1)) { c.dot(x, cy + if now { 19.5 } else { 13.0 }, 2.4, PINK, 1.0); }
            c.text(&format!("{}", d + 1), if now { &f.day_bold } else { &f.day }, x - 20.0, cy - 11.0, 40.0, 21.0, if now { 0x0E1630 } else if feast { 0xFF8A70 } else { WHITE }, if now { 1.0 } else if past { if feast { 0.65 } else { 0.42 } } else { 0.90 });
        }
    }

    unsafe fn season(&self, c: &Card, t: &SYSTEMTIME) {
        let f = &self.f; c.glass(108.0);
        let y = t.wYear as i32; let start = day_number(y, 1, 1); let all = day_number(y + 1, 1, 1) - start; let day = day_number(y, t.wMonth as u32, t.wDay as u32) - start + 1;
        let hello = match (t.wMonth, t.wDay) { (12, 24..=26) => tr("Merry Christmas", "Crăciun fericit"), (12, 31) | (1, 1..=2) => tr("Happy New Year", "La mulți ani"), _ => match t.wHour { 5..=11 => tr("Good morning", "Bună dimineața"), 12..=17 => tr("Good afternoon", "Bună ziua"), 18..=22 => tr("Good evening", "Bună seara"), _ => tr("Good night", "Noapte bună") } };
        c.text(hello, &f.hello, 22.0, 14.0, 296.0, 30.0, WHITE, 0.96);
        let left = all - day;
        let line = if words::ro() { match left { 0 => format!("Ultima zi din {y}"), 1 => format!("Mai e o zi din {y}"), 2..=19 => format!("Mai sunt {left} zile din {y}"), 20..=31 => format!("Mai sunt {left} de zile din {y}"), _ => format!("Ziua {day} din {all}") } } else if left == 0 { format!("The last day of {y}") } else if left < 32 { format!("{left} {} left in {y}", if left == 1 { "day" } else { "days" }) } else { format!("Day {day} of {all}") };
        c.text(&line, &f.small, 22.0, 46.0, 200.0, 20.0, MUTED, 1.0);
        let q = day as f32 / all as f32;
        c.text(&format!("{:.0}%", (q * 100.0).floor()), &f.small_right, 218.0, 46.0, 100.0, 20.0, MUTED, 1.0);
        c.round(22.0, 78.0, 296.0, 8.0, 4.0, WHITE, 0.09);
        let w = (296.0 * q * pop((self.age - 0.7) / 1.1).min(1.0)).max(8.0);
        if let Some((_, b)) = &self.year { let r = c.r(22.0, 78.0, w, 8.0); b.SetStartPoint(pt(r.left, r.top)); b.SetEndPoint(pt(c.p(318.0, 0.0).x, r.top)); c.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: 4.0 * c.k, radiusY: 4.0 * c.k }, b); }
    }

    /// One picture. `mouse` = cursor in screen pixels, `free` = it is over the empty desktop.
    pub unsafe fn draw(&mut self, rt: &ID2D1RenderTarget, br: &ID2D1SolidColorBrush, (w, h): (f32, f32), mouse: (f32, f32), free: bool, dt: f32, now: f32, _beat: f32) {
        self.link.seen.store(self.link.start.elapsed().as_millis() as u64, Relaxed);
        self.gather(rt, now);
        self.age += dt; if self.still { self.poll(); self.age = 100.0; }
        let k = self.k; let t = today();
        let want = if mouse.0 < 0.0 || self.still { (0.0, 0.0) } else { ((mouse.0 / w - 0.5) * 2.0, (mouse.1 / h - 0.5) * 2.0) };
        let q = 1.0 - (-3.0 * dt).exp(); self.mouse.0 += (want.0.clamp(-1.0, 1.0) - self.mouse.0) * q; self.mouse.1 += (want.1.clamp(-1.0, 1.0) - self.mouse.1) * q;
        let (px, py) = (-self.mouse.0 * 5.0 * k, -self.mouse.1 * 5.0 * k);
        // the music card stays while something plays, and ten seconds longer
        let there = !self.music.title.is_empty();
        if there && self.music.playing { self.idle = 0.0; } else { self.idle += dt; }
        let pointed = free && self.show > 0.9 && mouse.0 > w - (56.0 + WIDTH) * k && mouse.0 < w - 56.0 * k && mouse.1 > 92.0 * k && mouse.1 < 316.0 * k;
        if pointed { self.idle = self.idle.min(5.0); }
        // a title that turns up paused still shows for those ten seconds
        if there && !self.had { self.idle = 0.0; }
        self.had = there;
        let look = crate::look::get(); if look.theme + 16 * look.lang != self.theme { self.theme = look.theme + 16 * look.lang; self.layers = Default::default(); } let shown = there && self.idle < 10.0 && look.music;
        for _ in 0..4 { let s = dt / 4.0; self.speed += ((shown as u8 as f32 - self.show) * 120.0 - self.speed * 19.0) * s; self.show += self.speed * s; }
        let visible = shown && self.show > 0.05;
        self.link.listen.store(visible && self.music.playing && !crate::hard::saver(), Relaxed);
        // cards arrive one after another
        let card = |order: f32, x: f32, y: f32| { let e = (self.age - 0.15 - order * 0.11) / 0.6; Card { rt, br, x: x + px, y: y + py + (1.0 - pop(e)) * 34.0 * k, k, a: (e * 1.6).clamp(0.0, 1.0) } };
        let (left, right) = (56.0 * k, w - (56.0 + WIDTH) * k);
        let top = 92.0 * k;
        let system = card(0.0, left, top); let drives = card(2.0, left, top + if self.still { 216.0 } else { 308.0 } * k);
       
        let mut music = card(1.0, right, top); music.x += (1.0 - self.show) * 70.0 * k; music.a *= self.show.clamp(0.0, 1.0);
        let lift = self.show.clamp(-0.1, 1.1) * 240.0;
        let calendar = card(3.0, right, top + lift * k);
        let at = t.wYear as i32 * 12 + t.wMonth as i32 - 1 + self.month; let (vy, vm) = (at.div_euclid(12), at.rem_euclid(12) as u32 + 1); let first = day_number(vy, vm, 1); let next = if vm == 12 { day_number(vy + 1, 1, 1) } else { day_number(vy, vm + 1, 1) };
        let rows = ((first + 3).rem_euclid(7) + next - first + 6) / 7;
        let season = card(5.0, right, top + (lift + 100.0 + rows as f32 * 33.0) * k);
        let grow = (self.age.min(2.6) * 40.0) as u32; let date = (t.wYear, t.wMonth, t.wDay);
        let mut l = std::mem::take(&mut self.layers);
        if self.d.mem.1 > 0 && look.pc {
            self.glide(if self.still { 100.0 } else { dt });
            let shift = self.d.at.map(|a| (a.elapsed().as_secs_f32().min(1.0) * 8.0) as u8).unwrap_or(0);
            let gb = |v: u64| v * 10 / (1 << 30);
            let k = key((self.ring.map(|r| (r * 2.0).round() as u32), shift, self.d.history.len(), self.d.up / 60, self.d.gpu.map(|g| g.1), gb(self.d.mem.0), self.d.drives.iter().find(|d| d.0 == crate::hard::system_drive()).map(|d| gb(d.1))));
            layer(&mut l[0], &system, if self.still { 200.0 } else { 292.0 }, k, 90, |c| self.system(c));
        }
        if !self.d.drives.is_empty() && look.pc { let h = 50.0 + self.d.drives.len() as f32 * 44.0; layer(&mut l[1], &drives, h, key((self.d.drives.iter().map(|d| (d.0, d.1 >> 27, d.2)).collect::<Vec<_>>(), grow)), 0, |c| self.drives(c)); }
        if look.cal {
            // arrows turn the month, the name goes back to today, a day opens its notes
            let down = self.forced.unwrap_or_else(|| GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0); self.calendar_at = calendar.r(0.0, 0.0, WIDTH, 84.0 + rows as f32 * 33.0); let near = |x: f32, y: f32, r: f32| { let p = calendar.p(x, y); (mouse.0 - p.x).abs() < r * k && (mouse.1 - p.y).abs() < r * k }; let lead = (first + 3).rem_euclid(7); let mut hot = None;
            if free && calendar.a > 0.8 { if near(WIDTH - 66.0, 26.0, 15.0) { hot = Some(-1); } else if near(WIDTH - 34.0, 26.0, 15.0) { hot = Some(-2); } else if near(90.0, 26.0, 13.0) || near(40.0, 26.0, 13.0) || near(65.0, 26.0, 13.0) || near(130.0, 26.0, 13.0) { hot = Some(-3); } else { for d in 0..next - first { let q = lead + d; if near(44.0 + (q % 7) as f32 * 42.0, 86.0 + (q / 7) as f32 * 33.0, 16.0) { hot = Some(d + 1); } } } }
            if down && !self.was { self.tap = hot; }
            if !down && self.was { if let Some(p) = self.tap.take() { if hot == Some(p) { match p { -1 => self.month -= 1, -2 => self.month += 1, -3 => self.month = 0, d => crate::settings::open_day(vy as u32 * 10000 + vm * 100 + d as u32) } } } }
            let marks: Vec<u32> = crate::look::notes().iter().filter(|n| n.0 / 100 == vy as u32 * 100 + vm).map(|n| n.0 % 100).collect();
            layer(&mut l[3], &calendar, 84.0 + rows as f32 * 33.0, key((date, vy, vm, hot, &marks)), 0, |c| self.calendar(c, &t, (vy, vm), hot, &marks));
        }
        layer(&mut l[4], &season, 108.0, key((date, t.wHour, grow)), 0, |c| self.season(c, &t));
        self.layers = l;
        if music.a > 0.01 && !self.music.title.is_empty() { self.playing(&music, mouse, free, dt); } else { self.press = None; }
        self.was = self.forced.unwrap_or_else(|| GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0);
    }
}

// ---------------------------------------------------------------- test pictures without any window

/// `--widgets-shot FILE.bmp [seconds] [mouse x] [mouse y]`: the whole wallpaper into a texture in memory, saved as a picture,
/// plus FILE.txt with the costs. No window, no mutex, icons and taskbar stay untouched. `DANI_SKY` adds seconds to the sky's clock.
pub unsafe fn shot(args: &[String]) -> Result<()> {
    use windows::Win32::Graphics::{Direct3D::{Fxc::*, *}, Direct3D11::*, Dxgi::IDXGISurface};
    use windows::Win32::System::ProcessStatus::*;
    let out = args.first().cloned().unwrap_or_else(|| "shot.bmp".into()); let num = |i: usize, d: f32| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(d);
    let (seconds, mouse) = (num(1, 5.0), (num(2, -1.0), num(3, -1.0))); let size = std::env::var("DANI_SIZE").ok().and_then(|s| { let (a, b) = s.split_once('x')?; Some((a.parse().ok()?, b.parse().ok()?)) }).unwrap_or((1920.0f32, 1080.0f32)); let k = size.1 / 1080.0;
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED); let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    let (mut dev, mut ctx) = (None, None); D3D11CreateDevice(None, crate::hard::driver(), None, D3D11_CREATE_DEVICE_SINGLETHREADED | D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?; let (dev, ctx): (ID3D11Device, ID3D11DeviceContext) = (dev.unwrap(), ctx.unwrap());
    let mut desc = D3D11_TEXTURE2D_DESC { Width: size.0 as u32, Height: size.1 as u32, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32, ..Default::default() };
    let mut tex = None; dev.CreateTexture2D(&desc, None, Some(&mut tex))?; let tex = tex.unwrap(); let mut rtv = None; dev.CreateRenderTargetView(&tex, None, Some(&mut rtv))?;
    let code = |entry, target| -> Result<Vec<u8>> { let src = include_str!("wall.hlsl"); let mut b = None; D3DCompile(src.as_ptr() as _, src.len(), None, None, None, entry, target, D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut b, None)?; let b = b.unwrap(); Ok(std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec()) };
    let (mut cb, mut vs, mut ps) = (None, None, None);
    dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: 144, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cb))?;
    dev.CreateVertexShader(&code(s!("vs"), s!("vs_4_0"))?, None, Some(&mut vs))?; dev.CreatePixelShader(&code(s!("ps"), s!("ps_4_0"))?, None, Some(&mut ps))?; let (cb, vs, ps) = (cb.unwrap(), vs.unwrap(), ps.unwrap());
    let fac: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?; let sf: IDXGISurface = tex.cast()?;
    let d2 = fac.CreateDxgiSurfaceRenderTarget(&sf, &D2D1_RENDER_TARGET_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_UNKNOWN, alphaMode: D2D1_ALPHA_MODE_IGNORE }, dpiX: 96.0, dpiY: 96.0, ..Default::default() })?;
    d2.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE); let br = d2.CreateSolidColorBrush(&color(WHITE, 1.0), None)?;
    let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
    let mk = |wt, s: f32| -> Result<IDWriteTextFormat> { let f = dw.CreateTextFormat(w!("Segoe UI Variable Display"), None, wt, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, s * k, w!("en-us"))?; f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?; Ok(f) };
    let (big, small) = (mk(DWRITE_FONT_WEIGHT_SEMI_BOLD, 148.0)?, mk(DWRITE_FONT_WEIGHT_NORMAL, 27.0)?);
    let begin = Instant::now(); let mut dock = crate::dock::Dock::new(&d2, &dw, k, 0.0)?; let mut widgets = Widgets::new(&d2, &dw, k)?;
    let sky: f32 = std::env::var("DANI_SKY").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let query = { let mut q = None; dev.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut q))?; q.unwrap() };
    let wait = || { ctx.End(&query); ctx.Flush(); let mut done = 0i32; for _ in 0..100_000 { let _ = ctx.GetData(&query, Some(&mut done as *mut _ as _), 4, 0); if done != 0 { break; } std::thread::yield_now(); } };
    let beat = if widgets.fake { 0.12 } else { 0.0 };
    // part: which of the three layers to draw (for measuring)
    let mut frame = |now: f32, dt: f32, part: u8| -> Result<()> {
        let m = if mouse.0 < 0.0 { (0.0, 0.0) } else { ((mouse.0 / size.0 - 0.5) * 2.0, (mouse.1 / size.1 - 0.5) * 2.0) };
        let mut c = [0f32; 36]; c[..8].copy_from_slice(&[size.0, size.1, now + sky, beat, m.0, m.1, now + sky, snow()]); c[8..].copy_from_slice(&crate::look::colours(&crate::look::get())); ctx.UpdateSubresource(&cb, 0, None, c.as_ptr() as _, 0, 0);
        ctx.OMSetRenderTargets(Some(&[rtv.clone()]), None); ctx.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: size.0, Height: size.1, MaxDepth: 1.0, ..Default::default() }])); ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        ctx.VSSetShader(&vs, None); ctx.PSSetShader(&ps, None); ctx.PSSetConstantBuffers(0, Some(&[Some(cb.clone())])); ctx.Draw(3, 0);
        d2.BeginDraw();
        let t = today(); let clock = format!("{:02}:{:02}", t.wHour, t.wMinute);
        let date = words::long_date(t.wDayOfWeek as usize, t.wDay as u32, t.wMonth as u32);
        let area = |y: f32, h: f32| D2D_RECT_F { left: m.0 * -5.0, right: size.0 + m.0 * -5.0, top: y * k + m.1 * -4.0, bottom: (y + h) * k };
        for (s, f, a, r) in [(&clock, &big, 0.93, area(92.0, 200.0)), (&date, &small, if crate::look::get().cal { 0.0 } else { 0.72 }, area(282.0, 50.0))] { br.SetColor(&color(WHITE, a)); let u: Vec<u16> = s.encode_utf16().collect(); d2.DrawText(&u, f, &r, &br, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL); }
        if part > 0 && std::env::var("DANI_NO_CARDS").is_err() { widgets.draw(&d2, &br, size, mouse, mouse.0 >= 0.0, dt, now, beat); }
        dock.draw(&d2, &br, size, mouse, mouse.0 >= 0.0, dt, now, beat)?;
        d2.EndDraw(None, None)
    };
    let cpu = || { let (mut a, mut b, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default()); let _ = GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut kernel, &mut user); let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e7; t(kernel) + t(user) };
    // paced like the real wallpaper: one picture, then 20 ms of sleep
    let (mut last, mut n, mut from) = (Instant::now(), 0u32, None::<(Instant, f64, u32)>); let (mut record, mut records) = (0.0f64, 0u32);
    while begin.elapsed().as_secs_f32() < seconds {
        let dt = last.elapsed().as_secs_f32().min(0.1); last = Instant::now(); let a = Instant::now(); frame(begin.elapsed().as_secs_f32(), dt, 1)?; ctx.Flush(); n += 1;
        if from.is_some() { record += a.elapsed().as_secs_f64(); records += 1; } else if begin.elapsed().as_secs_f32() > (seconds * 0.25).min(3.0) { from = Some((Instant::now(), cpu(), n)); }
        std::thread::sleep(Duration::from_millis(20));
    }
    let paced = from.map(|(at, c, m)| (100.0 * (cpu() - c) / at.elapsed().as_secs_f64(), (n - m) as f64 / at.elapsed().as_secs_f64())).unwrap_or((0.0, 0.0));
    let mut mem = PROCESS_MEMORY_COUNTERS_EX::default(); let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut mem as *mut _ as *mut PROCESS_MEMORY_COUNTERS, std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32);
    // picture
    desc.Usage = D3D11_USAGE_STAGING; desc.BindFlags = 0; desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32; let mut st = None; dev.CreateTexture2D(&desc, None, Some(&mut st))?; let st = st.unwrap(); ctx.CopyResource(&st, &tex);
    let mut map = D3D11_MAPPED_SUBRESOURCE::default(); ctx.Map(&st, 0, D3D11_MAP_READ, 0, Some(&mut map))?; let (bw, bh) = (size.0 as usize, size.1 as usize);
    let mut o = b"BM".to_vec(); o.extend(((54 + bw * bh * 4) as u32).to_le_bytes()); o.extend([0u8; 4]); o.extend(54u32.to_le_bytes()); o.extend(40u32.to_le_bytes()); o.extend((bw as i32).to_le_bytes()); o.extend((-(bh as i32)).to_le_bytes()); o.extend(1u16.to_le_bytes()); o.extend(32u16.to_le_bytes()); o.extend([0u8; 24]);
    for y in 0..bh { o.extend(std::slice::from_raw_parts((map.pData as *const u8).add(y * map.RowPitch as usize), bw * 4)); } ctx.Unmap(&st, 0); let _ = std::fs::write(&out, o);
    // full cost of a picture (processor and graphics card), with and without the cards
    let mut full = [0.0f64; 2];
    for round in 0..6 { let part = (round % 2) as u8; wait(); let a = Instant::now(); for i in 0..100 { frame(seconds + i as f32 * 0.02, 0.02, part)?; wait(); } full[part as usize] += a.elapsed().as_secs_f64() / 300.0; }
    let log = format!("{n} pictures; paced part: {:.1} % of one core at {:.0} pictures a second, {:.2} ms processor time to record one picture\nprivate memory {:.1} MB, working set {:.1} MB\nfinished picture incl. graphics card: {:.2} ms without cards, {:.2} ms with cards\n", paced.0, paced.1, record / records.max(1) as f64 * 1000.0, mem.PrivateUsage as f64 / 1048576.0, mem.WorkingSetSize as f64 / 1048576.0, full[0] * 1000.0, full[1] * 1000.0);
    let _ = std::fs::write(format!("{}.txt", out.trim_end_matches(".bmp")), log);
    Ok(())
}
