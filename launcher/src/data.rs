//! What the scripts print, read back: JSON, the tweak list, -Status, -WhatIf.

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Obj(o) => o.iter().find(|x| x.0 == k).map(|x| &x.1),
            _ => None,
        }
    }
    pub fn str(&self, k: &str) -> &str {
        match self.get(k) {
            Some(Json::Str(s)) => s,
            _ => "",
        }
    }
    pub fn num(&self, k: &str) -> Option<f64> {
        match self.get(k) {
            Some(Json::Num(n)) => Some(*n),
            _ => None,
        }
    }
    pub fn flag(&self, k: &str) -> bool {
        matches!(self.get(k), Some(Json::Bool(true)))
    }
    /// PowerShell 5.1 sometimes writes a single item where a list is meant.
    pub fn list(&self) -> Vec<&Json> {
        match self {
            Json::Arr(a) => a.iter().collect(),
            Json::Null => vec![],
            x => vec![x],
        }
    }

    pub fn parse(text: &str) -> Option<Json> {
        let mut p = Parser { c: text.trim_start_matches('\u{feff}').chars().peekable(), depth: 0 };
        let v = p.value()?;
        p.space();
        p.c.next().is_none().then_some(v)
    }
}

struct Parser<'a> {
    c: std::iter::Peekable<std::str::Chars<'a>>,
    depth: u32,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.c.peek().is_some_and(|c| c.is_ascii_whitespace()) {
            self.c.next();
        }
    }
    fn eat(&mut self, want: char) -> bool {
        self.space();
        if self.c.peek() == Some(&want) {
            self.c.next();
            true
        } else {
            false
        }
    }
    fn value(&mut self) -> Option<Json> {
        self.space();
        self.depth += 1;
        if self.depth > 40 {
            return None;
        }
        let v = match *self.c.peek()? {
            '{' => {
                self.c.next();
                let mut o = vec![];
                if !self.eat('}') {
                    loop {
                        self.space();
                        let k = self.string()?;
                        if !self.eat(':') {
                            return None;
                        }
                        o.push((k, self.value()?));
                        if self.eat('}') {
                            break;
                        }
                        if !self.eat(',') {
                            return None;
                        }
                    }
                }
                Json::Obj(o)
            }
            '[' => {
                self.c.next();
                let mut a = vec![];
                if !self.eat(']') {
                    loop {
                        a.push(self.value()?);
                        if self.eat(']') {
                            break;
                        }
                        if !self.eat(',') {
                            return None;
                        }
                    }
                }
                Json::Arr(a)
            }
            '"' => Json::Str(self.string()?),
            _ => {
                let mut w = String::new();
                while self.c.peek().is_some_and(|c| c.is_ascii_alphanumeric() || "+-.".contains(*c)) {
                    w.push(self.c.next()?);
                }
                match w.as_str() {
                    "true" => Json::Bool(true),
                    "false" => Json::Bool(false),
                    "null" => Json::Null,
                    _ => Json::Num(w.parse().ok()?),
                }
            }
        };
        self.depth -= 1;
        Some(v)
    }
    fn hex(&mut self) -> Option<u32> {
        let mut n = 0;
        for _ in 0..4 {
            n = n * 16 + self.c.next()?.to_digit(16)?;
        }
        Some(n)
    }
    fn string(&mut self) -> Option<String> {
        if self.c.next()? != '"' {
            return None;
        }
        let mut s: Vec<u16> = vec![];
        let mut b = [0u16; 2];
        loop {
            let c = match self.c.next()? {
                '"' => return Some(String::from_utf16_lossy(&s)),
                '\\' => match self.c.next()? {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    'b' => '\u{8}',
                    'f' => '\u{c}',
                    'u' => {
                        s.push(self.hex()? as u16);
                        continue;
                    }
                    c => c,
                },
                c => c,
            };
            s.extend_from_slice(c.encode_utf16(&mut b));
        }
    }
}

/// The only tweak ids that may ever reach a command line.
pub fn good_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && !id.starts_with('-') && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// yyyyMMdd-HHmmss, with -nn when two runs started in the same second.
pub fn good_run(id: &str) -> bool {
    let p: Vec<&str> = id.split('-').collect();
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    (p.len() == 2 || p.len() == 3 && digits(p[2], 2)) && digits(p[0], 8) && digits(p[1], 6)
}

pub const PROFILES: [&str; 4] = ["Safe", "Gaming", "Lean", "Lite"];

#[derive(Debug, Clone, Default)]
pub struct Tweak {
    pub id: String,
    pub group: String,
    pub title: String,
    pub why: String,
    pub breaks: String,
    /// optional Romanian texts: title, why, breaks
    pub ro: [String; 3],
    pub risk: String,
    pub restart: bool,
    pub profiles: [bool; 4],
    pub actions: usize,
    /// changes to Windows features, which only an administrator can read
    pub features: usize,
    /// names of the apps this tweak removes
    pub apps: Vec<String>,
}

/// Reads `DaniOS.ps1 -List -Json`. Tweaks with an id we would not pass on are left out.
pub fn tweaks(text: &str) -> Option<Vec<Tweak>> {
    // warnings could stand before the list
    let start = if text.trim_start().starts_with('[') { 0 } else { text.find("\n[").map(|i| i + 1)? };
    let j = Json::parse(&text[start..])?;
    let v: Vec<Tweak> = j
        .list()
        .into_iter()
        .filter(|t| good_id(t.str("id")))
        .map(|t| {
            let profiles = t.get("profiles").map(|p| p.list()).unwrap_or_default();
            let actions = t.get("actions").map(|p| p.list()).unwrap_or_default();
            Tweak {
                id: t.str("id").into(),
                group: t.str("group").into(),
                title: t.str("title").into(),
                why: t.str("why").into(),
                breaks: t.str("breaks").into(),
                ro: ["title_ro", "why_ro", "breaks_ro"].map(|k| t.str(k).to_string()),
                risk: t.str("risk").into(),
                restart: t.flag("restart"),
                profiles: PROFILES.map(|n| profiles.iter().any(|p| **p == Json::Str(n.into()))),
                actions: actions.len(),
                features: actions.iter().filter(|a| a.str("type") == "feature").count(),
                apps: actions.iter().filter(|a| a.str("type") == "appx").map(|a| if a.str("label").is_empty() { a.str("name") } else { a.str("label") }.to_string()).collect(),
            }
        })
        .collect();
    (!v.is_empty()).then_some(v)
}

impl Tweak {
    fn pick<'a>(&'a self, i: usize, en: &'a str) -> &'a str {
        if crate::words::ro() && !self.ro[i].is_empty() {
            &self.ro[i]
        } else {
            en
        }
    }
    /// The texts in the language of the window; English where there is no Romanian.
    pub fn title(&self) -> &str {
        self.pick(0, &self.title)
    }
    pub fn why(&self) -> &str {
        self.pick(1, &self.why)
    }
    pub fn breaks(&self) -> &str {
        self.pick(2, &self.breaks)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub id: String,
    pub profile: String,
    pub changes: usize,
    pub undone: usize,
    pub failed: usize,
    /// of the changes not undone, how many are as DaniOS left them
    pub in_place: usize,
}

impl Run {
    pub fn open(&self) -> usize {
        self.changes.saturating_sub(self.undone)
    }
}

/// Reads `DaniOS.ps1 -Status`, oldest run first.
pub fn status(text: &str) -> Vec<Run> {
    text.lines()
        .filter_map(|line| {
            let mut w = line.split_whitespace();
            let id = w.next().filter(|i| good_run(i))?;
            let w: Vec<&str> = w.collect();
            let get = |k: &str| w.iter().find_map(|x| x.strip_prefix(k)?.strip_prefix('='));
            let n = |k: &str| get(k).and_then(|v| v.parse::<usize>().ok());
            Some(Run { id: id.into(), profile: get("profile")?.into(), changes: n("changes")?, undone: n("undone")?, failed: n("failed_or_interrupted")?, in_place: get("still_in_place")?.split('/').next()?.parse().ok()? })
        })
        .collect()
}

/// "20261231-154210" -> "31.12.2026 15:42"
pub fn when(id: &str) -> String {
    if !good_run(id) {
        return id.into();
    }
    format!("{}.{}.{} {}:{}", &id[6..8], &id[4..6], &id[0..4], &id[9..11], &id[11..13])
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub title: String,
    pub breaks: String,
    pub changes: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Preview {
    /// only the tweaks that would change something
    pub plans: Vec<Plan>,
    pub total: usize,
    /// false if the output does not end as a preview should
    pub complete: bool,
}

/// Reads `DaniOS.ps1 -Apply ... -WhatIf`.
pub fn whatif(text: &str) -> Preview {
    let mut out = Preview::default();
    let mut now = Plan::default();
    let mut keep = |p: &mut Plan| {
        let p = std::mem::take(p);
        if !p.changes.is_empty() {
            out.plans.push(p);
        }
    };
    let mut total = None;
    for line in text.lines() {
        if let Some(x) = line.strip_prefix("    change: ") {
            now.changes.push(x.to_string());
        } else if let Some(x) = line.strip_prefix("  may break: ") {
            now.breaks = x.to_string();
        } else if line.ends_with(']') && !line.starts_with(' ') && line.contains("  [risk: ") {
            keep(&mut now);
            let head = &line[..line.find("  [risk: ").unwrap_or(line.len())];
            now.title = head.split_once(" - ").map(|x| x.1).unwrap_or(head).to_string();
        } else if line.contains(" change(s) in ") {
            total = line.split_whitespace().next().and_then(|n| n.parse().ok());
        }
    }
    keep(&mut now);
    out.complete = total.is_some();
    out.total = total.unwrap_or(0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_values_and_escapes() {
        let j = Json::parse("\u{feff}[{\"a\":\"x\\u0027y\\n\\\"z\\\"\",\"b\":-1.5,\"c\":[true,null],\"d\":{}}]").unwrap();
        let o = j.list()[0];
        assert_eq!(o.str("a"), "x'y\n\"z\"");
        assert_eq!(o.num("b"), Some(-1.5));
        assert_eq!(o.get("c").unwrap().list().len(), 2);
        for bad in ["", "[1,", "{\"a\" 1}", "[1] x", "nope"] {
            assert_eq!(Json::parse(bad), None, "{bad}");
        }
        assert_eq!(Json::parse(&"[".repeat(100_000)), None);
    }

    #[test]
    fn ids_and_runs() {
        for ok in ["app-bing-news", "a1"] {
            assert!(good_id(ok));
        }
        for bad in ["", "-Yes", "A", "a b", "a,b", "a;b", "a\"", "a'", "$(x)", "a_b", "ă"] {
            assert!(!good_id(bad), "{bad}");
        }
        assert!(good_run("20261231-154210") && good_run("20261231-154210-02"));
        for bad in ["all", "last", "20261231", "20261231-15421x", "20261231-154210-2", "20261231-154210 -Yes"] {
            assert!(!good_run(bad), "{bad}");
        }
    }

    #[test]
    fn status_lines() {
        let text = "WARNING: run x has no readable state file, skipped\r\n20261231-101500  profile=Safe    changes=40 undone=40 failed_or_interrupted=0 still_in_place=0/0\r\n20261231-154210-02  profile=custom  changes=3 undone=1 failed_or_interrupted=1 still_in_place=2/2\r\n";
        let r = status(text);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].open(), 0);
        assert_eq!(r[1], Run { id: "20261231-154210-02".into(), profile: "custom".into(), changes: 3, undone: 1, failed: 1, in_place: 2 });
        assert_eq!(when(&r[1].id), "31.12.2026 15:42");
        assert!(status("No DaniOS runs found in C:\\ProgramData\\DaniOS.").is_empty());
    }

    #[test]
    fn preview_output() {
        let text = "- x: needs Windows build 99999, this is 26300. Skipped.\n\nstart-suggestions - No suggestions  [risk: none]\n  may break: Nothing.\n    change: registry A : b: not set -> 0 (DWord)\n    ok already: registry C : d: 0\n\nother - Other one  [risk: low]\n  may break: x\n    skip: service y: not on this PC\n\n1 change(s) in 2 tweak(s).\nWhatIf: nothing was changed.\n";
        let p = whatif(text);
        assert!(p.complete);
        assert_eq!(p.total, 1);
        assert_eq!(p.plans.len(), 1);
        assert_eq!(p.plans[0].title, "No suggestions");
        assert!(!whatif("Error: nope").complete);
    }

    fn script(args: &[&str]) -> String {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        let out = std::process::Command::new(crate::run::powershell())
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(root.join("optimizer\\DaniOS.ps1"))
            .args(args)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// The real script, read only.
    #[test]
    fn real_list() {
        let t = tweaks(&script(&["-List", "-Json"])).expect("the list of the real script");
        assert!(t.len() > 40);
        let ids = std::fs::read_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("optimizer\\tweaks")).unwrap().flat_map(|f| Json::parse(&std::fs::read_to_string(f.unwrap().path()).unwrap()).unwrap().list().into_iter().cloned().collect::<Vec<_>>()).count();
        assert_eq!(t.len(), ids, "a tweak was dropped");
        assert!(t.iter().all(|x| !x.title.is_empty() && !x.breaks.is_empty() && !x.group.is_empty() && x.actions > 0));
        for p in 0..4 {
            assert!(t.iter().any(|x| x.profiles[p]));
        }
        assert!(t.iter().any(|x| !x.apps.is_empty()));
        assert!(t.iter().all(|x| x.ro.iter().all(|s| !s.is_empty())), "Romanian texts");
        assert!(t.iter().any(|x| x.ro[0].contains('ș')), "diacritics damaged");
    }

    /// The preview of the real script, with the arguments the launcher builds. Read only.
    #[test]
    fn real_preview() {
        let p = whatif(&script(&["-Apply", "-Profile", "Safe", "-Include", "app-bing-news,app-bing-weather", "-WhatIf"]));
        assert!(p.complete);
    }
}
