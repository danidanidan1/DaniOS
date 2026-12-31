//! Two languages, as in the desktop program: both texts stand together where they are used.
//! look.txt chooses (lang=0 as Windows, 1 English, 2 Romanian); it is read at start and when the window is activated again.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
#[link(name = "kernel32")] extern "system" { fn GetUserDefaultUILanguage() -> u16; }
static RO: AtomicBool = AtomicBool::new(false);

/// Our own look.txt first, then the desktop program's next door, else the language of Windows. True when the language changed.
pub fn load() -> bool {
    let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_default();
    let mut files = vec![dir.join("look.txt")]; if let Some(up) = dir.parent() { files.push(up.join("DaniMixer").join("look.txt")); }
    let lang = files.iter().find_map(|f| std::fs::read_to_string(f).ok()?.lines().find_map(|l| l.strip_prefix("lang=").map(|v| v.trim().to_string())));
    let ro = match lang.as_deref() { Some("1" | "en") => false, Some("2" | "ro") => true, _ => unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x18 } };
    RO.swap(ro, Relaxed) != ro
}
pub fn ro() -> bool { RO.load(Relaxed) }
pub fn tr(en: &'static str, ro_: &'static str) -> &'static str { if ro() { ro_ } else { en } }
/// Romanian writes a comma where English writes a point.
pub fn num(s: String) -> String { if ro() { s.replace('.', ",") } else { s } }
/// Romanian says "de" from twenty on: 5 nuclee, 28 de nuclee.
pub fn de(n: usize) -> &'static str { if n >= 20 && (n % 100 == 0 || n % 100 >= 20) { "de " } else { "" } }
/// Lower case and without Romanian marks, so that "cautare" finds "căutare".
pub fn plain(s: &str) -> String { s.to_lowercase().chars().map(|c| match c { 'ă' | 'â' => 'a', 'î' => 'i', 'ș' | 'ş' => 's', 'ț' | 'ţ' => 't', c => c }).collect() }
/// The names this program makes up for parts of Windows; the names of apps stay as they are.
pub fn name(n: &str) -> String {
    if !ro() { return n.to_string(); }
    if let Some(app) = n.strip_prefix("Web view inside ") { return format!("Pagină web în {app}"); }
    match n { "Windows kernel" => "Nucleul Windows", "Compressed memory" => "Memorie comprimată", "Windows registry" => "Registrul Windows", "Secure system" => "Sistem securizat", "Windows services" => "Servicii Windows", "Desktop, taskbar and files" => "Desktop, bară și fișiere", "Window drawing (DWM)" => "Desenarea ferestrelor (DWM)", "Windows antivirus (Defender)" => "Antivirus Windows (Defender)", "Windows search index" => "Căutarea Windows", "Web view (Edge)" => "Pagină web (Edge)", "Graphics" => "Grafică", _ => n }.to_string()
}
/// What a process does inside its app.
pub fn role(r: &str) -> String {
    if !ro() { return r.to_string(); }
    match r { "Extension" => "Extensie", "Tab or page" => "Filă sau pagină", "Graphics" => "Grafică", "Crash reporter" => "Raportare erori", "Network" => "Rețea", "Sound" => "Sunet", "Storage" => "Stocare", "Helper" => "Auxiliar", _ => r }.to_string()
}
