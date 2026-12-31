//! Everything that talks to the Windows sound system (the same functions the Windows volume mixer uses).
use std::collections::HashMap;
use windows::core::{Interface, Result, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

pub const KINDS: [&str; 4] = ["Game", "Music", "Chat", "Other"];
const MUSIC: &[&str] = &["spotify", "brave", "chrome", "msedge", "firefox", "opera", "vlc", "applemusic", "itunes", "tidal", "deezer", "foobar2000", "aimp", "wmplayer", "microsoft.media.player", "winamp"];
const CHAT: &[&str] = &["discord", "ts3client_win64", "teamspeak", "skype", "teams", "ms-teams", "whatsapp", "whatsapp.root", "telegram", "zoom"];
const OTHER: &[&str] = &["windows sounds", "steam", "steamwebhelper", "epicgameslauncher", "explorer", "obs64", "nvidia overlay", "nvcontainer", "shellexperiencehost", "searchhost", "msedgewebview2", "powershell", "python", "code"];

pub struct Pixels { pub size: u32, pub bgra: Vec<u8> }
pub struct AppSound { pub key: String, pub name: String, pub kind: usize, pub vol: f32, pub mute: bool, pub peak: f32, s: Vec<(ISimpleAudioVolume, Option<IAudioMeterInformation>)> }
impl AppSound {
    pub fn set(&mut self, v: f32) { self.vol = v.clamp(0.0, 1.0); for (s, _) in &self.s { unsafe { let _ = s.SetMasterVolume(self.vol, std::ptr::null()); } } }
    pub fn set_mute(&mut self, m: bool) { self.mute = m; for (s, _) in &self.s { unsafe { let _ = s.SetMute(m, std::ptr::null()); } } }
    pub fn meter(&mut self) -> bool {
        let p = self.s.iter().filter_map(|(_, m)| m.as_ref().and_then(|m| unsafe { m.GetPeakValue().ok() })).fold(0f32, f32::max).sqrt();
        let old = self.peak; self.peak = p.max(self.peak * 0.8); if self.peak < 0.005 { self.peak = 0.0; } (old - self.peak).abs() > 0.004
    }
    pub fn sessions(&self) -> usize { self.s.len() }
}

pub struct Audio { en: IMMDeviceEnumerator, pub info: HashMap<String, (String, Option<Pixels>)>, own: HashMap<String, usize>, file: std::path::PathBuf, mgr: Vec<IAudioSessionManager2>, out: Option<IAudioEndpointVolume>, mic: Option<IAudioEndpointVolume>, paths: HashMap<u32, Option<String>>, age: u32 }
impl Audio {
    pub fn new() -> Result<Self> {
        let file = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("apps.txt"))).unwrap_or_default();
        let own = std::fs::read_to_string(&file).unwrap_or_default().lines().filter_map(|l| { let (a, b) = l.split_once('=')?; Some((a.to_string(), KINDS.iter().position(|k| *k == b)?)) }).collect();
        Ok(Self { en: unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? }, info: HashMap::new(), own, file, mgr: vec![], out: None, mic: None, paths: HashMap::new(), age: 0 })
    }
    pub fn kind(&self, key: &str) -> usize { if let Some(k) = self.own.get(key) { *k } else if MUSIC.contains(&key) { 1 } else if CHAT.contains(&key) { 2 } else if OTHER.contains(&key) { 3 } else { 0 } }
    pub fn set_kind(&mut self, key: &str, k: usize) { self.own.insert(key.into(), k); let _ = std::fs::write(&self.file, self.own.iter().map(|(a, b)| format!("{a}={}\n", KINDS[*b])).collect::<String>()); }
    /// Devices are looked up again only every 5th time (headphones plugged in, other default device); the objects in between are reused.
    pub fn devices(&mut self) {
        if self.age % 5 == 0 || self.mgr.is_empty() { self.out = self.find(false); self.mic = self.find(true); self.paths.clear();
            self.mgr = unsafe { self.en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).map(|c| (0..c.GetCount().unwrap_or(0)).filter_map(|i| c.Item(i).ok()?.Activate(CLSCTX_ALL, None).ok()).collect()).unwrap_or_default() }; }
        self.age = self.age.wrapping_add(1);
    }
    pub fn age(&mut self) { self.age = 0; }
    pub fn endpoint(&self, mic: bool) -> Option<IAudioEndpointVolume> { if mic { self.mic.clone() } else { self.out.clone() } }
    fn find(&self, mic: bool) -> Option<IAudioEndpointVolume> { unsafe { self.en.GetDefaultAudioEndpoint(if mic { eCapture } else { eRender }, eMultimedia).ok()?.Activate(CLSCTX_ALL, None).ok() } }
    pub fn apps(&mut self) -> Result<Vec<AppSound>> {
        let mut out: Vec<AppSound> = vec![];
        unsafe {
            for m in self.mgr.clone() {
                let Ok(e) = m.GetSessionEnumerator() else { continue };
                for j in 0..e.GetCount().unwrap_or(0) {
                    let Ok(s) = e.GetSession(j).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                    if s.GetState().map(|x| x == AudioSessionStateExpired).unwrap_or(true) { continue; }
                    let pid = s.GetProcessId().unwrap_or(0);
                    let (key, path) = if s.IsSystemSoundsSession().0 == 0 || pid == 0 { ("windows sounds".to_string(), None) } else { match self.paths.entry(pid).or_insert_with(|| path_of(pid)).clone() { Some(p) => (p.rsplit('\\').next().unwrap_or("").to_lowercase().trim_end_matches(".exe").to_string(), Some(p)), None => (format!("app {pid}"), None) } };
                    let Ok(v) = s.cast::<ISimpleAudioVolume>() else { continue };
                    let (vol, mute, meter) = (v.GetMasterVolume().unwrap_or(1.0), v.GetMute().map(|b| b.as_bool()).unwrap_or(false), s.cast::<IAudioMeterInformation>().ok());
                    if let Some(a) = out.iter_mut().find(|a| a.key == key) { a.vol = a.vol.max(vol); a.mute &= mute; a.s.push((v, meter)); continue; }
                    let name = self.info.entry(key.clone()).or_insert_with(|| describe(&key, path.as_deref())).0.clone();
                    out.push(AppSound { kind: self.kind(&key), key, name, vol, mute, peak: 0.0, s: vec![(v, meter)] });
                }
            }
        }
        out.sort_by(|a, b| (a.kind, a.name.to_lowercase()).cmp(&(b.kind, b.name.to_lowercase())));
        Ok(out)
    }
}

fn path_of(pid: u32) -> Option<String> { unsafe { let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?; let mut b = [0u16; 1024]; let mut n = 1024u32; let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n); let _ = CloseHandle(h); r.ok()?; Some(String::from_utf16_lossy(&b[..n as usize])) } }
fn describe(key: &str, path: Option<&str>) -> (String, Option<Pixels>) {
    let mut c = key.chars(); let nice = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
    let name = if key.starts_with("fortniteclient") { "Fortnite".into() } else { path.and_then(description).unwrap_or(nice) };
    (name, path.and_then(icon))
}
fn description(path: &str) -> Option<String> {
    unsafe {
        let p = HSTRING::from(path); let n = GetFileVersionInfoSizeW(&p, None); if n == 0 { return None; }
        let mut b = vec![0u8; n as usize]; GetFileVersionInfoW(&p, 0, n, b.as_mut_ptr() as _).ok()?;
        let (mut q, mut l) = (std::ptr::null_mut(), 0u32);
        if !VerQueryValueW(b.as_ptr() as _, &HSTRING::from("\\VarFileInfo\\Translation"), &mut q, &mut l).as_bool() || l < 4 { return None; }
        let t = std::slice::from_raw_parts(q as *const u16, 2);
        let k = HSTRING::from(format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", t[0], t[1]));
        if !VerQueryValueW(b.as_ptr() as _, &k, &mut q, &mut l).as_bool() || l < 2 { return None; }
        let s = PCWSTR(q as _).to_string().ok()?.trim().to_string(); if s.is_empty() || s.chars().count() > 40 { None } else { Some(s) }
    }
}
fn icon(path: &str) -> Option<Pixels> {
    unsafe {
        let mut fi = SHFILEINFOW::default(); if SHGetFileInfoW(&HSTRING::from(path), Default::default(), Some(&mut fi), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON) == 0 { return None; }
        let mut ii = ICONINFO::default(); let ok = GetIconInfo(fi.hIcon, &mut ii).is_ok(); let _ = DestroyIcon(fi.hIcon); if !ok { return None; }
        let mut bm = BITMAP::default(); GetObjectW(ii.hbmColor, std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as _));
        let n = bm.bmWidth.clamp(0, 256); let mut v = vec![0u8; (n * n * 4) as usize];
        let mut bi = BITMAPINFO::default(); bi.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: n, biHeight: -n, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let dc = GetDC(HWND::default()); let r = GetDIBits(dc, ii.hbmColor, 0, n as u32, Some(v.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS); ReleaseDC(HWND::default(), dc);
        let _ = DeleteObject(ii.hbmColor); let _ = DeleteObject(ii.hbmMask); if r == 0 || n == 0 { return None; }
        if v.chunks(4).all(|p| p[3] == 0) { v.chunks_mut(4).for_each(|p| p[3] = 255); }
        for p in v.chunks_mut(4) { let a = p[3] as u32; for c in &mut p[..3] { *c = (*c as u32 * a / 255) as u8; } }
        Some(Pixels { size: n as u32, bgra: v })
    }
}
