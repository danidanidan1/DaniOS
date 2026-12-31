//! What this PC is and what of DaniOS is on it. Only reads, except the "start with Windows" entry of the desktop.
use std::path::{Path, PathBuf};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW};
use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

/// A text value (string, list or number) as text; None when it is not there.
pub fn reg(root: HKEY, key: PCWSTR, value: PCWSTR) -> Option<String> {
    unsafe {
        let mut kind = REG_VALUE_TYPE::default();
        let mut b = vec![0u16; 8192];
        let mut n = (b.len() * 2) as u32;
        if RegGetValueW(root, key, value, RRF_RT_ANY | RRF_SUBKEY_WOW6464KEY, Some(&mut kind), Some(b.as_mut_ptr() as _), Some(&mut n)).is_err() {
            return None;
        }
        if kind == REG_DWORD {
            return Some((b[0] as u32 | (b[1] as u32) << 16).to_string());
        }
        let s = String::from_utf16_lossy(&b[..n as usize / 2]);
        Some(s.trim_end_matches('\0').replace('\0', "\n").trim().to_string())
    }
}
fn key_opens(root: HKEY, key: PCWSTR) -> bool {
    unsafe {
        let mut h = HKEY::default();
        let ok = RegOpenKeyExW(root, key, 0, KEY_READ | KEY_WOW64_64KEY, &mut h).is_ok();
        if ok {
            let _ = RegCloseKey(h);
        }
        ok
    }
}

#[derive(Clone, Default, Debug)]
pub struct Pc {
    pub windows: String,
    pub ram_total: f64,
    pub ram_used: f64,
    pub processes: u32,
    pub cpu: String,
    pub gpu: String,
}

/// "Intel(R) Core(TM) i7-8700 CPU @ 3.20GHz" -> "Intel Core i7-8700"
fn tidy(s: &str) -> String {
    s.split('@').next().unwrap_or("").replace("(R)", "").replace("(TM)", "").replace(" CPU", "").replace(" Processor", "").split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn pc() -> Pc {
    let mut p = Pc::default();
    unsafe {
        let key = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
        let get = |v: PCWSTR| reg(HKEY_LOCAL_MACHINE, key, v).unwrap_or_default();
        let build: u32 = get(w!("CurrentBuildNumber")).parse().unwrap_or(0);
        let edition = match get(w!("EditionID")).as_str() {
            "Core" => "Home".to_string(),
            "CoreSingleLanguage" => "Home Single Language".into(),
            "Professional" => "Pro".into(),
            x => x.to_string(),
        };
        p.windows = format!("Windows {} {edition} {} (build {build})", if build >= 22000 { 11 } else { 10 }, get(w!("DisplayVersion")));
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if GlobalMemoryStatusEx(&mut m).is_ok() {
            p.ram_total = m.ullTotalPhys as f64 / 1073741824.0;
            p.ram_used = (m.ullTotalPhys - m.ullAvailPhys) as f64 / 1073741824.0;
        }
        let mut i = PERFORMANCE_INFORMATION::default();
        if GetPerformanceInfo(&mut i, std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32).is_ok() {
            p.processes = i.ProcessCount;
        }
        p.cpu = tidy(&reg(HKEY_LOCAL_MACHINE, w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0"), w!("ProcessorNameString")).unwrap_or_default());
        let mut cards: Vec<String> = vec![];
        for n in 0..32 {
            let mut d = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            if !EnumDisplayDevicesW(None, n, &mut d, 0).as_bool() {
                break;
            }
            let end = d.DeviceString.iter().position(|c| *c == 0).unwrap_or(d.DeviceString.len());
            let name = String::from_utf16_lossy(&d.DeviceString[..end]);
            // 8 = a mirror driver of some remote program
            if d.StateFlags & 8 == 0 && !name.is_empty() && !cards.contains(&name) {
                cards.push(name);
            }
        }
        p.gpu = cards.join(", ");
    }
    p
}

/// Can Windows make a restore point of the system drive? None = could not tell.
pub fn restore_points() -> Option<bool> {
    let lm = HKEY_LOCAL_MACHINE;
    let sr = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\SystemRestore");
    let policy = w!("SOFTWARE\\Policies\\Microsoft\\Windows NT\\SystemRestore");
    let clients = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\SPP\\Clients");
    let off = reg(lm, sr, w!("DisableSR")).as_deref() == Some("1") || reg(lm, policy, w!("DisableSR")).as_deref() == Some("1") || reg(lm, sr, w!("RPSessionInterval")).as_deref() == Some("0");
    if off {
        return Some(false);
    }
    if !key_opens(lm, clients) {
        return None;
    }
    // the volumes System Protection watches, written like \\?\Volume{...}\:(C%3A)
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).replace(':', "%3A");
    Some(reg(lm, clients, w!("{09F7EDC5-294E-4180-AF6A-FB0E6A0E9513}")).is_some_and(|v| v.contains(&format!("({drive})"))))
}

/// %LOCALAPPDATA%\DaniOS: where install.ps1 puts the desktop.
pub fn desktop_dir() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("DaniOS")
}
/// Our own two or three small files (language, measurements).
pub fn own_dir() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("DaniOS-launcher")
}

#[derive(Clone, Default, Debug)]
pub struct Desk {
    pub installed: bool,
    pub autostart: bool,
    pub has_dist: bool,
    /// the look of an installed desktop, as an index into run::LOOKS
    pub look_now: usize,
    /// install.ps1 has the look choice (-Look) and the task manager choice (-NoTasks)
    pub has_look: bool,
    pub has_no_tasks: bool,
    /// an installed desktop came with the task manager
    pub tasks_now: bool,
    pub has_browser: bool,
    pub elevated: bool,
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

pub fn desk(root: Option<&Path>) -> Desk {
    let dir = desktop_dir();
    let installed = dir.join("installed.txt").is_file();
    let inside = format!("{}\\", dir.display()).to_lowercase();
    let autostart = reg(HKEY_CURRENT_USER, RUN, w!("DaniMixer")).is_some_and(|v| v.to_lowercase().contains(&inside));
    let script = root.and_then(|r| std::fs::read_to_string(r.join("install.ps1")).ok()).unwrap_or_default();
    let look = std::fs::read_to_string(dir.join("look.txt")).unwrap_or_default();
    let on = |k: &str| look.lines().any(|l| l.trim() == k);
    Desk {
        installed,
        autostart,
        has_dist: root.is_some_and(|r| r.join("dist\\DaniMixer.exe").is_file()),
        look_now: if on("basic=1") { 0 } else if on("simple=1") { 1 } else { 2 },
        has_look: script.contains("$Look"),
        has_no_tasks: script.contains("$NoTasks"),
        tasks_now: dir.join("DaniTasks.exe").is_file(),
        has_browser: root.is_some_and(|r| r.join("optimizer\\browser.ps1").is_file()),
        elevated: unsafe { windows::Win32::UI::Shell::IsUserAnAdmin().as_bool() },
    }
}

/// The same entry that install.ps1 -Autostart and the desktop's own switch use.
pub fn set_autostart(on: bool) {
    unsafe {
        if on {
            let v = HSTRING::from(format!("\"{}\" --hidden", desktop_dir().join("DaniMixer.exe").display()));
            let bytes = (v.len() as u32 + 1) * 2;
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("DaniMixer"), REG_SZ.0, Some(v.as_ptr() as _), bytes);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("DaniMixer"));
        }
    }
}
