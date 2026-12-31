//! Two languages. Both texts stand together where they are used; look.txt says which one is shown (lang=0 as Windows, 1 English, 2 Romanian).
use std::sync::OnceLock;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::{GetDateFormatEx, GetUserDefaultUILanguage};

/// English, Română: for texts that live in constants.
pub type Two = (&'static str, &'static str);
fn windows_ro() -> bool { static W: OnceLock<bool> = OnceLock::new(); *W.get_or_init(|| unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x18 }) }
/// Cheap enough while drawing: look::get only looks at look.txt's date three times a second.
pub fn ro() -> bool { match crate::look::get().lang { 1 => false, 2 => true, _ => windows_ro() } }
pub fn tr(en: &'static str, ro_: &'static str) -> &'static str { if ro() { ro_ } else { en } }
pub fn pick(t: Two) -> &'static str { tr(t.0, t.1) }

pub const MONTHS: [Two; 12] = [("January", "ianuarie"), ("February", "februarie"), ("March", "martie"), ("April", "aprilie"), ("May", "mai"), ("June", "iunie"), ("July", "iulie"), ("August", "august"), ("September", "septembrie"), ("October", "octombrie"), ("November", "noiembrie"), ("December", "decembrie")];
/// Sunday first, the way Windows counts.
pub const DAYS: [Two; 7] = [("Sunday", "duminică"), ("Monday", "luni"), ("Tuesday", "marți"), ("Wednesday", "miercuri"), ("Thursday", "joi"), ("Friday", "vineri"), ("Saturday", "sâmbătă")];
/// Romanian writes months and days small, but not at the start of a line.
pub fn cap(s: &str) -> String { s.chars().take(1).flat_map(char::to_uppercase).chain(s.chars().skip(1)).collect() }
/// "Friday, December 25" or "vineri, 25 decembrie"; month from 1.
pub fn long_date(weekday: usize, day: u32, month: u32) -> String { let (w, m) = (pick(DAYS[weekday % 7]), pick(MONTHS[(month as usize).clamp(1, 12) - 1])); if ro() { format!("{w}, {day} {m}") } else { format!("{w}, {m} {day}") } }
/// A date written by Windows in our language, not in the one of the PC; `None` is today.
pub unsafe fn date(when: Option<*const SYSTEMTIME>, en: PCWSTR, ro_: PCWSTR) -> String {
    let (locale, form) = if ro() { (w!("ro-RO"), ro_) } else { (w!("en-US"), en) }; let mut b = [0u16; 64];
    let n = GetDateFormatEx(locale, Default::default(), when, form, Some(&mut b), PCWSTR::null()) as usize; cap(&String::from_utf16_lossy(&b[..n.max(1) - 1]))
}
/// Lower case and without Romanian marks, so that "camera" and "cameră" find the same.
pub fn plain(s: &str) -> String { s.to_lowercase().chars().map(|c| match c { 'ă' | 'â' => 'a', 'î' => 'i', 'ș' | 'ş' => 's', 'ț' | 'ţ' => 't', c => c }).collect() }
