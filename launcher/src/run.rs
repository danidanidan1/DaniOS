//! Runs the DaniOS scripts. This file is the security border of the launcher:
//!
//! * the launcher runs without administrator rights; started "as administrator" it runs nothing, and
//!   on accounts where every program is elevated every script goes through the protected copy;
//! * every word of a command is built here from checked values ([`Task::command`]);
//! * the administrator side is one Windows PowerShell, by its full System32 path, whose code is passed
//!   on the command line (nothing is read from a file a normal program could swap). It copies the
//!   files on a fixed list into a new folder only administrators can open (each is read once, hashed,
//!   and exactly those bytes are written), refuses a link anywhere below the DaniOS folder and any file
//!   whose SHA-256 is not the one built into this program, and runs the copy. Nothing else is copied.
//!   Normal users may read one thing there: the progress log.

use crate::data::{good_id, good_run, PROFILES};
use std::{
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, HWND, WAIT_OBJECT_0, WIN32_ERROR};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TokenElevationType, TOKEN_QUERY};
use windows::Win32::System::Registry::{RegCloseKey, RegEnumKeyExW, RegEnumValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ};
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken, GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, SW_HIDE};

include!(concat!(env!("OUT_DIR"), "/scripts.rs"));

const NO_WINDOW: u32 = 0x0800_0000;
/// Exit codes of the administrator side itself.
pub const CHANGED: i32 = 40;
const NOT_PROTECTED: i32 = 41;

pub fn system32() -> PathBuf {
    let mut b = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut b)) } as usize;
    PathBuf::from(String::from_utf16_lossy(&b[..n.min(b.len())]))
}
pub fn powershell() -> PathBuf {
    system32().join("WindowsPowerShell\\v1.0\\powershell.exe")
}

/// The folder of the release zip: where the program is, or one up (dist\ of a source build).
pub fn find_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let here = exe.parent()?;
    let found = [Some(here), here.parent()].into_iter().flatten().find(|d| d.join("optimizer\\DaniOS.ps1").is_file()).map(|d| d.to_path_buf());
    found
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    /// no administrator rights: the usual case
    Normal,
    /// raised through UAC ("Run as administrator"): run nothing
    Blocked,
    /// built-in Administrator or UAC off: everything is elevated, so everything is verified first
    AllProtected,
}

/// `kind` is TOKEN_ELEVATION_TYPE: 1 default, 2 full, 3 limited.
pub fn classify(kind: i32, elevated: bool) -> Mode {
    match (kind, elevated) {
        (2, _) => Mode::Blocked,
        (_, true) => Mode::AllProtected,
        _ => Mode::Normal,
    }
}

/// How this program was started. If Windows will not say, nothing is run.
pub fn mode() -> Mode {
    static MODE: std::sync::OnceLock<Mode> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| unsafe {
        let mut token = Default::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return Mode::Blocked;
        }
        let (mut kind, mut up, mut n) = (0i32, 0u32, 0u32);
        let a = GetTokenInformation(token, TokenElevationType, Some(&mut kind as *mut _ as _), 4, &mut n);
        let b = GetTokenInformation(token, TokenElevation, Some(&mut up as *mut _ as _), 4, &mut n);
        let _ = CloseHandle(token);
        if a.is_err() || b.is_err() {
            return Mode::Blocked;
        }
        classify(kind, up != 0)
    })
}

/// Environment variables with which .NET loads other code into PowerShell before its first line.
pub fn dangerous_variable(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    let profiler = n.contains("PROFIL");
    n == "COR_ENABLE_PROFILING"
        || n.starts_with("COR_PROFILER")
        || n.starts_with("CORECLR_") && profiler
        || n.starts_with("DOTNET_") && profiler && !n.contains("OPTOUT")
        || n == "DOTNET_STARTUP_HOOKS"
        || n.starts_with("APPDOMAIN_MANAGER_")
        || n == "DEVPATH"
        || n.starts_with("COMPLUS_") && (profiler || ["VERSION", "INSTALLROOT", "DEFAULTVERSION", "BUILDFLAVOR", "CONFIG", "ACTIVATION"].iter().any(|x| n.contains(x)))
}

/// Names of the values of a key of the current user, and of its keys one level down.
/// A missing key is fine; a key that cannot be read to its end is an error, never "nothing there".
fn user_names(key: &str, out: &mut Vec<String>, deeper: bool) -> Result<(), String> {
    let failed = |e: WIN32_ERROR| Err(format!("HKCU\\{key} ({})", e.0));
    unsafe {
        let mut h = HKEY::default();
        match RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(key), 0, KEY_READ, &mut h) {
            ERROR_SUCCESS => {}
            ERROR_FILE_NOT_FOUND => return Ok(()),
            e => return failed(e),
        }
        let mut result = Ok(());
        let mut name = vec![0u16; 16384];
        for i in 0.. {
            let mut n = name.len() as u32;
            match RegEnumValueW(h, i, windows::core::PWSTR(name.as_mut_ptr()), &mut n, None, None, None, None) {
                ERROR_SUCCESS => {}
                ERROR_NO_MORE_ITEMS => break,
                e => { result = failed(e); break; }
            }
            out.push(String::from_utf16_lossy(&name[..n as usize]));
        }
        for i in 0.. {
            let mut n = name.len() as u32;
            if !deeper || result.is_err() {
                break;
            }
            match RegEnumKeyExW(h, i, windows::core::PWSTR(name.as_mut_ptr()), &mut n, None, windows::core::PWSTR::null(), None, None) {
                ERROR_SUCCESS => {}
                ERROR_NO_MORE_ITEMS => break,
                e => { result = failed(e); break; }
            }
            let sub = format!("{key}\\{}", String::from_utf16_lossy(&name[..n as usize]));
            result = user_names(&sub, out, false);
        }
        let _ = RegCloseKey(h);
        result
    }
}

/// The first dangerous variable an elevated PowerShell would get: from this process or the user's settings.
/// If the settings cannot be read, their place is named instead: then nothing is started as administrator either.
fn planted_variable() -> Option<String> {
    let mut names: Vec<String> = std::env::vars_os().map(|v| v.0.to_string_lossy().into_owned()).collect();
    for (key, deeper) in [("Environment", false), ("Volatile Environment", true)] {
        if let Err(place) = user_names(key, &mut names, deeper) {
            return Some(place);
        }
    }
    names.into_iter().find(|n| dangerous_variable(n))
}

/// What a script is asked to do. Only these exist.
#[derive(Debug, Clone, PartialEq)]
pub enum Task {
    List,
    Status,
    Preview { profile: usize, include: Vec<String>, exclude: Vec<String> },
    Apply { profile: usize, include: Vec<String>, exclude: Vec<String> },
    /// a run id, or None for all of them
    Undo(Option<String>),
    DriversCheck,
    DriversInstall,
    /// `look` is an index into LOOKS; None where install.ps1 has no such choice
    DesktopInstall { autostart: bool, look: Option<usize>, no_tasks: bool },
    /// the desktop's own "--look basic|simple|fancy" for scripts
    Look(usize),
    /// optimizer\browser.ps1: an index into BROWSERS
    Browser { install: usize, remove_edge: bool },
    DesktopRemove,
    Iso { iso: String, out: String, edition: usize, profile: usize, check: bool },
    Measure { out: String },
}

pub const LOOKS: [&str; 3] = ["basic", "simple", "fancy"];
pub const BROWSERS: [&str; 3] = ["Chrome", "Brave", "Firefox"];
pub const EDITIONS: [&str; 6] = ["Windows 11 Home", "Windows 11 Pro", "Windows 11 Home Single Language", "Windows 11 Education", "Windows 11 Home N", "Windows 11 Pro N"];

/// A full path on a local drive with the wanted ending and nothing odd in it.
pub fn good_path(p: &str, ending: &str) -> bool {
    let b = p.as_bytes();
    p.len() > 3 + ending.len()
        && p.len() < 250
        && b[0].is_ascii_alphabetic()
        && &b[1..3] == b":\\"
        && p.to_ascii_lowercase().ends_with(ending)
        && !p.chars().any(|c| c.is_control() || "\"<>|?*".contains(c))
        && !p[2..].contains(':')
}

fn profile_name(i: usize) -> Result<String, String> {
    PROFILES.get(i).map(|s| s.to_string()).ok_or_else(|| "bad profile".into())
}

impl Task {
    /// The script (inside the DaniOS folder) and its arguments. Fails on anything unexpected.
    pub fn command(&self) -> Result<(&'static str, Vec<String>), String> {
        const OPT: &str = "optimizer\\DaniOS.ps1";
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let apply = |profile: usize, include: &[String], exclude: &[String], last: &str| -> Result<Vec<String>, String> {
            let mut a = vec!["-Apply".to_string(), "-Profile".into(), profile_name(profile)?];
            for (flag, ids) in [("-Include", include), ("-Exclude", exclude)] {
                if let Some(bad) = ids.iter().find(|i| !good_id(i)) {
                    return Err(format!("bad tweak id: {bad:?}"));
                }
                if !ids.is_empty() {
                    a.push(flag.into());
                    a.push(ids.join(","));
                }
            }
            a.push(last.into());
            Ok(a)
        };
        Ok(match self {
            Task::List => (OPT, s(&["-List", "-Json"])),
            Task::Status => (OPT, s(&["-Status"])),
            Task::Preview { profile, include, exclude } => (OPT, apply(*profile, include, exclude, "-WhatIf")?),
            Task::Apply { profile, include, exclude } => (OPT, apply(*profile, include, exclude, "-Yes")?),
            Task::Undo(None) => (OPT, s(&["-Undo", "all", "-Yes"])),
            Task::Undo(Some(id)) if good_run(id) => (OPT, s(&["-Undo", id, "-Yes"])),
            Task::Undo(Some(id)) => return Err(format!("bad run id: {id:?}")),
            Task::DriversCheck => ("optimizer\\drivers.ps1", vec![]),
            Task::DriversInstall => ("optimizer\\drivers.ps1", s(&["-Install"])),
            Task::Look(_) => return Err("not a script".into()),
            Task::Browser { install, remove_edge } => {
                let mut a = s(&["-Install", BROWSERS.get(*install).ok_or("bad browser")?]);
                if *remove_edge {
                    a.push("-RemoveEdge".into());
                }
                ("optimizer\\browser.ps1", a)
            }
            Task::DesktopInstall { autostart, look, no_tasks } => {
                let mut a = vec![];
                if *autostart {
                    a.push("-Autostart".to_string());
                }
                if let Some(l) = look {
                    a.push("-Look".to_string());
                    a.push(LOOKS.get(*l).ok_or("bad look")?.to_string());
                }
                if *no_tasks {
                    a.push("-NoTasks".to_string());
                }
                ("install.ps1", a)
            }
            Task::DesktopRemove => ("uninstall.ps1", s(&["-KeepSettings"])),
            Task::Iso { iso, out, edition, profile, check } => {
                if !good_path(iso, ".iso") || !good_path(out, ".iso") {
                    return Err("bad ISO path".into());
                }
                let edition = EDITIONS.get(*edition).ok_or("bad edition")?;
                let mut a = s(&["-Iso", iso, "-Out", out, "-Edition", edition, "-Profile"]);
                a.push(profile_name(*profile)?);
                if *check {
                    a.push("-WhatIf".into());
                }
                ("iso\\build-iso.ps1", a)
            }
            Task::Measure { out } => {
                if !good_path(out, ".json") {
                    return Err("bad file path".into());
                }
                ("optimizer\\measure.ps1", s(&["-Out", out]))
            }
        })
    }

    pub fn needs_admin(&self) -> bool {
        matches!(self, Task::Apply { .. } | Task::Undo(_) | Task::DriversInstall | Task::Browser { .. } | Task::Iso { check: false, .. })
    }
}

/// A PowerShell single-quoted string. PowerShell also takes typographic quotes as quotes.
pub fn quote(s: &str) -> String {
    let mut out = String::from("'");
    for c in s.chars() {
        out.push(c);
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

pub struct Guard<'a> {
    /// folder of the unpacked DaniOS
    pub root: &'a str,
    /// where the protected folder is made; None = ProgramData
    pub base: Option<&'a str>,
    /// who may do what in it, and who must own it
    pub sddl: &'a str,
    pub owner: &'a str,
    /// who may read the progress log
    pub reader: &'a str,
    pub name: &'a str,
}
/// Administrators and SYSTEM everything, nobody else, nothing inherited.
pub const SDDL: &str = "O:BAG:BAD:P(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)";
/// The Users group: it gets read access to the log file only.
pub const USERS: &str = "S-1-5-32-545";

/// The code of the administrator side. It holds only single quotes, so it travels as one
/// argument in double quotes.
pub fn bootstrap(g: &Guard, script: &str, args: &[String], hashes: &[(&str, &str)]) -> Result<String, String> {
    if g.root.chars().any(|c| c.is_control() || c == '"') || g.root.is_empty() {
        return Err("bad folder".into());
    }
    if args.iter().any(|a| a.chars().any(|c| c.is_control() || c == '"') || a.ends_with('\\')) {
        return Err("bad argument".into());
    }
    let base = match g.base {
        Some(b) => quote(b),
        None => "[Environment]::GetFolderPath('CommonApplicationData')".into(),
    };
    let list = hashes.iter().map(|(f, h)| format!("{}={}", quote(f), quote(h))).collect::<Vec<_>>().join(";");
    let args = args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(",");
    let closed = ["optimizer\\tweaks", "dist"].iter().filter(|d| hashes.iter().any(|h| h.0.strip_prefix(*d).is_some_and(|r| r.starts_with('\\')))).map(|d| quote(d)).collect::<Vec<_>>().join(",");
    Ok(format!(
        "$ErrorActionPreference='Stop'
# the environment of an elevated program can be set by the user: everything that says where code is found is set anew
$sys=[Environment]::SystemDirectory
$win=[IO.Path]::GetDirectoryName($sys)
$pf=[Environment]::GetFolderPath('ProgramFiles')
$env:SystemRoot=$win
$env:windir=$win
$env:SystemDrive=$win.Substring(0,2)
$env:ComSpec=$sys+'\\cmd.exe'
$env:PATHEXT='.COM;.EXE;.BAT;.CMD'
$env:Path=$sys+';'+$win+';'+$sys+'\\Wbem;'+$PSHOME
$env:PSModulePath=$PSHOME+'\\Modules;'+$pf+'\\WindowsPowerShell\\Modules'
$env:ProgramFiles=$pf
$env:ProgramW6432=$pf
${{env:ProgramFiles(x86)}}=[Environment]::GetFolderPath('ProgramFilesX86')
$env:ProgramData=[Environment]::GetFolderPath('CommonApplicationData')
$env:ALLUSERSPROFILE=$env:ProgramData
foreach($n in @([Environment]::GetEnvironmentVariables().Keys)){{if($n -match '^(COR_|CORECLR_|COMPlus_|DOTNET_|DEVPATH|__PSLockdownPolicy|__COMPAT_LAYER)'){{[Environment]::SetEnvironmentVariable($n,$null)}}}}
$src={root}
$base={base}
$w=[IO.Path]::Combine($base,{name})
if([IO.Directory]::Exists($w) -or [IO.File]::Exists($w)){{exit {NOT_PROTECTED}}}
$acl=New-Object Security.AccessControl.DirectorySecurity
$acl.SetSecurityDescriptorSddlForm({sddl})
[void][IO.Directory]::CreateDirectory($w,$acl)
$got=[IO.Directory]::GetAccessControl($w)
if($got.GetOwner([Security.Principal.SecurityIdentifier]).Value -ne {owner} -or -not $got.AreAccessRulesProtected){{exit {NOT_PROTECTED}}}
$log=$w+'\\out.log'
[IO.File]::WriteAllBytes($log,(New-Object byte[] 0))
$fa=[IO.File]::GetAccessControl($log)
$fa.AddAccessRule((New-Object Security.AccessControl.FileSystemAccessRule((New-Object Security.Principal.SecurityIdentifier({reader})),'Read','Allow')))
[IO.File]::SetAccessControl($log,$fa)
$out=New-Object IO.StreamWriter((New-Object IO.FileStream($log,'Open','Write','Read')),(New-Object Text.UTF8Encoding($false)))
$out.AutoFlush=$true
$code=1
try {{
$env:TEMP=$w+'\\tmp'
$env:TMP=$env:TEMP
[void][IO.Directory]::CreateDirectory($env:TEMP)
$sha=[Security.Cryptography.SHA256]::Create()
$copy=$w+'\\files'
function NoLink($top,$rel){{
  $p=$top
  foreach($part in @('')+$rel.Split('\\')){{
    if($part){{$p=[IO.Path]::Combine($p,$part)}}
    if(([IO.File]::Exists($p) -or [IO.Directory]::Exists($p)) -and ([IO.File]::GetAttributes($p) -band [IO.FileAttributes]::ReparsePoint)){{$out.WriteLine('Link refused: '+$p);$script:code={CHANGED};throw 'changed'}}
  }}
}}
$want=@{{{list}}}
# folders that must hold nothing that is not on the list
$todo=New-Object Collections.Stack
foreach($d in @({closed})){{$todo.Push($d)}}
while($todo.Count){{
  $d=$todo.Pop()
  NoLink $src $d
  $full=[IO.Path]::Combine($src,$d)
  if(-not [IO.Directory]::Exists($full)){{continue}}
  foreach($e in [IO.Directory]::GetFileSystemEntries($full)){{
    $rel=$d+'\\'+[IO.Path]::GetFileName($e)
    NoLink $src $rel
    if([IO.Directory]::Exists($e)){{$todo.Push($rel)}} elseif(-not $want.ContainsKey($rel) -and $rel -ne 'dist\\DaniOS.exe'){{$out.WriteLine('Extra file: '+$rel);$code={CHANGED};throw 'changed'}}
  }}
}}
foreach($rel in $want.Keys){{
  NoLink $src $rel
  $from=[IO.Path]::Combine($src,$rel)
  if(-not [IO.File]::Exists($from)){{$out.WriteLine('Missing file: '+$rel);$code={CHANGED};throw 'changed'}}
  $bytes=[IO.File]::ReadAllBytes($from)
  if(([BitConverter]::ToString($sha.ComputeHash($bytes)) -replace '-','') -ne $want[$rel]){{$out.WriteLine('Changed file: '+$rel);$code={CHANGED};throw 'changed'}}
  NoLink $copy $rel
  $to=[IO.Path]::Combine($copy,$rel)
  [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($to))
  [IO.File]::WriteAllBytes($to,$bytes)
}}
$run={script}
if(-not $want.ContainsKey($run)){{$code={CHANGED};throw 'unknown script'}}
[Console]::OutputEncoding=New-Object Text.UTF8Encoding($false)
$a=@({args})
$ErrorActionPreference='Continue'
& ($PSHOME+'\\powershell.exe') -NoProfile -NonInteractive -ExecutionPolicy Bypass -File ([IO.Path]::Combine($copy,$run)) @a 2>&1 | ForEach-Object {{ $out.WriteLine([string]$_) }}
$code=$LASTEXITCODE
}} catch {{ if($code -ne {CHANGED}){{$out.WriteLine('Error: '+$_.Exception.Message)}} }}
finally {{
  $out.Close()
  foreach($d in 'files','tmp'){{if([IO.Directory]::Exists($w+'\\'+$d)){{try{{[IO.Directory]::Delete($w+'\\'+$d,$true)}}catch{{}}}}}}
}}
exit $code",
        root = quote(g.root),
        name = quote(g.name),
        sddl = quote(g.sddl),
        owner = quote(g.owner),
        reader = quote(g.reader),
        script = quote(script),
    ))
}

/// The command line for Windows PowerShell. `code` has no double quotes and does not end in a backslash.
pub fn parameters(code: &str) -> Result<String, String> {
    if code.contains('"') || code.ends_with('\\') {
        return Err("bad code".into());
    }
    let p = format!("-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -Command \"{code}\"");
    if p.encode_utf16().count() > 30000 {
        return Err("command too long".into());
    }
    Ok(p)
}

#[derive(Debug, Clone, PartialEq)]
pub enum End {
    Code(i32),
    /// the user said No to Windows
    Declined,
    Error(String),
}

fn random_name() -> Result<String, String> {
    let mut b = [0u8; 16];
    unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().map_err(|e| e.message())?;
    Ok(format!("DaniOS-launch-{}", b.iter().map(|x| format!("{x:02x}")).collect::<String>()))
}

/// The files the administrator side copies: every script, and for an ISO the built programs too.
pub fn wanted(script: &str) -> Vec<(&'static str, &'static str)> {
    let mut v = SCRIPTS.to_vec();
    if script.starts_with("iso\\") {
        v.extend_from_slice(DIST);
    }
    v
}

/// A launcher built without dist\ cannot check the desktop programs, so it must not put them on an ISO.
pub fn iso_blocked(root: &Path) -> bool {
    DIST.is_empty() && root.join("dist\\DaniMixer.exe").is_file()
}

/// Runs a task and calls `show` with all the output so far whenever there is more. Blocks.
pub fn run(root: &Path, task: &Task, hwnd: isize, show: &mut dyn FnMut(&str)) -> End {
    let mode = mode();
    if mode == Mode::Blocked {
        return End::Error(crate::words::t(crate::words::START_NORMALLY).to_string());
    }
    // the desktop's own programs are per user and are never started with administrator rights
    if mode == Mode::AllProtected && matches!(task, Task::Look(_) | Task::DesktopInstall { .. } | Task::DesktopRemove) {
        return End::Error(crate::words::t(crate::words::ELEVATED_ALWAYS).to_string());
    }
    if let Task::Look(look) = task {
        let Some(name) = LOOKS.get(*look) else { return End::Error("bad look".into()) };
        let exe = crate::sys::desktop_dir().join("DaniMixer.exe");
        return match Command::new(exe).args(["--look", name]).status() {
            Ok(s) => End::Code(s.code().unwrap_or(1)),
            Err(e) => End::Error(e.to_string()),
        };
    }
    if matches!(task, Task::Iso { check: false, .. }) && iso_blocked(root) {
        return End::Error(crate::words::t(crate::words::ISO_DEV).to_string());
    }
    let (script, args) = match task.command() {
        Ok(c) => c,
        Err(e) => return End::Error(e),
    };
    if task.needs_admin() || mode == Mode::AllProtected {
        elevated(root, script, &args, hwnd, show)
    } else {
        normal(root, script, &args, show)
    }
}

fn normal(root: &Path, script: &str, args: &[String], show: &mut dyn FnMut(&str)) -> End {
    let child = Command::new(powershell())
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(root.join(script))
        .args(args)
        .current_dir(system32())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(NO_WINDOW)
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return End::Error(e.to_string()),
    };
    // A program the script starts may keep the pipe open, so the end of the script is what counts.
    // (what was written, pipes that ended)
    let text = Arc::new(Mutex::new((Vec::<u8>::new(), 0)));
    let pipes: [Option<Box<dyn Read + Send>>; 2] = [child.stdout.take().map(|p| Box::new(p) as _), child.stderr.take().map(|p| Box::new(p) as _)];
    for mut pipe in pipes.into_iter().flatten() {
        let into = text.clone();
        std::thread::spawn(move || {
            let mut b = [0u8; 4096];
            while let Ok(n) = pipe.read(&mut b) {
                if n == 0 {
                    break;
                }
                into.lock().unwrap_or_else(|e| e.into_inner()).0.extend_from_slice(&b[..n]);
            }
            into.lock().unwrap_or_else(|e| e.into_inner()).1 += 1;
        });
    }
    let mut shown = 0;
    let mut exit = None;
    let mut after = 0;
    loop {
        if exit.is_none() {
            exit = child.try_wait().ok().flatten().map(|s| s.code().unwrap_or(1));
        }
        let (now, closed) = {
            let t = text.lock().unwrap_or_else(|e| e.into_inner());
            ((t.0.len() > shown).then(|| (String::from_utf8_lossy(&t.0).into_owned(), t.0.len())), t.1 == 2)
        };
        if let Some((s, n)) = now {
            shown = n;
            show(&s);
        }
        if let Some(code) = exit {
            after += 1;
            if closed || after > 20 {
                return End::Code(code);
            }
        }
        std::thread::sleep(Duration::from_millis(if exit.is_some() { 50 } else { 150 }));
    }
}

fn elevated(root: &Path, script: &str, args: &[String], hwnd: isize, show: &mut dyn FnMut(&str)) -> End {
    let made = (|| -> Result<(String, PathBuf), String> {
        let name = random_name()?;
        let guard = Guard { root: root.to_str().ok_or("bad folder")?, base: None, sddl: SDDL, owner: "S-1-5-32-544", reader: USERS, name: &name };
        let code = bootstrap(&guard, script, args, &wanted(script))?;
        let data = std::env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".into());
        Ok((parameters(&code)?, Path::new(&data).join(name).join("out.log")))
    })();
    let (params, log) = match made {
        Ok(m) => m,
        Err(e) => return End::Error(e),
    };
    let file = HSTRING::from(powershell().as_os_str());
    let dir = HSTRING::from(system32().as_os_str());
    let params = HSTRING::from(params);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        hwnd: HWND(hwnd as _),
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        lpDirectory: PCWSTR(dir.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // checked last, right before the elevated PowerShell starts
    if let Some(name) = planted_variable() {
        return End::Error(format!("{} {name}", crate::words::t(crate::words::VARIABLE_REFUSED)));
    }
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut info) {
            let last = GetLastError();
            return if last == ERROR_CANCELLED || e.code() == ERROR_CANCELLED.to_hresult() { End::Declined } else { End::Error(e.message()) };
        }
        // the permission window took the keyboard away and the hidden PowerShell never gives it back
        let _ = SetForegroundWindow(HWND(hwnd as _));
        let mut shown = 0;
        loop {
            let done = WaitForSingleObject(info.hProcess, 400) == WAIT_OBJECT_0;
            if let Ok(b) = std::fs::read(&log) {
                if b.len() > shown {
                    shown = b.len();
                    show(&String::from_utf8_lossy(&b));
                }
            }
            if done {
                break;
            }
        }
        let mut code = 1u32;
        let got = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        match got {
            Ok(()) if code as i32 == NOT_PROTECTED => End::Error("could not make a protected folder".into()),
            Ok(()) => End::Code(code as i32),
            Err(e) => End::Error(e.message()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn unreadable_settings_are_an_error() {
        let mut v = vec![];
        assert!(user_names("No such key of DaniOS", &mut v, true).is_ok() && v.is_empty());
        assert!(user_names("Environment", &mut v, false).is_ok());
        // a key name longer than Windows allows cannot be opened, and that is not "missing"
        assert!(user_names(&"x".repeat(300), &mut v, false).is_err());
    }

    #[test]
    fn who_started_the_launcher() {
        assert_eq!(classify(1, false), Mode::Normal);
        assert_eq!(classify(3, false), Mode::Normal);
        assert_eq!(classify(2, true), Mode::Blocked);
        assert_eq!(classify(1, true), Mode::AllProtected);
    }

    #[test]
    fn dangerous_variables_block() {
        for n in ["COR_ENABLE_PROFILING", "cor_profiler", "COR_PROFILER_PATH", "Cor_Profiler_Path_64", "CORECLR_ENABLE_PROFILING", "CORECLR_PROFILER_PATH", "DOTNET_STARTUP_HOOKS", "APPDOMAIN_MANAGER_ASM", "appdomain_manager_type", "DEVPATH", "COMPlus_Version", "complus_InstallRoot", "COMPlus_DefaultVersion"] {
            assert!(dangerous_variable(n), "{n}");
        }
    }

    #[test]
    fn harmless_variables_do_not_block() {
        for n in ["DOTNET_CLI_TELEMETRY_OPTOUT", "DOTNET_ROOT", "DOTNET_SKIP_FIRST_TIME_EXPERIENCE", "DOTNET_NOLOGO", "CORECLR_SOMETHING", "COMPlus_gcServer", "PATH", "TEMP", "CORPNET", "MY_DEVPATH", "APPDATA"] {
            assert!(!dangerous_variable(n), "{n}");
        }
    }

    #[test]
    fn arguments() {
        let a = Task::Apply { profile: 1, include: v(&["app-bing-news", "app-copilot"]), exclude: v(&["x-1"]) };
        assert_eq!(a.command().unwrap(), ("optimizer\\DaniOS.ps1", v(&["-Apply", "-Profile", "Gaming", "-Include", "app-bing-news,app-copilot", "-Exclude", "x-1", "-Yes"])));
        let p = Task::Preview { profile: 0, include: vec![], exclude: vec![] };
        assert_eq!(p.command().unwrap().1, v(&["-Apply", "-Profile", "Safe", "-WhatIf"]));
        assert!(!p.needs_admin() && a.needs_admin() && !Task::DesktopInstall { autostart: true, look: None, no_tasks: false }.needs_admin() && !Task::DesktopRemove.needs_admin());
        let d = Task::DesktopInstall { autostart: false, look: Some(1), no_tasks: true };
        assert_eq!(d.command().unwrap().1, v(&["-Look", "simple", "-NoTasks"]));
        let b = Task::Browser { install: 2, remove_edge: true };
        assert!(b.needs_admin());
        assert_eq!(b.command().unwrap(), ("optimizer\\browser.ps1", v(&["-Install", "Firefox", "-RemoveEdge"])));
        assert!(Task::Browser { install: 3, remove_edge: false }.command().is_err());
        assert_eq!(Task::Undo(None).command().unwrap().1, v(&["-Undo", "all", "-Yes"]));
        assert_eq!(Task::Undo(Some("20261231-101500".into())).command().unwrap().1[1], "20261231-101500");
    }

    #[test]
    fn nothing_odd_gets_into_a_command() {
        for bad in ["a b", "a\"; calc", "-Yes", "$(calc)", "a,b", ""] {
            assert!(Task::Apply { profile: 0, include: v(&[bad]), exclude: vec![] }.command().is_err(), "{bad}");
            assert!(Task::Apply { profile: 0, include: vec![], exclude: v(&[bad]) }.command().is_err(), "{bad}");
        }
        assert!(Task::Apply { profile: 4, include: vec![], exclude: vec![] }.command().is_err());
        assert!(Task::Undo(Some("all -Yes; calc".into())).command().is_err());
        let iso = |i: &str, o: &str, e: usize| Task::Iso { iso: i.into(), out: o.into(), edition: e, profile: 0, check: false }.command();
        assert!(iso("D:\\Win 11.iso", "D:\\o'k $x.iso", 1).is_ok());
        for bad in ["Win.iso", "\\\\server\\a.iso", "D:\\a.iso\" -x", "D:\\a.txt", "D:\\a\n.iso", "D:\\a:b.iso", "-Out"] {
            assert!(iso(bad, "D:\\b.iso", 1).is_err(), "{bad:?}");
            assert!(iso("D:\\b.iso", bad, 1).is_err(), "{bad:?}");
        }
        assert!(iso("D:\\a.iso", "D:\\b.iso", 99).is_err());
        assert!(parameters("say \"x\"").is_err());
        assert_eq!(quote("a'b\u{2019}c"), "'a''b\u{2019}\u{2019}c'");
    }

    #[test]
    fn the_real_commands_fit_and_hashes_cover_the_scripts() {
        for need in ["optimizer\\DaniOS.ps1", "optimizer\\forbidden.json", "optimizer\\drivers.ps1", "iso\\build-iso.ps1", "iso\\lib.ps1", "optimizer\\browser.ps1", "iso\\unattend.template.xml"] {
            assert!(SCRIPTS.iter().any(|s| s.0 == need), "{need}");
        }
        assert!(SCRIPTS.iter().filter(|s| s.0.starts_with("optimizer\\tweaks\\")).count() >= 7);
        let ids: Vec<String> = (0..80).map(|i| format!("a-rather-long-tweak-id-{i}")).collect();
        let g = Guard { root: "C:\\Users\\someone with a long name\\Downloads\\DaniOS-v1.0.0", base: None, sddl: SDDL, owner: "S-1-5-32-544", reader: USERS, name: "DaniOS-launch-0" };
        let a = Task::Apply { profile: 0, include: ids, exclude: vec![] }.command().unwrap();
        parameters(&bootstrap(&g, a.0, &a.1, &wanted(a.0)).unwrap()).unwrap();
        let mut many = SCRIPTS.to_vec();
        many.extend((0..60).map(|_| ("dist\\back-to-normal\\a-long-file-name.ps1", "0000000000000000000000000000000000000000000000000000000000000000")));
        parameters(&bootstrap(&g, "iso\\build-iso.ps1", &a.1, &many).unwrap()).unwrap();
    }

    fn ps(code: &str) -> String {
        let o = Command::new(powershell())
            // started from PowerShell 7 (as on GitHub), 5.1 would look for its commands in the modules of 7
            .env_remove("PSModulePath").args(["-NoProfile", "-NonInteractive", "-Command", code]).output().unwrap();
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    }

    /// A made-up DaniOS folder with awkward characters in its path, and the administrator side run
    /// on it with the rights of this user, in a temporary place.
    struct Fake {
        tmp: PathBuf,
        root: PathBuf,
        me: String,
        list: Vec<(&'static str, String)>,
    }
    /// Prints its arguments and every file that was copied next to it.
    const SCRIPT: &str = "param([string]$Iso,[string]$Edition)\r\nWrite-Host \"iso=$Iso\"\r\nWrite-Host \"edition=$Edition\"\r\nGet-ChildItem -LiteralPath (Split-Path -Parent $PSScriptRoot) -Recurse -File | ForEach-Object { Write-Host \"has $($_.Name)\" }\r\nGet-ChildItem Env: | ForEach-Object { Write-Host \"env $($_.Name)=$($_.Value)\" }\r\nexit 7\r\n";

    impl Fake {
        fn new() -> Fake {
            let tmp = std::env::temp_dir().join(random_name().unwrap());
            let root = tmp.join("it's a \u{2019}folder\u{2019} $x & (1)");
            std::fs::create_dir_all(root.join("iso")).unwrap();
            std::fs::create_dir_all(root.join("dist")).unwrap();
            std::fs::write(root.join("iso\\build-iso.ps1"), SCRIPT).unwrap();
            std::fs::write(root.join("dist\\a.bin"), [0u8, 1, 2, 255]).unwrap();
            let list = ["iso\\build-iso.ps1", "dist\\a.bin"].map(|f| (f, ps(&format!("(Get-FileHash -LiteralPath {}).Hash", quote(root.join(f).to_str().unwrap()))).to_lowercase())).to_vec();
            let me = ps("[Security.Principal.WindowsIdentity]::GetCurrent().User.Value");
            Fake { tmp, root, me, list }
        }
        fn go(&self, name: &str) -> (i32, String) {
            let sddl = format!("O:{0}D:P(A;OICI;FA;;;{0})", self.me);
            let g = Guard { root: self.root.to_str().unwrap(), base: Some(self.tmp.to_str().unwrap()), sddl: &sddl, owner: &self.me, reader: USERS, name };
            let list: Vec<(&str, &str)> = self.list.iter().map(|x| (x.0, x.1.as_str())).collect();
            let code = bootstrap(&g, "iso\\build-iso.ps1", &v(&["-Iso", "D:\\My ISOs\\w'11 $(x) ;&.iso", "-Edition", "Windows 11 Pro"]), &list).unwrap();
            let mut c = Command::new(powershell());
            for n in ["PATH", "TEMP", "TMP", "PSModulePath", "ProgramFiles", "ProgramData", "PATHEXT", "COMPlus_Planted", "DOTNET_PLANTED"] {
                c.env(n, "C:\\planted-by-a-user");
            }
            let status = c.raw_arg(parameters(&code).unwrap()).creation_flags(NO_WINDOW).output().unwrap();
            let log = std::fs::read_to_string(self.tmp.join(name).join("out.log")).unwrap_or_else(|_| String::from_utf8_lossy(&status.stderr).into_owned());
            (status.status.code().unwrap(), log)
        }
        fn refused(&self, name: &str, why: &str) {
            let (code, log) = self.go(name);
            assert_eq!(code, CHANGED, "{name}: {log}");
            assert!(log.contains(why) && !log.contains("iso="), "{name}: {log}");
            assert!(!self.tmp.join(name).join("files").exists(), "{name}");
        }
    }
    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.tmp);
        }
    }

    #[test]
    fn bootstrap_runs_the_copy_and_protects_it() {
        let f = Fake::new();
        let (code, log) = f.go("good");
        assert_eq!(code, 7, "{log}");
        assert!(log.contains("iso=D:\\My ISOs\\w'11 $(x) ;&.iso"), "{log}");
        assert!(log.contains("edition=Windows 11 Pro"), "{log}");
        assert!(log.contains("has build-iso.ps1") && log.contains("has a.bin"), "{log}");
        assert!(!log.contains("planted-by-a-user"), "{log}");
        assert!(!f.tmp.join("good\\files").exists() && !f.tmp.join("good\\tmp").exists());
        // users may read the log, and nothing else of the folder
        let may = |p: PathBuf| ps(&format!("(Get-Acl -LiteralPath {}).Access | ForEach-Object {{ $_.IdentityReference.Translate([Security.Principal.SecurityIdentifier]).Value }}", quote(p.to_str().unwrap())));
        assert!(!may(f.tmp.join("good")).contains(USERS));
        assert!(may(f.tmp.join("good\\out.log")).contains(USERS));
        // the folder is already there
        assert_eq!(f.go("good").0, NOT_PROTECTED);
    }

    #[test]
    fn bootstrap_copies_only_the_list() {
        let f = Fake::new();
        // a file outside the closed folders is left where it is
        std::fs::write(f.root.join("iso\\extra.ps1"), "planted").unwrap();
        // the launcher itself may sit in dist
        std::fs::write(f.root.join("dist\\DaniOS.exe"), "me").unwrap();
        let (code, log) = f.go("extra");
        assert_eq!(code, 7, "{log}");
        assert!(!log.contains("extra.") && !log.contains("has DaniOS.exe"), "{log}");
        std::fs::remove_file(f.root.join("dist\\a.bin")).unwrap();
        f.refused("missing", "Missing file");
    }

    #[test]
    fn bootstrap_refuses_extra_files() {
        let f = Fake::new();
        std::fs::create_dir_all(f.root.join("dist\\sub")).unwrap();
        std::fs::write(f.root.join("dist\\sub\\planted.exe"), "x").unwrap();
        f.refused("planted", "Extra file: dist\\sub\\planted.exe");
    }

    #[test]
    fn bootstrap_refuses_changed_files() {
        let f = Fake::new();
        std::fs::write(f.root.join("dist\\a.bin"), [9u8]).unwrap();
        f.refused("data", "Changed file: dist\\a.bin");
        std::fs::write(f.root.join("dist\\a.bin"), [0u8, 1, 2, 255]).unwrap();
        std::fs::write(f.root.join("iso\\build-iso.ps1"), format!("{SCRIPT}# changed")).unwrap();
        f.refused("script", "Changed file: iso\\build-iso.ps1");
    }

    /// The same files behind a junction: right bytes, still refused.
    #[test]
    fn bootstrap_refuses_links() {
        let f = Fake::new();
        std::fs::rename(f.root.join("dist"), f.tmp.join("elsewhere")).unwrap();
        ps(&format!("New-Item -ItemType Junction -Path {} -Target {} | Out-Null", quote(f.root.join("dist").to_str().unwrap()), quote(f.tmp.join("elsewhere").to_str().unwrap())));
        assert!(f.root.join("dist\\a.bin").is_file(), "no junction");
        f.refused("junction", "Link refused");
    }
}
