//! The three looks: Fancy (0), Simple (1) and Basic (2). Basic is normal Windows with only our picture as its wallpaper and the clear taskbar;
//! nothing of ours runs for it except, while the taskbar is clear, one tiny keeper that puts it back after Explorer restarts.
use std::{path::PathBuf, sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed}};
use windows::core::{w, Result, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::{Com::*, LibraryLoader::GetModuleHandleW, Registry::*, Threading::CreateMutexW};
use windows::Win32::UI::{Shell::{Common::ITEMIDLIST, *}, WindowsAndMessaging::*};
use crate::{look::number, words::tr};

pub const NAMES: [&str; 3] = ["fancy", "simple", "basic"];
pub fn current() -> usize { if number("basic") == Some(1) { 2 } else if number("simple") == Some(1) { 1 } else { 0 } }
/// Basic with any of our own parts switched on needs the whole program.
pub fn full() -> bool { current() != 2 || ["wall=1", "start=1", "volume=1", "toasts=1", "mixer=1"].iter().any(|k| std::fs::read_to_string(crate::conf()).unwrap_or_default().lines().any(|l| l == *k)) }

/// What a program was started for; a change of it takes a new start.
pub fn plan() -> (usize, bool, bool) { (current(), full(), keys()) }
/// The volume panel's keys: in Basic only when asked for.
pub fn keys() -> bool { current() != 2 || number("mixer") == Some(1) }
/// The switches that Basic turns off (and the clear taskbar, which it turns on); what they were comes back afterwards.
const SWITCHES: [(&str, bool); 6] = [("wall", false), ("start", true), ("volume", true), ("toasts", false), ("bar", false), ("mixer", false)];
/// Live desktop, Start menu, volume pill.
const PARTS: [&str; 3] = ["wall", "start", "volume"];
/// Has a look been picked? Until then the welcome page marks none. A live desktop that is on counts.
pub fn chosen() -> Option<usize> { (number("chosen") == Some(1) || current() == 2 || number("wall") == Some(1)).then(current) }
/// The new text of look.txt for a change of look.
fn changed(text: &str, new: usize) -> String {
    let value = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=').map(str::to_string));
    let old = if value("basic").as_deref() == Some("1") { 2 } else if value("simple").as_deref() == Some("1") { 1 } else { 0 };
    let mut set: Vec<(&str, Option<String>)> = vec![("basic", Some(((new == 2) as u8).to_string())), ("simple", Some(((new == 1) as u8).to_string()))];
    if new == 2 && old != 2 {
        set.push(("kept", Some(SWITCHES.iter().map(|(k, d)| if value(k).map(|v| v == "1").unwrap_or(*d) { '1' } else { '0' }).collect())));
        for (k, _) in SWITCHES { set.push((k, Some(((k == "bar") as u8).to_string()))); }
    } else if new != 2 && old == 2 {
        if let Some(kept) = value("kept") { for ((k, _), c) in SWITCHES.iter().zip(kept.chars()) { set.push((k, Some(if c == '1' { "1".into() } else { "0".into() }))); } }
        set.push(("kept", None));
    }
    // choosing our desktop switches on what makes it seen; each can be switched off again afterwards
    if new != 2 { set.retain(|(k, _)| !PARTS.contains(k)); set.extend(PARTS.map(|k| (k, Some("1".to_string())))); }
    set.push(("chosen", Some("1".into())));
    let mut out: String = text.lines().filter(|l| !l.trim().is_empty() && !set.iter().any(|(k, _)| l.strip_prefix(k).is_some_and(|r| r.starts_with('=')))).map(|l| format!("{l}\n")).collect();
    for (k, v) in set { if let Some(v) = v { out.push_str(&format!("{k}={v}\n")); } }
    out
}
/// Changes the look: the switches, Windows' wallpaper and the clear taskbar. A running program is told afterwards (`tell`).
pub fn apply(new: usize) {
    let old = current(); let text = std::fs::read_to_string(crate::conf()).unwrap_or_default();
    if std::fs::write(crate::conf(), changed(&text, new)).is_err() { return; }
    if new == 2 { picture(); } else if old == 2 { wallpaper_back(); }
    if number("bar") != Some(1) { crate::bar::set(false); }
    windows_mode();
}
/// Tells the running program that look.txt changed; starts one when there is none and something is needed now. `page`: settings page to come back to.
pub fn tell(page: usize) { post(page, false) }
/// After a look was chosen: a running program starts anew, also when only the switches under it changed.
pub fn tell_new(page: usize) { post(page, true) }
fn post(page: usize, anew: bool) {
    unsafe { if let Ok(h) = FindWindowW(w!("DaniMixer"), None) { let _ = PostMessageW(h, crate::RELOOK, WPARAM(page), LPARAM(anew as isize)); } else if STANDALONE.load(Relaxed) && (full() || number("bar") == Some(1)) { spawn(&["--hidden"]); } }
}
pub fn spawn(args: &[&str]) { if let Ok(e) = std::env::current_exe() { if let Ok(c) = std::process::Command::new(e).args(args).spawn() { unsafe { let _ = AllowSetForegroundWindow(c.id()); } } } }

// ---------- the Windows mode (taskbar and Start) ----------
// All our pictures are dark; a clear taskbar over them needs white clock and icons, which is Windows' dark mode. App colours are not touched.
const PERSONALIZE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
const LIGHT: PCWSTR = w!("SystemUsesLightTheme");
fn mode_file() -> PathBuf { crate::conf().with_file_name("mode-before.txt") }
#[derive(PartialEq, Debug)] enum Step { Nothing, Darken, GiveBack(bool), Forget }
/// `note`: what was written down when we made it dark ("1" light, "none" no value). `light`: the value now.
fn step(want: bool, note: Option<&str>, light: Option<u32>) -> Step {
    match (want, note) {
        (true, None) => if light == Some(0) { Step::Nothing } else { Step::Darken },
        (false, Some(n)) => if light == Some(0) { Step::GiveBack(n.trim() == "1") } else { Step::Forget },
        _ => Step::Nothing,
    }
}
unsafe fn light() -> Option<u32> { let (mut v, mut n) = (0u32, 4u32); RegGetValueW(HKEY_CURRENT_USER, PERSONALIZE, LIGHT, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)).is_ok().then_some(v) }
unsafe fn tell_windows() { let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None); }
unsafe fn set_mode(want: bool) -> bool {
    let note = std::fs::read_to_string(mode_file()).ok(); let now = light();
    match step(want, note.as_deref(), now) {
        Step::Nothing => true,
        Step::Forget => std::fs::remove_file(mode_file()).is_ok(),
        // without the note nothing is changed
        Step::Darken => { if std::fs::write(mode_file(), if now.is_some() { "1" } else { "none" }).is_err() { return false; } let v = 0u32; let ok = RegSetKeyValueW(HKEY_CURRENT_USER, PERSONALIZE, LIGHT, REG_DWORD.0, Some(&v as *const _ as _), 4).is_ok(); tell_windows(); ok }
        Step::GiveBack(value) => { let v = 1u32; let ok = if value { RegSetKeyValueW(HKEY_CURRENT_USER, PERSONALIZE, LIGHT, REG_DWORD.0, Some(&v as *const _ as _), 4).is_ok() } else { RegDeleteKeyValueW(HKEY_CURRENT_USER, PERSONALIZE, LIGHT).is_ok() }; if ok { let _ = std::fs::remove_file(mode_file()); tell_windows(); } ok }
    }
}
/// Called when the look or the clear taskbar changes.
pub fn windows_mode() { unsafe { set_mode(current() == 2 && number("bar") == Some(1)); } }
#[test] fn mode_steps() {
    assert_eq!(step(true, None, Some(1)), Step::Darken); assert_eq!(step(true, None, None), Step::Darken); assert_eq!(step(true, None, Some(0)), Step::Nothing);
    // made dark by us, then changed by the user: theirs stays
    assert_eq!(step(true, Some("1"), Some(1)), Step::Nothing); assert_eq!(step(false, Some("1"), Some(1)), Step::Forget);
    assert_eq!(step(false, Some("1"), Some(0)), Step::GiveBack(true)); assert_eq!(step(false, Some("none"), Some(0)), Step::GiveBack(false)); assert_eq!(step(false, None, Some(0)), Step::Nothing);
}

// ---------- Windows' own wallpaper ----------
fn saved() -> PathBuf { crate::conf().with_file_name("wallpaper-before.txt") }
/// Theirs, as far as Windows tells: a picture per screen, how it sits, the colour behind it, a slideshow, Spotlight.
#[derive(Default, PartialEq, Debug)] struct Before { position: i32, colour: u32, kind: u32, spotlight: u32, shuffle: i32, tick: u32, show: Vec<String>, screens: Vec<(String, String)> }
impl Before {
    fn text(&self) -> String { let mut s = format!("position\t{}\ncolour\t{}\nkind\t{}\nspotlight\t{}\nshuffle\t{}\ntick\t{}\n", self.position, self.colour, self.kind, self.spotlight, self.shuffle, self.tick); for p in &self.show { s += &format!("show\t{p}\n"); } for (m, p) in &self.screens { s += &format!("screen\t{m}\t{p}\n"); } s }
    fn parse(t: &str) -> Before { let mut b = Before::default(); for l in t.lines() { let Some((k, v)) = l.split_once('\t') else { continue }; let n = v.parse::<i64>().unwrap_or(0); match k { "position" => b.position = n as i32, "colour" => b.colour = n as u32, "kind" => b.kind = n as u32, "spotlight" => b.spotlight = n as u32, "shuffle" => b.shuffle = n as i32, "tick" => b.tick = n as u32, "show" => b.show.push(v.into()), "screen" => { if let Some((m, p)) = v.split_once('\t') { b.screens.push((m.into(), p.into())); } } _ => {} } } b }
}
const SPOT: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\DesktopSpotlight\\Settings");
unsafe fn dword(key: PCWSTR, name: PCWSTR) -> u32 { let (mut v, mut n) = (0u32, 4u32); if RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)).is_ok() { v } else { 0 } }
unsafe fn taken(p: PWSTR) -> String { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s }
unsafe fn desktop() -> Result<IDesktopWallpaper> { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
/// Is this one of the pictures we made?
fn ours(p: &str) -> bool { let p = std::path::Path::new(p); p.parent() == crate::conf().parent() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("desktop-")) }
unsafe fn read(d: &IDesktopWallpaper) -> Before {
    let mut b = Before { position: d.GetPosition().map(|p| p.0).unwrap_or(0), colour: d.GetBackgroundColor().map(|c| c.0).unwrap_or(0), kind: dword(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Wallpapers"), w!("BackgroundType")), spotlight: dword(SPOT, w!("EnabledState")), ..Default::default() };
    if b.kind == 2 || d.GetStatus().map(|s| s.0 & DSS_SLIDESHOW.0 != 0).unwrap_or(false) { b.kind = 2;
        if let Ok(a) = d.GetSlideshow() { for i in 0..a.GetCount().unwrap_or(0).min(500) { if let Ok(p) = a.GetItemAt(i).and_then(|x| x.GetDisplayName(SIGDN_FILESYSPATH)) { b.show.push(taken(p)); } } }
        let mut o = DESKTOP_SLIDESHOW_OPTIONS::default(); if d.GetSlideshowOptions(&mut o, &mut b.tick).is_ok() { b.shuffle = o.0; } }
    for i in 0..d.GetMonitorDevicePathCount().unwrap_or(0) { let Ok(m) = d.GetMonitorDevicePathAt(i) else { continue }; let path = d.GetWallpaper(PCWSTR(m.0)).map(|p| taken(p)).unwrap_or_default(); b.screens.push((taken(m), path)); }
    b
}
/// Our still picture of the theme as the normal Windows wallpaper. Theirs is written down first, once, and never with a picture of ours.
pub fn picture() {
    unsafe {
        let Ok(d) = desktop() else { return };
        if !saved().exists() {
            let mut b = read(&d); if b.screens.iter().any(|s| ours(&s.1)) { b.screens.retain(|s| !ours(&s.1)); }
            // Windows' own copy of the picture, for a source that is gone by the time we leave (theme and Spotlight pictures)
            if let Ok(a) = std::env::var("APPDATA") { let t = format!("{a}\\Microsoft\\Windows\\Themes\\"); let _ = std::fs::copy(format!("{t}TranscodedWallpaper"), format!("{t}DaniOS-before.jpg")); }
            if std::fs::write(saved(), b.text()).is_err() { return; }
        }
        let file = crate::conf().with_file_name(format!("desktop-{}.png", crate::look::get().theme));
        if crate::lock::still(&file.to_string_lossy(), (GetSystemMetrics(SM_CXSCREEN).max(640) as u32, GetSystemMetrics(SM_CYSCREEN).max(480) as u32), false).is_err() { return; }
        let _ = d.SetPosition(DWPOS_FILL); if d.SetWallpaper(PCWSTR::null(), &HSTRING::from(file.as_os_str())).is_err() { return; }
        for t in 0..crate::look::THEMES.len() { let old = file.with_file_name(format!("desktop-{t}.png")); if old != file { let _ = std::fs::remove_file(old); } }
    }
}
/// --wallpaper-back (back-to-normal, uninstall): the Windows mode and the wallpaper as they were.
pub fn give_back() -> bool { let mode = unsafe { set_mode(false) }; wallpaper_back() && mode }
/// Theirs back. The note is removed only when that worked, so it can be tried again.
pub fn wallpaper_back() -> bool {
    let Ok(t) = std::fs::read_to_string(saved()) else { return true };
    let b = Before::parse(&t);
    unsafe {
        let Ok(d) = desktop() else { return false };
        let copy = std::env::var("APPDATA").map(|a| format!("{a}\\Microsoft\\Windows\\Themes\\DaniOS-before.jpg")).unwrap_or_default();
        let _ = d.SetBackgroundColor(COLORREF(b.colour));
        let mut ok = true; let mut needed = false;
        for (m, p) in &b.screens { let p = if p.is_empty() || std::path::Path::new(p).is_file() { p.clone() } else { needed = true; copy.clone() }; ok &= d.SetWallpaper(&HSTRING::from(m.as_str()), &HSTRING::from(p.as_str())).is_ok() || b.screens.len() > 1; }
        let _ = d.SetPosition(DESKTOP_WALLPAPER_POSITION(b.position));
        if b.kind == 2 && !b.show.is_empty() {
            let ids: Vec<*mut ITEMIDLIST> = b.show.iter().filter_map(|p| { let mut id = std::ptr::null_mut(); SHParseDisplayName(&HSTRING::from(p.as_str()), None, &mut id, 0, None).ok()?; Some(id) }).collect();
            let list: Vec<*const ITEMIDLIST> = ids.iter().map(|i| *i as *const _).collect();
            if let Ok(a) = SHCreateShellItemArrayFromIDLists(&list) { ok &= d.SetSlideshow(&a).is_ok(); let _ = d.SetSlideshowOptions(DESKTOP_SLIDESHOW_OPTIONS(b.shuffle), b.tick); }
            for i in ids { CoTaskMemFree(Some(i as _)); }
        }
        // Spotlight has no function to switch it on; this is the note Settings keeps about it
        if b.spotlight == 1 { let one = 1u32; let _ = RegSetKeyValueW(HKEY_CURRENT_USER, SPOT, w!("EnabledState"), REG_DWORD.0, Some(&one as *const _ as _), 4); }
        if ok { if !needed { let _ = std::fs::remove_file(&copy); } let _ = std::fs::remove_file(saved()); for t in 0..crate::look::THEMES.len() { let _ = std::fs::remove_file(crate::conf().with_file_name(format!("desktop-{t}.png"))); } }
        ok
    }
}

// ---------- the settings window on its own ----------
pub static STANDALONE: AtomicBool = AtomicBool::new(false);
/// --settings when nothing shows a settings window: one that ends when it is closed, so that nothing of it stays in memory.
pub fn settings_alone(page: u32) {
    unsafe {
        let Ok(_m) = CreateMutexW(None, true, w!("DaniSettings.One")) else { return }; if GetLastError() == ERROR_ALREADY_EXISTS { crate::settings::open_day(page); return; }
        STANDALONE.store(true, Relaxed); crate::settings::spawn();
        let mut h = None; for _ in 0..100 { std::thread::sleep(std::time::Duration::from_millis(50)); h = FindWindowW(w!("DaniSettings"), None).ok(); if h.is_some() { break; } }
        let Some(h) = h else { return };
        if number("welcome").is_none() && page == 0 { crate::settings::welcome(); } else { crate::settings::open_day(page); }
        std::thread::sleep(std::time::Duration::from_secs(2));
        while IsWindowVisible(h).as_bool() { std::thread::sleep(std::time::Duration::from_millis(500)); }
    }
}

// ---------- the keeper ----------
static CREATED: AtomicU32 = AtomicU32::new(0);
static INJECTED: AtomicU64 = AtomicU64::new(0);
fn tick() -> u64 { unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } }
fn clear_bar(wait: u64) { std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(wait)); INJECTED.store(tick(), Relaxed); spawn(&["--bar", "on"]); }); }
unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        crate::RELOOK => { if full() { crate::again(h, wp.0); } else if number("bar") == Some(1) { clear_bar(0); if wp.0 > 0 { spawn(&["--settings-window", &wp.0.to_string()]); } } else { if wp.0 > 0 { spawn(&["--settings-window", &wp.0.to_string()]); } let _ = DestroyWindow(h); } }
        crate::OPEN => spawn(&["--settings"]),
        crate::TRAY => match lp.0 as u32 { WM_LBUTTONUP => spawn(&["--settings"]), WM_RBUTTONUP => { if let Ok(mn) = CreatePopupMenu() { let _ = AppendMenuW(mn, MF_STRING, 1, &HSTRING::from(tr("Settings", "Setări"))); let _ = AppendMenuW(mn, MF_STRING, 3, &HSTRING::from(tr("Quit", "Ieșire"))); let mut p = POINT::default(); let _ = GetCursorPos(&mut p); let _ = SetForegroundWindow(h); let c = TrackPopupMenu(mn, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, h, None).0; let _ = DestroyMenu(mn); match c { 1 => spawn(&["--settings"]), 3 => { let _ = DestroyWindow(h); } _ => {} } } } _ => {} },
        WM_COMMAND if wp.0 == 3 => { let _ = DestroyWindow(h); }
        WM_DESTROY => { crate::tray(h, false); PostQuitMessage(0); }
        _ if m != 0 && m == CREATED.load(Relaxed) => { crate::tray(h, true); let i = INJECTED.load(Relaxed); if i > 0 && tick() - i < 60_000 { crate::look::set("bar", 0); let _ = DestroyWindow(h); } else if number("bar") == Some(1) { clear_bar(4000); } }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}
/// Basic with nothing of ours switched on. Stays only while the taskbar is clear, and then only waits for messages.
pub fn keeper(hidden: bool, page: Option<u32>) -> Result<()> {
    unsafe {
        let settings = |p: u32| spawn(&["--settings-window", &p.to_string()]);
        if number("bar") != Some(1) { if page.is_some_and(|p| p > 0) || !hidden || number("welcome").is_none() { settings(page.unwrap_or(0)); } return Ok(()); }
        let inst: HINSTANCE = GetModuleHandleW(None)?.into(); RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("DaniMixer"), ..Default::default() });
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("DaniMixer"), w!("Dani Mixer"), WS_POPUP, 0, 0, 0, 0, None, None, inst, None)?;
        CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed); crate::tray(h, true); clear_bar(if hidden { 6000 } else { 0 });
        if page.is_some_and(|p| p > 0) || (!hidden || number("welcome").is_none()) { settings(page.unwrap_or(0)); }
        let mut m = MSG::default(); while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
        Ok(())
    }
}

#[test] fn looks() {
    let t = "theme=2\nwall=1\nstart=0\nbar=0\nlang=1\n";
    let b = changed(t, 2); let has = |s: &str, l: &str| s.lines().any(|x| x == l);
    assert!(has(&b, "basic=1") && has(&b, "simple=0") && has(&b, "bar=1") && has(&b, "wall=0") && has(&b, "volume=0") && has(&b, "kept=101000") && has(&b, "theme=2"), "{b}");
    assert_eq!(changed(&b, 2).matches("kept=").count(), 1);
    let f = changed(&b, 0); assert!(has(&f, "wall=1") && has(&f, "start=1") && has(&f, "bar=0") && has(&f, "volume=1") && has(&f, "basic=0") && has(&f, "chosen=1") && !f.contains("kept="), "{f}");
    let s = changed("lang=2\n", 1); assert!(has(&s, "simple=1") && has(&s, "basic=0") && has(&s, "wall=1") && has(&s, "start=1") && has(&s, "volume=1") && !s.contains("bar="), "{s}");
    assert_eq!(changed("wall=0\nstart=0\n", 0).matches("wall=").count(), 1);
}
/// Reads only: asking Windows what the wallpaper is now.
#[test] fn wallpaper_read() { unsafe { let Ok(d) = desktop() else { return }; let b = read(&d); println!("position {} kind {} spotlight {} screens {} slideshow items {}", b.position, b.kind, b.spotlight, b.screens.len(), b.show.len()); assert_eq!(Before::parse(&b.text()), b); } }
/// --keeper-memory FILE: what the keeper holds, with a window that is never shown (without its tray icon).
pub fn keeper_memory(out: &str) -> Result<()> { unsafe { let inst: HINSTANCE = GetModuleHandleW(None)?.into(); RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("DaniKeeperTest"), ..Default::default() }); let before = crate::hard::memory(); let _ = CreateWindowExW(WS_EX_TOOLWINDOW, w!("DaniKeeperTest"), None, WS_POPUP, 0, 0, 0, 0, None, None, inst, None)?; let _ = std::fs::write(out, format!("before its window: {before}\nkeeper: {}\n", crate::hard::memory())); Ok(()) } }
#[test] fn wallpaper_note() { let b = Before { position: 4, colour: 255, kind: 2, spotlight: 0, shuffle: 1, tick: 60000, show: vec!["X:\\Pictures".into()], screens: vec![("\\\\?\\DISPLAY#1".into(), "X:\\a b.jpg".into()), ("m2".into(), String::new())] }; assert_eq!(Before::parse(&b.text()), b); }
