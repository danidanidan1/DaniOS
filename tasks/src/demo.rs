//! Made-up apps for test pictures (--shot with --demo): a gaming evening, with icons of programs on this PC.
use super::data::*;

/// name, program whose icon it borrows, kind, processor %, memory MB, graphics %, video memory MB, disk KB/s
const APPS: &[(&str, &str, u8, f32, u64, f32, u64, u64)] = &[
    ("Fortnite", "", 0, 34.0, 6350, 91.0, 4300, 5200),
    ("Brave", "C:\\Program Files\\BraveSoftware\\Brave-Browser\\Application\\brave.exe", 0, 4.1, 2870, 3.0, 420, 180),
    ("Discord", "%LOCALAPPDATA%\\Discord\\app-1.0.9270\\Discord.exe", 0, 2.3, 720, 1.4, 190, 40),
    ("Obsidian", "%LOCALAPPDATA%\\Programs\\Obsidian\\Obsidian.exe", 0, 0.2, 410, 0.0, 60, 0),
    ("Steam", "C:\\Program Files (x86)\\Steam\\steam.exe", 1, 0.8, 380, 0.3, 90, 900),
    ("Desktop, taskbar and files", "C:\\Windows\\explorer.exe", 2, 0.6, 260, 0.0, 70, 12),
    ("Window drawing (DWM)", "C:\\Windows\\System32\\dwm.exe", 2, 1.7, 190, 4.2, 310, 0),
    ("Windows antivirus (Defender)", "", 2, 1.1, 240, 0.0, 0, 640),
    ("VLC media player", "C:\\Program Files\\VideoLAN\\VLC\\vlc.exe", 0, 0.5, 150, 0.6, 80, 300),
    ("Dani Mixer", "%LOCALAPPDATA%\\DaniOS\\DaniMixer.exe", 1, 0.1, 84, 0.0, 12, 0),
    ("Notepad++", "C:\\Program Files\\Notepad++\\notepad++.exe", 0, 0.0, 70, 0.0, 0, 0),
    ("Task Manager", "C:\\Windows\\System32\\Taskmgr.exe", 0, 0.4, 96, 0.0, 0, 4),
    ("Windows Command Processor", "C:\\Windows\\System32\\cmd.exe", 0, 0.0, 34, 0.0, 0, 0),
    ("WinRAR archiver", "C:\\Program Files\\WinRAR\\WinRAR.exe", 0, 0.0, 41, 0.0, 0, 0),
    ("CPU-Z", "C:\\Program Files\\CPUID\\CPU-Z\\cpuz.exe", 0, 0.1, 29, 0.0, 0, 0),
];

/// A blue square with a white F, standing in for a game that is not installed here.
fn game_icon() -> Pixels {
    let n = 96u32; let mut v = vec![0u8; (n * n * 4) as usize];
    for y in 0..n { for x in 0..n { let (dx, dy) = ((x as f32 - 47.5).abs() - 26.0, (y as f32 - 47.5).abs() - 26.0); let a = (20.5 - (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt()).clamp(0.0, 1.0);
        let letter = ((34..46).contains(&x) && (24..72).contains(&y)) || ((34..66).contains(&x) && (24..36).contains(&y)) || ((34..60).contains(&x) && (44..55).contains(&y)); let t = y as f32 / n as f32;
        let c = if letter { [255.0, 255.0, 255.0] } else { [235.0 - 50.0 * t, 140.0 - 70.0 * t, 40.0 + 60.0 * t] }; let i = ((y * n + x) * 4) as usize; for k in 0..3 { v[i + k] = (c[k] * a) as u8; } v[i + 3] = (255.0 * a) as u8; } }
    Pixels { size: n, bgra: v }
}

/// `step` changes the numbers a little (for the movement tests); `quiet` leaves the graphics card unused.
pub fn snap(step: u32, quiet: bool) -> Snap {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default(); let mb = 1048576u64;
    let mut s = Snap { cpu: 47.0, ghz: 3.1, mem: (14100 * mb, 32679 * mb), procs: 214, net: (1.4e6, 9e4), ..Default::default() };
    s.gpu.push(Gpu { name: "RTX 3070".into(), load: if quiet { 0.0 } else { 98.0 }, used: 5900 * mb, total: 8192 * mb, temp: 71, watt: 196.0 });
    s.disk = vec![Disk { name: "0 C:".into(), busy: 6.0, rate: 5e6 }, Disk { name: "1 D:".into(), busy: 1.0, rate: 2e5 }];
    let add = |s: &mut Snap, name: &str, path: String, kind: u8, u: Use| { let p = vec![Proc { pid: 1000 + s.groups.len() as u32 * 4, label: String::new(), u: u.clone(), started: 0 }]; s.groups.push(Group { key: name.to_lowercase(), name: crate::words::name(name), about: String::new(), path, kind, locked: false, u, p }); };
    for (i, a) in APPS.iter().enumerate() {
        let path = if a.1.is_empty() { format!("demo\\{}", a.0) } else { a.1.replace("%LOCALAPPDATA%", &local) };
        // the second step makes some apps grow and others shrink, enough to change their order
        let k = if step == 0 { 1.0 } else if i % 3 == 1 { 1.9 } else if i % 3 == 2 { 0.6 } else { 1.0 };
        let u = Use { cpu: a.3 * k, mem: (a.4 as f32 * k) as u64 * mb, gpu: if quiet { 0.0 } else { (a.5 * k).min(100.0) }, vram: a.6 * mb, disk: a.7 as f64 * 1024.0 * k as f64 };
        if let Some(p) = icon(&path) { s.icons.push((path.clone(), p)); } else if a.0 == "Fortnite" { s.icons.push((path.clone(), game_icon())); }
        add(&mut s, a.0, path, a.2, u);
    }
    for i in 0..104 { add(&mut s, &format!("Small helper {i}"), String::new(), 2, Use { cpu: 0.02, mem: (6 + i % 17) * mb, gpu: 0.0, vram: 0, disk: 0.0 }); }
    s
}
