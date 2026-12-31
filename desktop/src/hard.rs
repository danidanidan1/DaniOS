//! What differs from PC to PC: any number of disks, any graphics card, any place Windows is installed in.
use std::ffi::c_void;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::*;

use windows::Win32::System::Performance::*;
#[link(name = "kernel32")] extern "system" { fn DeviceIoControl(h: HANDLE, code: u32, i: *const c_void, n: u32, o: *mut c_void, m: u32, r: *mut u32, v: *const c_void) -> i32; }

/// True for a plain path on a fixed disk of this PC. Looking at a network path makes Windows sign in to that computer, so a shortcut from the internet must never decide where we look.
pub fn on_fixed_disk(p: &str) -> bool {
    let b = p.as_bytes(); if b.len() < 4 || !b[0].is_ascii_alphabetic() || b[1] != b':' || !(b[2] == b'\\' || b[2] == b'/') { return false; }
    unsafe { GetDriveTypeW(&HSTRING::from(format!("{}:\\", b[0] as char))) == 3 } }
#[test] fn icon_paths() { for bad in ["", "C:", "\\\\host\\a.ico", "//host/a.ico", "\\\\?\\UNC\\host\\a.ico", "\\\\.\\C:\\a.ico", "a.ico", "C:a.ico"] { assert!(!on_fixed_disk(bad), "{bad}"); }
    if let Ok(d) = std::env::var("SystemRoot") { assert!(on_fixed_disk(&format!("{d}\\a.ico"))); } }
/// Real local disks as (letter, free, all). Cloud drives such as Google Drive call themselves fixed too, but have no disk underneath; USB sticks are left out.
pub fn disks() -> Vec<(char, u64, u64)> { unsafe {
    // tests: a PC with six disks
    if std::env::var_os("DANI_SIX_DISKS").is_some() { return (0..6u64).map(|i| ((b'C' + i as u8) as char, (40 + i * 310) << 30, (238 + i * 700) << 30)).collect(); }
    let have = GetLogicalDrives(); let mut v = vec![];
    for i in 0..26u32 { if have & (1 << i) == 0 { continue; } let c = (b'A' + i as u8) as char; let root = HSTRING::from(format!("{c}:\\")); if GetDriveTypeW(&root) != 3 { continue; }
        let Ok(h) = CreateFileW(&HSTRING::from(format!("\\\\.\\{c}:")), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None) else { continue }; let mut b = [0u8; 256]; let mut n = 0; let real = DeviceIoControl(h, 0x560000, std::ptr::null(), 0, b.as_mut_ptr() as _, 256, &mut n, std::ptr::null()) != 0 && b[0] > 0; let _ = CloseHandle(h); if !real { continue; }
        let (mut free, mut all) = (0u64, 0u64); if GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut all), None).is_ok() && all > 0 { v.push((c, free, all)); } }
    v } }

/// Load of the busiest graphics engine, the number Windows' own task manager shows. For cards without nvml.dll: AMD, Intel and the rest.
pub struct Engines { q: isize, c: isize }
impl Engines {
    pub fn open() -> Option<Engines> { unsafe { let mut q = 0; if PdhOpenQueryW(None, 0, &mut q) != 0 { return None; } let mut c = 0; if PdhAddEnglishCounterW(q, w!("\\GPU Engine(*)\\Utilization Percentage"), 0, &mut c) != 0 { PdhCloseQuery(q); return None; } PdhCollectQueryData(q); Some(Engines { q, c }) } }
    pub fn read(&self) -> Option<f32> { unsafe {
        if PdhCollectQueryData(self.q) != 0 { return None; } let (mut n, mut k) = (0u32, 0u32); let f = PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000); if PdhGetFormattedCounterArrayW(self.c, f, &mut n, &mut k, None) != 0x800007D2 || n == 0 { return None; }
        let mut b = vec![0u64; n as usize / 8 + 2]; let p = b.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W; if PdhGetFormattedCounterArrayW(self.c, f, &mut n, &mut k, Some(p)) != 0 { return None; }
        // pid_4_luid_0x0_0x1234_phys_0_eng_3_engtype_Copy: the same engine of one card, added up over all programs
        let mut sum: std::collections::HashMap<String, f64> = Default::default(); for i in std::slice::from_raw_parts(p, k as usize) { let v = i.FmtValue.Anonymous.doubleValue; if i.FmtValue.CStatus > 1 || v <= 0.0 { continue; } let s = i.szName.to_string().unwrap_or_default(); let key = s.find("luid_").map(|p| s[p..].to_string()).unwrap_or(s); *sum.entry(key).or_default() += v; }
        Some(sum.values().copied().fold(0.0, f64::max).min(100.0) as f32) } }
}
impl Drop for Engines { fn drop(&mut self) { unsafe { PdhCloseQuery(self.q); } } }

/// Scale for a window of this size: what Windows is set to, but never bigger than the screen.
pub fn fit(w: f32, h: f32) -> f32 { use windows::Win32::UI::{HiDpi::GetDpiForSystem, WindowsAndMessaging::*}; unsafe { let s = GetDpiForSystem().max(96) as f32 / 96.0; let (cw, ch) = (GetSystemMetrics(SM_CXSCREEN) as f32, GetSystemMetrics(SM_CYSCREEN) as f32); s.min(cw / w).min(ch / h).max(0.4) } }
/// (running on battery, battery saver on). Looked up every five seconds at most.
fn power() -> (bool, bool) { use std::sync::Mutex; use std::time::Instant; use windows::Win32::System::Power::*; static B: Mutex<Option<(Instant, (bool, bool))>> = Mutex::new(None); let mut b = B.lock().unwrap_or_else(|e| e.into_inner()); if let Some((t, v)) = *b { if t.elapsed().as_secs() < 5 { return v; } } let mut s = SYSTEM_POWER_STATUS::default(); let ok = unsafe { GetSystemPowerStatus(&mut s) }.is_ok(); let v = (ok && s.ACLineStatus == 0, ok && s.SystemStatusFlag == 1); *b = Some((Instant::now(), v)); v }
pub fn battery() -> bool { power().0 }
pub fn saver() -> bool { power().1 }
/// Does Ctrl + Alt (the same as AltGr) with this key write a letter in one of the keyboard layouts in use? Hungarian types @ that way.
pub fn writes(vk: u16) -> bool { use windows::Win32::UI::Input::KeyboardAndMouse::*; unsafe { let mut l = [HKL::default(); 16]; let n = GetKeyboardLayoutList(Some(&mut l)).clamp(0, 16) as usize; let mut k = [0u8; 256]; for v in [VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU] { k[v.0 as usize] = 0x80; } l[..n].iter().any(|l| { let mut b = [0u16; 8]; let r = ToUnicodeEx(vk as u32, MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_VSC, *l), &k, &mut b, 4, *l); r != 0 && b[0] >= 32 }) } }

/// The drive Windows is on, C on most PCs.
pub fn system_drive() -> char { std::env::var("SystemDrive").ok().and_then(|s| s.chars().next()).unwrap_or('C').to_ascii_uppercase() }
/// "c:\windows\" on most PCs, always in lower case.
pub fn windows_dir() -> &'static str { static D: std::sync::OnceLock<String> = std::sync::OnceLock::new(); D.get_or_init(|| std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()).to_lowercase().trim_end_matches('\\').to_string() + "\\") }
#[test] fn this_pc() { let d = disks(); println!("disks {d:?}"); assert!(d.iter().any(|x| x.0 == system_drive()) && d.iter().all(|x| x.1 <= x.2)); let e = Engines::open().expect("counter"); std::thread::sleep(std::time::Duration::from_millis(1000)); let t = std::time::Instant::now(); let r = e.read(); println!("graphics {r:?} in {:?}", t.elapsed()); assert!(r.is_some_and(|v| (0.0..=100.0).contains(&v))); assert!(windows_dir().ends_with("\\windows\\")); }
/// Simple look: the drawing library keeps no worker threads and hands its spare memory back after use.
pub fn lean() -> windows::Win32::Graphics::Direct3D11::D3D11_CREATE_DEVICE_FLAG { use windows::Win32::Graphics::Direct3D11::*; if crate::look::quick() { D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS } else { D3D11_CREATE_DEVICE_FLAG(0) } }
pub fn trim(x: &windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext) { if !crate::look::quick() { return; } use windows::core::Interface; unsafe { x.ClearState(); x.Flush(); if let Ok(d) = x.GetDevice().and_then(|d| d.cast::<windows::Win32::Graphics::Dxgi::IDXGIDevice3>()) { d.Trim(); } } }
/// This program's own memory, for the measuring switches.
pub fn memory() -> String { use windows::Win32::System::{ProcessStatus::*, Threading::GetCurrentProcess}; std::thread::sleep(std::time::Duration::from_millis(800)); unsafe { let mut m = PROCESS_MEMORY_COUNTERS_EX::default(); let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, std::mem::size_of_val(&m) as u32); format!("private {:.1} MB, working set {:.1} MB", m.PrivateUsage as f64 / 1048576.0, m.WorkingSetSize as f64 / 1048576.0) } }
/// A PC that should start with the simple look: up to 4 GB of memory, up to 2 processors, or no working graphics driver.
fn is_weak(memory: u64, processors: usize, no_card: bool) -> bool { memory <= 9 << 29 || processors <= 2 || no_card }
pub fn weak() -> bool { use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX}; use windows::Win32::Graphics::Dxgi::*; unsafe {
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() }; let memory = if GlobalMemoryStatusEx(&mut m).is_ok() { m.ullTotalPhys } else { u64::MAX };
    // without a driver there is only Windows' own "Basic Render Driver" (vendor 0x1414, device 0x8C)
    let mut card = false; if let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() { let mut i = 0; while let Ok(a) = f.EnumAdapters1(i) { i += 1; if let Ok(d) = a.GetDesc1() { card |= d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0 && !(d.VendorId == 0x1414 && d.DeviceId == 0x8C); } } }
    is_weak(memory, std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8), !card) } }
#[test] fn weak_pcs() { let g = 1u64 << 30; assert!(is_weak(4 * g, 8, false) && is_weak(16 * g, 2, false) && is_weak(16 * g, 8, true) && !is_weak(8 * g, 4, false)); }
/// The graphics card; DANI_WARP=1 draws on the processor, for tests of a PC without a working driver.
pub fn driver() -> windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE { use windows::Win32::Graphics::Direct3D::*; if std::env::var_os("DANI_WARP").is_some() || crate::look::quick() { D3D_DRIVER_TYPE_WARP } else { D3D_DRIVER_TYPE_HARDWARE } }
