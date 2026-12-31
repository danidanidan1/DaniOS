//! The state of the window and what every button does.
use crate::data::{self, Json, Preview, Run, Tweak, PROFILES};
use crate::run::{self, End, Task};
use crate::sys::{self, Desk, Pc};
use crate::words::{self, t};
use std::path::PathBuf;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL, WM_APP, WM_CLOSE};

pub const MESSAGE: u32 = WM_APP + 1;
/// The only web pages the launcher opens (the same as in drivers.ps1).
pub const LINKS: [(&str, &str); 3] = [("NVIDIA", "https://www.nvidia.com/drivers"), ("AMD", "https://www.amd.com/support"), ("Intel", "https://www.intel.com/content/www/us/en/support/detect.html")];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Home,
    Optimize,
    Desktop,
    Drivers,
    Iso,
    Undo,
}
pub const PAGES: [Page; 6] = [Page::Home, Page::Optimize, Page::Desktop, Page::Drivers, Page::Iso, Page::Undo];

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Go(Page),
    Lang,
    Profile(usize),
    Toggle(usize),
    Search,
    ClearSearch,
    Preview,
    AskApply,
    AskUndo(Option<String>),
    AskRemove,
    AskDrivers,
    AskIso,
    Yes,
    Close,
    Protection,
    Look(usize),
    TaskManager,
    Browser(usize),
    RemoveEdge,
    AskBrowser,
    Autostart,
    Install,
    DriversCheck,
    Link(usize),
    PickIso,
    PickOut,
    Edition(usize),
    IsoProfile(usize),
    IsoCheck,
    Measure(bool),
    Quit,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Job {
    List,
    Status,
    Preview,
    Drivers,
    Measure,
    /// the one with the progress window
    Main,
    /// -Status after Apply
    Check,
    /// a quiet change of the installed desktop
    Desktop,
}

pub struct Message {
    pub job: Job,
    pub text: String,
    pub end: Option<End>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    Apply,
    /// a run id, or everything
    Undo(Option<String>),
    Remove,
    Drivers,
    Iso,
    Browser,
}

/// What Apply found afterwards.
#[derive(Clone, PartialEq, Debug)]
pub enum Checked {
    Waiting,
    Nothing,
    /// run id, changes in place, changes saved, of them Windows features
    Run(String, usize, usize, usize),
}

pub struct Progress {
    pub title: &'static str,
    pub text: String,
    pub end: Option<End>,
    /// still to run after this one
    pub then: Vec<Task>,
    pub checked: Option<Checked>,
    pub task: Task,
    pub problems: bool,
}

pub enum Overlay {
    Ask(Ask),
    Preview(Preview),
    Progress(Progress),
}

pub struct App {
    pub root: Option<PathBuf>,
    pub hwnd: isize,
    /// false in the test mode: nothing is started
    pub live: bool,
    /// started "as administrator": only says so, runs nothing
    pub blocked: bool,
    pub page: Page,
    pub scroll: [f32; 6],
    pub over: f32,
    pub overlay: Option<Overlay>,
    pub overlay_scroll: f32,
    pub overlay_over: f32,
    /// keep the newest line of the progress in view
    pub follow: bool,
    pub focus: Option<Act>,
    pub hover: Option<Act>,
    pub pc: Pc,
    pub desk: Desk,
    pub restore: Option<bool>,
    pub tweaks: Option<Vec<Tweak>>,
    pub list_error: Option<String>,
    pub on: Vec<bool>,
    pub profile: usize,
    pub search: String,
    pub runs: Option<Vec<Run>>,
    /// ids of the runs that were there before Apply
    before_apply: Vec<String>,
    applied_features: usize,
    pub previewing: bool,
    pub drivers: Option<String>,
    pub drivers_busy: bool,
    /// index into run::LOOKS
    pub look: usize,
    pub tasks: bool,
    pub browser: usize,
    pub remove_edge: bool,
    pub autostart: bool,
    pub iso: String,
    pub out: String,
    pub edition: usize,
    pub iso_profile: usize,
    pub measuring: bool,
    pub measured: [Option<Json>; 2],
}

fn measure_file(after: bool) -> PathBuf {
    sys::own_dir().join(if after { "after.json" } else { "before.json" })
}

impl App {
    pub fn new(hwnd: isize, root: Option<PathBuf>, live: bool) -> App {
        App {
            root,
            hwnd,
            live,
            blocked: false,
            page: Page::Home,
            scroll: [0.0; 6],
            over: 0.0,
            overlay: None,
            overlay_scroll: 0.0,
            overlay_over: 0.0,
            follow: false,
            focus: None,
            hover: None,
            pc: Pc::default(),
            desk: Desk::default(),
            restore: None,
            tweaks: None,
            list_error: None,
            on: vec![],
            profile: 0,
            search: String::new(),
            runs: None,
            before_apply: vec![],
            applied_features: 0,
            previewing: false,
            drivers: None,
            drivers_busy: false,
            look: 2,
            tasks: true,
            browser: 0,
            remove_edge: false,
            autostart: true,
            iso: String::new(),
            out: String::new(),
            edition: 0,
            iso_profile: 0,
            measuring: false,
            measured: [None, None],
        }
    }

    /// First reading of everything.
    pub fn start(&mut self) {
        self.refresh();
        if self.desk.installed {
            self.look = self.desk.look_now;
            self.tasks = self.desk.tasks_now;
        }
        for (i, after) in [false, true].into_iter().enumerate() {
            self.measured[i] = std::fs::read_to_string(measure_file(after)).ok().and_then(|s| Json::parse(&s));
        }
        self.job(Job::List, Task::List);
        self.job(Job::Status, Task::Status);
    }

    /// The quick facts, read again when the window comes to the front.
    pub fn refresh(&mut self) {
        self.pc = sys::pc();
        self.desk = sys::desk(self.root.as_deref());
        self.restore = sys::restore_points();
        if self.desk.installed {
            self.autostart = self.desk.autostart;
        }
    }

    pub fn set_tweaks(&mut self, t: Vec<Tweak>) {
        self.on = t.iter().map(|x| x.profiles[self.profile]).collect();
        self.tweaks = Some(t);
    }

    fn job(&mut self, job: Job, task: Task) {
        if !self.live {
            return;
        }
        let Some(root) = self.root.clone() else { return };
        let hwnd = self.hwnd;
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            let post = |m: Message| unsafe {
                let p = Box::into_raw(Box::new(m));
                if PostMessageW(HWND(hwnd as _), MESSAGE, WPARAM(0), LPARAM(p as isize)).is_err() {
                    drop(Box::from_raw(p));
                }
            };
            let mut last = String::new();
            let end = run::run(&root, &task, hwnd, &mut |s| {
                last = s.to_string();
                post(Message { job, text: s.to_string(), end: None });
            });
            post(Message { job, text: last, end: Some(end) });
        });
    }

    fn progress(&mut self, title: &'static str, task: Task, then: Vec<Task>) {
        self.overlay = Some(Overlay::Progress(Progress { title, text: String::new(), end: None, then, checked: None, task: task.clone(), problems: false }));
        self.overlay_scroll = 0.0;
        self.follow = true;
        self.focus = None;
        self.job(Job::Main, task);
    }

    pub fn receive(&mut self, m: Message) {
        match m.job {
            Job::List => {
                if let Some(end) = m.end {
                    match data::tweaks(&m.text) {
                        Some(t) => self.set_tweaks(t),
                        None => {
                            self.list_error = Some(match end {
                                End::Error(e) => e,
                                _ => m.text,
                            })
                        }
                    }
                }
            }
            Job::Status => {
                if let Some(End::Code(0)) = m.end {
                    self.runs = Some(data::status(&m.text));
                } else if m.end.is_some() {
                    self.runs = Some(vec![]);
                }
            }
            Job::Preview => {
                if let Some(end) = m.end {
                    self.previewing = false;
                    let p = data::whatif(&m.text);
                    self.overlay_scroll = 0.0;
                    self.focus = Some(Act::Close);
                    if p.complete {
                        self.overlay = Some(Overlay::Preview(p));
                    } else {
                        self.overlay = Some(Overlay::Progress(Progress { title: t(words::PREVIEW), text: m.text, end: Some(end), then: vec![], checked: None, task: Task::Status, problems: true }));
                    }
                }
            }
            Job::Drivers => {
                if !m.text.is_empty() {
                    self.drivers = Some(m.text);
                }
                if let Some(end) = m.end {
                    self.drivers_busy = false;
                    if let End::Error(e) = end {
                        self.drivers = Some(format!("{}: {e}", t(words::START_FAILED)));
                    }
                }
            }
            Job::Measure => {
                if m.end.is_some() {
                    self.measuring = false;
                    for (i, after) in [false, true].into_iter().enumerate() {
                        self.measured[i] = std::fs::read_to_string(measure_file(after)).ok().and_then(|s| Json::parse(&s));
                    }
                }
            }
            Job::Check => {
                if m.end.is_some() {
                    let runs = data::status(&m.text);
                    let found = runs.iter().rev().find(|r| !self.before_apply.contains(&r.id)).map(|r| Checked::Run(r.id.clone(), r.in_place, r.open(), self.applied_features)).unwrap_or(Checked::Nothing);
                    self.runs = Some(runs);
                    if let Some(Overlay::Progress(p)) = &mut self.overlay {
                        p.checked = Some(found);
                        self.follow = true;
                    }
                }
            }
            Job::Main => self.main_job(m),
            Job::Desktop => {
                if m.end.is_some() {
                    self.desk = sys::desk(self.root.as_deref());
                }
            }
        }
    }

    fn main_job(&mut self, m: Message) {
        let Some(Overlay::Progress(p)) = &mut self.overlay else { return };
        if !m.text.is_empty() {
            // an earlier step of the same chain stays above
            let kept = p.text.find('\u{c}').map(|i| p.text[..=i].to_string()).unwrap_or_default();
            p.text = kept + &m.text;
        }
        let Some(end) = m.end else { return };
        let ran = matches!(end, End::Code(_));
        if !matches!(end, End::Code(0)) {
            p.problems = true;
        }
        if ran && !p.then.is_empty() {
            let next = p.then.remove(0);
            p.task = next.clone();
            p.text.push_str("\n\u{c}");
            self.job(Job::Main, next);
            return;
        }
        p.end = Some(end);
        let applied = ran && matches!(p.task, Task::Apply { .. });
        if applied {
            p.checked = Some(Checked::Waiting);
        }
        self.focus = Some(Act::Close);
        self.follow = true;
        self.refresh();
        if applied {
            self.job(Job::Check, Task::Status);
        } else {
            self.job(Job::Status, Task::Status);
        }
    }

    pub fn busy(&self) -> bool {
        matches!(&self.overlay, Some(Overlay::Progress(p)) if p.end.is_none())
    }

    pub fn selected(&self) -> impl Iterator<Item = &Tweak> {
        self.tweaks.iter().flatten().zip(&self.on).filter(|x| *x.1).map(|x| x.0)
    }

    /// The switches as differences from the profile.
    fn include_exclude(&self) -> (Vec<String>, Vec<String>) {
        let (mut inc, mut exc) = (vec![], vec![]);
        for (x, on) in self.tweaks.iter().flatten().zip(&self.on) {
            match (x.profiles[self.profile], *on) {
                (false, true) => inc.push(x.id.clone()),
                (true, false) => exc.push(x.id.clone()),
                _ => {}
            }
        }
        (inc, exc)
    }

    pub fn shown(&self, x: &Tweak) -> bool {
        let q = plain(&self.search);
        q.is_empty() || [x.title.as_str(), x.title(), x.why(), x.breaks(), x.id.as_str()].iter().any(|s| plain(s).contains(&q))
    }

    pub fn open_changes(&self) -> usize {
        self.runs.iter().flatten().map(|r| r.open()).sum()
    }

    fn ask(&mut self, a: Ask) {
        self.overlay = Some(Overlay::Ask(a));
        self.overlay_scroll = 0.0;
        // the harmless button is the one Enter would press
        self.focus = Some(Act::Close);
    }

    fn yes(&mut self, a: Ask) {
        match a {
            Ask::Apply => {
                let (include, exclude) = self.include_exclude();
                self.before_apply = self.runs.iter().flatten().map(|r| r.id.clone()).collect();
                self.applied_features = self.selected().map(|x| x.features).sum();
                self.progress(t(words::APPLY), Task::Apply { profile: self.profile, include, exclude }, vec![]);
            }
            Ask::Undo(id) => {
                let everything = id.is_none();
                let mut tasks = vec![];
                if !everything || self.open_changes() > 0 {
                    tasks.push(Task::Undo(id));
                }
                if everything && self.desk.installed && !self.desk.elevated {
                    tasks.push(Task::DesktopRemove);
                }
                if !tasks.is_empty() {
                    let first = tasks.remove(0);
                    self.progress(t(words::UNDO), first, tasks);
                }
            }
            Ask::Remove => self.progress(t(words::REMOVE), Task::DesktopRemove, vec![]),
            Ask::Browser => self.progress(t(words::BROWSER), Task::Browser { install: self.browser, remove_edge: self.remove_edge }, vec![]),
            Ask::Drivers => self.progress(t(words::DRV_INSTALL), Task::DriversInstall, vec![]),
            Ask::Iso => {
                let task = self.iso_task(false);
                self.progress(t(words::ISO_BUILD), task, vec![]);
            }
        }
    }

    fn iso_task(&self, check: bool) -> Task {
        Task::Iso { iso: self.iso.clone(), out: self.out.clone(), edition: self.edition, profile: self.iso_profile, check }
    }
    pub fn iso_blocked(&self) -> bool {
        self.root.as_deref().is_some_and(run::iso_blocked)
    }
    pub fn iso_ready(&self) -> bool {
        self.iso_task(true).command().is_ok() && !self.iso.eq_ignore_ascii_case(&self.out)
    }

    pub fn go(&mut self, p: Page) {
        self.page = p;
        self.focus = None;
        if self.live {
            self.refresh();
        }
    }

    pub fn act(&mut self, a: Act) {
        match a {
            Act::Go(p) => self.go(p),
            Act::Lang => {
                words::set_ro(!words::ro());
                let _ = std::fs::create_dir_all(sys::own_dir());
                let _ = std::fs::write(sys::own_dir().join("lang.txt"), if words::ro() { "ro" } else { "en" });
            }
            Act::Profile(i) if i < PROFILES.len() => {
                self.profile = i;
                if let Some(t) = &self.tweaks {
                    self.on = t.iter().map(|x| x.profiles[i]).collect();
                }
            }
            Act::Toggle(i) => {
                if let Some(x) = self.on.get_mut(i) {
                    *x = !*x;
                }
            }
            Act::Search => {}
            Act::ClearSearch => {
                self.search.clear();
                self.scroll[1] = 0.0;
            }
            Act::Preview => {
                if self.selected().next().is_some() && !self.previewing {
                    self.previewing = true;
                    let (include, exclude) = self.include_exclude();
                    self.job(Job::Preview, Task::Preview { profile: self.profile, include, exclude });
                }
            }
            Act::AskApply => {
                if self.selected().next().is_some() {
                    self.restore = sys::restore_points();
                    self.ask(Ask::Apply);
                }
            }
            Act::AskUndo(id) => self.ask(Ask::Undo(id)),
            Act::AskRemove => self.ask(Ask::Remove),
            Act::AskDrivers => self.ask(Ask::Drivers),
            Act::AskIso => self.ask(Ask::Iso),
            Act::Yes => {
                if let Some(Overlay::Ask(a)) = &self.overlay {
                    let a = a.clone();
                    self.overlay = None;
                    self.yes(a);
                }
            }
            Act::Close => {
                if !self.busy() {
                    self.overlay = None;
                    self.focus = None;
                }
            }
            Act::Protection => {
                let exe = HSTRING::from(run::system32().join("SystemPropertiesProtection.exe").as_os_str());
                self.open(PCWSTR(exe.as_ptr()));
            }
            Act::Look(i) => {
                self.look = i.min(2);
                // an installed desktop changes right away
                if self.desk.installed && self.desk.has_look && !self.desk.elevated {
                    self.job(Job::Desktop, Task::Look(self.look));
                }
            }
            Act::TaskManager => self.tasks = !self.tasks,
            Act::Browser(i) => self.browser = i.min(2),
            Act::RemoveEdge => self.remove_edge = !self.remove_edge,
            Act::AskBrowser => self.ask(Ask::Browser),
            Act::Autostart => {
                self.autostart = !self.autostart;
                if self.desk.installed && self.live {
                    sys::set_autostart(self.autostart);
                    self.desk = sys::desk(self.root.as_deref());
                }
            }
            Act::Install => {
                if !self.desk.elevated && self.desk.has_dist {
                    let install = Task::DesktopInstall { autostart: self.autostart, look: self.desk.has_look.then_some(self.look), no_tasks: self.desk.has_no_tasks && !self.tasks };
                    self.progress(t(words::INSTALL), install, vec![]);
                }
            }
            Act::DriversCheck => {
                if !self.drivers_busy {
                    self.drivers_busy = true;
                    self.drivers = None;
                    self.job(Job::Drivers, Task::DriversCheck);
                }
            }
            Act::Link(i) => {
                if let Some((_, url)) = LINKS.get(i) {
                    let url = HSTRING::from(*url);
                    self.open(PCWSTR(url.as_ptr()));
                }
            }
            Act::PickIso => {
                if let Some(p) = self.pick(false) {
                    if self.out.is_empty() {
                        self.out = std::path::Path::new(&p).with_file_name("DaniOS.iso").display().to_string();
                    }
                    self.iso = p;
                }
            }
            Act::PickOut => {
                if let Some(p) = self.pick(true) {
                    self.out = p;
                }
            }
            Act::Edition(i) => self.edition = i,
            Act::IsoProfile(i) => self.iso_profile = i,
            Act::IsoCheck => {
                if self.iso_ready() {
                    let task = self.iso_task(true);
                    self.progress(t(words::ISO_CHECK), task, vec![]);
                }
            }
            Act::Measure(after) => {
                if !self.measuring {
                    let _ = std::fs::create_dir_all(sys::own_dir());
                    let out = measure_file(after).display().to_string();
                    self.measuring = true;
                    self.job(Job::Measure, Task::Measure { out });
                }
            }
            Act::Quit => unsafe {
                let _ = PostMessageW(HWND(self.hwnd as _), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            Act::Profile(_) => {}
        }
    }

    fn open(&self, what: PCWSTR) {
        if self.live {
            unsafe {
                ShellExecuteW(HWND(self.hwnd as _), w!("open"), what, None, None, SW_SHOWNORMAL);
            }
        }
    }

    /// The Windows file window, for an .iso to read or to write.
    fn pick(&self, save: bool) -> Option<String> {
        if !self.live {
            return None;
        }
        unsafe {
            let d: IFileDialog = if save { CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?.into() } else { CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?.into() };
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("ISO"), pszSpec: w!("*.iso") }]).ok()?;
            d.SetDefaultExtension(w!("iso")).ok()?;
            if save {
                d.SetFileName(w!("DaniOS.iso")).ok()?;
            }
            d.SetOptions(d.GetOptions().ok()? | FOS_FORCEFILESYSTEM).ok()?;
            d.Show(HWND(self.hwnd as _)).ok()?;
            let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as _));
            s
        }
    }
}

/// Lower case and without Romanian marks.
fn plain(s: &str) -> String {
    s.to_lowercase().chars().map(|c| match c { 'ă' | 'â' => 'a', 'î' => 'i', 'ș' | 'ş' => 's', 'ț' | 'ţ' => 't', c => c }).collect()
}
