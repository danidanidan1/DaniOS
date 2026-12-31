//! The user's own look: colour themes and the small choices. Kept in look.txt next to the program and read again only when that file changes.
use std::{sync::Mutex, time::{Instant, SystemTime}};
pub struct Theme { pub name: crate::words::Two, pub sky: [u32; 2], pub waves: [u32; 5], pub accent: u32, /** window background, top and bottom */ pub pane: [u32; 2] }
pub const THEMES: [Theme; 6] = [
    Theme { name: ("Night", "Noapte"), sky: [0x07090F, 0x10141F], waves: [0x2B3F8F, 0x3A6FD8, 0x5BC8C0, 0x7A5BE0, 0x1F2F6B], accent: 0x6480F0, pane: [0x131933, 0x0E1225] },
    Theme { name: ("Aurora", "Auroră"), sky: [0x040B0E, 0x0A1A1C], waves: [0x146B62, 0x1FA97F, 0x8BE58A, 0x2C7FB8, 0x0E4A4F], accent: 0x1C9A78, pane: [0x0F2627, 0x0A1819] },
    Theme { name: ("Sunset", "Apus"), sky: [0x100814, 0x241019], waves: [0x7A2B5F, 0xE0634A, 0xF6B25C, 0xB0406E, 0x4A1D4F], accent: 0xD4573F, pane: [0x2A1526, 0x190D19] },
    Theme { name: ("Ocean", "Ocean"), sky: [0x030A14, 0x071B2E], waves: [0x0E4E8C, 0x1688C9, 0x63D6EE, 0x2563C7, 0x0A3563], accent: 0x1A80C4, pane: [0x0C2138, 0x081526] },
    Theme { name: ("Cherry", "Cireș"), sky: [0x10070D, 0x1F0F1B], waves: [0x8C2F5E, 0xE0608F, 0xF7B3C8, 0x9A5BD0, 0x5A1F45], accent: 0xCE4F7E, pane: [0x2A1324, 0x1A0C17] },
    Theme { name: ("Graphite", "Grafit"), sky: [0x08090A, 0x131517], waves: [0x3A4148, 0x66707A, 0xB4BEC8, 0x505A66, 0x262B31], accent: 0x66788C, pane: [0x1D2125, 0x131619] },
];
#[derive(Clone, Copy, PartialEq, Debug)] pub struct Look { pub theme: usize, pub dock: usize, pub beat: usize, pub flow: usize, pub clock: bool, pub snow: bool, pub pc: bool, pub cal: bool, pub music: bool, /** 0 as Windows, 1 English, 2 Romanian */ pub lang: usize }
impl Look { /** milliseconds between two pictures of the live desktop */ pub fn wait(&self) -> u32 { [33, 16, 8][self.flow] } pub fn t(&self) -> &'static Theme { &THEMES[self.theme] } pub fn dock_size(&self) -> f32 { [0.84, 1.0, 1.2][self.dock] } pub fn beat_size(&self) -> f32 { [0.0, 1.0, 1.9][self.beat] } }
fn read() -> Look { let s = std::fs::read_to_string(crate::conf()).unwrap_or_default(); let n = |k: &str, d: usize, max: usize| s.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')?.trim().parse::<usize>().ok()).unwrap_or(d).min(max); Look { theme: n("theme", 0, THEMES.len() - 1), dock: n("dock", 1, 2), beat: n("beat", 1, 2), flow: n("flow", 1, 2), clock: n("clock", 1, 1) == 1, snow: n("snow", 1, 1) == 1, pc: n("pc", 1, 1) == 1, cal: n("cal", 1, 1) == 1, music: n("music", 1, 1) == 1, lang: s.lines().find_map(|l| match l.strip_prefix("lang=")?.trim() { "1" | "en" => Some(1), "2" | "ro" => Some(2), _ => Some(0) }).unwrap_or(0) } }
/// The simple and the basic look: still picture, no animation, little memory. Fixed while the program runs: a change starts it anew.
pub fn quick() -> bool { static Q: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); *Q.get_or_init(|| crate::basic::current() != 0) }
static NOW: Mutex<Option<(Instant, Option<SystemTime>, Look)>> = Mutex::new(None);
/// Cheap enough for every frame: looks at the file's date three times a second.
pub fn get() -> Look { let mut n = NOW.lock().unwrap_or_else(|e| e.into_inner()); if let Some((at, _, l)) = &*n { if at.elapsed().as_millis() < 330 { return *l; } } let d = std::fs::metadata(crate::conf()).and_then(|m| m.modified()).ok(); let l = match &*n { Some((_, o, l)) if *o == d => *l, _ => read() }; *n = Some((Instant::now(), d, l)); l }
pub fn number(k: &str) -> Option<usize> { std::fs::read_to_string(crate::conf()).ok()?.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')?.trim().parse().ok()) }
pub fn set(k: &str, v: usize) { crate::set_value(k, v); if let Ok(mut n) = NOW.lock() { *n = None; } }
pub fn forget(k: &str) { crate::drop_value(k); if let Ok(mut n) = NOW.lock() { *n = None; } }
pub fn rgb(c: u32) -> [f32; 3] { [16, 8, 0].map(|s| ((c >> s) & 255) as f32 / 255.0) }
/// Sky and wave colours the way the shader wants them.
pub fn colours(l: &Look) -> [f32; 28] { let t = l.t(); let mut o = [0.0; 28]; for (i, c) in t.sky.iter().chain(t.waves.iter()).enumerate() { o[i * 4..i * 4 + 3].copy_from_slice(&rgb(*c)); } o }
/// A list from look.txt, in lower case: `first=brave, discord`.
pub fn words(k: &str, d: &str) -> Vec<String> { let s = std::fs::read_to_string(crate::conf()).unwrap_or_default(); let v = s.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=').map(str::to_string)).unwrap_or_else(|| d.to_string()); v.split(',').map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect() }
/// A window background a little lighter than the sky, for the Start menu, the panel and the cards.
pub fn pane(i: usize, by: f32) -> [f32; 3] { rgb(get().t().pane[i]).map(|v| (v * by).min(1.0)) }
pub fn accent() -> u32 { get().t().accent }
pub fn card() -> u32 { pane(0, 1.35).iter().fold(0, |a, v| (a << 8) | (v * 255.0) as u32) }

// Notes in the calendar: one per line, 20261225<tab>text.
fn notes_file() -> std::path::PathBuf { crate::conf().with_file_name("calendar.txt") }
static NOTES: Mutex<Option<(Instant, Option<SystemTime>, Vec<(u32, String)>)>> = Mutex::new(None);
pub fn notes() -> Vec<(u32, String)> { let mut n = NOTES.lock().unwrap_or_else(|e| e.into_inner()); if let Some((at, _, l)) = &*n { if at.elapsed().as_millis() < 500 { return l.clone(); } } let d = std::fs::metadata(notes_file()).and_then(|m| m.modified()).ok(); let l = match n.take() { Some((_, o, l)) if o == d => l, _ => { let mut v: Vec<(u32, String)> = std::fs::read_to_string(notes_file()).unwrap_or_default().lines().filter_map(|l| { let (a, b) = l.split_once('\t')?; Some((a.parse().ok().filter(|d| real_day(*d))?, b.to_string())) }).collect(); v.sort_by_key(|n| n.0); v } }; *n = Some((Instant::now(), d, l.clone())); l }
fn real_day(d: u32) -> bool { (1900..2100).contains(&(d / 10000)) && (1..=12).contains(&(d / 100 % 100)) && (1..=31).contains(&(d % 100)) }
/// Written to a second file first, so that a power cut never leaves half a calendar.
fn store(v: &[(u32, String)]) -> bool { let f = notes_file(); let t = f.with_extension("new"); let s: String = v.iter().map(|n| format!("{}\t{}\n", n.0, n.1)).collect(); let ok = std::fs::write(&t, s).is_ok() && std::fs::rename(&t, &f).is_ok(); if let Ok(mut n) = NOTES.lock() { *n = None; } ok }
pub fn note_add(day: u32, text: &str) -> bool { let t = text.replace(['\t', '\n', '\r'], " ").trim().to_string(); if t.is_empty() { return false; } let mut v = notes(); v.push((day, t)); v.sort_by_key(|n| n.0); store(&v) }
pub fn note_drop(day: u32, text: &str) -> bool { let mut v = notes(); if let Some(i) = v.iter().position(|n| n.0 == day && n.1 == text) { v.remove(i); } store(&v) }

/// Orthodox Easter Sunday as a day number (Meeus, Julian calendar, moved 13 days: right from 1900 to 2099).
fn easter(y: i32) -> i32 { let (a, b, c) = (y % 4, y % 7, y % 19); let d = (19 * c + 15) % 30; let e = (2 * a + 4 * b - d + 34) % 7; let n = d + e + 114; crate::widgets::day_number(y, (n / 31) as u32, (n % 31 + 1) as u32) + 13 }
/// Name of the holiday and whether it is a day off by law.
pub fn holiday(day: u32) -> Option<(&'static str, bool)> { holiday_in(day, crate::words::ro()) }
/// In English only the days known everywhere, and none is a day off: that is Romanian law.
fn holiday_in(day: u32, ro: bool) -> Option<(&'static str, bool)> {
    if !ro { return Some((match day % 10000 { 101 => "New Year's Day", 214 => "Valentine's Day", 1031 => "Halloween", 1224 => "Christmas Eve", 1225 => "Christmas", 1231 => "New Year's Eve", _ => return None }, false)); }
    let (y, md) = (day as i32 / 10000, day % 10000); let n = crate::widgets::day_number(y, md / 100, md % 100) - easter(y);
    match n { -7 => return Some(("Floriile", false)), -2 => return Some(("Vinerea Mare", true)), 0 => return Some(("Paștele", true)), 1 => return Some(("A doua zi de Paște", true)), 39 => return Some(("Înălțarea", false)), 49 => return Some(("Rusaliile", true)), 50 => return Some(("A doua zi de Rusalii", true)), _ => {} }
    Some(match md { 101 => ("Anul Nou", true), 102 => ("A doua zi de Anul Nou", true), 106 => ("Boboteaza", true), 107 => ("Sfântul Ion", true), 124 => ("Ziua Unirii", true), 214 => ("Valentine's Day", false), 224 => ("Dragobete", false), 301 => ("Mărțișor", false), 308 => ("Ziua Femeii", false), 501 => ("Ziua Muncii", true), 601 => ("Ziua Copilului", true), 815 => ("Sfânta Maria", true), 1031 => ("Halloween", false), 1130 => ("Sfântul Andrei", true), 1201 => ("Ziua Națională", true), 1206 => ("Moș Nicolae", false), 1224 => ("Ajunul Crăciunului", false), 1225 => ("Crăciunul", true), 1226 => ("A doua zi de Crăciun", true), 1231 => ("Revelion", false), _ => return None })
}
/// The next holidays from a day on.
pub fn coming(from: u32, count: usize) -> Vec<(u32, &'static str, bool)> { coming_in(from, count, crate::words::ro()) }
fn coming_in(from: u32, count: usize, ro: bool) -> Vec<(u32, &'static str, bool)> { let mut v = vec![]; let (mut y, mut m, mut d) = (from / 10000, from / 100 % 100, from % 100); for _ in 0..400 { let id = y * 10000 + m * 100 + d; if let Some(h) = holiday_in(id, ro) { v.push((id, h.0, h.1)); if v.len() == count { break; } } d += 1; if d > 31 { d = 1; m += 1; if m > 12 { m = 1; y += 1; } } else if d > 28 { let next = if m == 12 { crate::widgets::day_number(y as i32 + 1, 1, 1) } else { crate::widgets::day_number(y as i32, m + 1, 1) }; if crate::widgets::day_number(y as i32, m, d) >= next { d = 1; m += 1; if m > 12 { m = 1; y += 1; } } } } v }
#[test] fn easters() { use crate::widgets::day_number as n; for (y, m, d) in [(2023, 4, 16), (2024, 5, 5), (2025, 4, 20), (2026, 4, 12), (2027, 5, 2), (2028, 4, 16)] { assert_eq!(easter(y), n(y, m, d), "{y}"); } assert_eq!(holiday_in(20260531, true), Some(("Rusaliile", true))); assert_eq!(holiday_in(20260531, false), None); assert_eq!(coming_in(20261225, 4, true).iter().map(|h| h.0).collect::<Vec<_>>(), [20261225, 20261226, 20261231, 20270101]); let c = coming_in(20270108, 6, true); assert_eq!(c[0].0, 20270124); assert!(c.iter().any(|h| h.0 == 20270301)); }
