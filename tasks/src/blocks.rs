//! The Blocks view: a treemap in which an app's block is as big as its share of the chosen thing.
use super::*;

/// Key of the last block, which stands for every app too small to get its own.
pub const REST: &str = "\0rest";
const MOST: usize = 16; const GAP: f32 = 8.0; const GLIDE: f32 = 0.25; const SLATE: u32 = 0x56607A;
/// How much bigger an app must be before it overtakes another one; without this the blocks would swap every second.
const LEAD: f64 = 1.12;
const BIGGEST: f64 = 0.64;

struct Tile { key: String, name: String, path: String, value: String, from: D2D_RECT_F, to: D2D_RECT_F, t0: Option<Instant>, born: bool, dead: bool, hv: f32 }
impl Tile {
    fn t(&self) -> f32 { self.t0.map(|t| (t.elapsed().as_secs_f32() / GLIDE).min(1.0)).unwrap_or(1.0) }
    fn ease(&self) -> f32 { 1.0 - (1.0 - self.t()).powi(3) }
    fn now(&self) -> D2D_RECT_F { let e = self.ease(); let l = |a: f32, b: f32| a + (b - a) * e; D2D_RECT_F { left: l(self.from.left, self.to.left), top: l(self.from.top, self.to.top), right: l(self.from.right, self.to.right), bottom: l(self.from.bottom, self.to.bottom) } }
    fn go(&mut self, to: D2D_RECT_F, snap: bool) { if snap { self.from = to; self.t0 = None; self.born = false; } else { self.from = self.now(); self.t0 = Some(Instant::now()); self.born = false; } self.to = to; }
}

#[derive(Default)]
pub struct Blocks { tiles: Vec<Tile>, slots: Vec<String>, strips: Vec<(usize, bool)>, weight: HashMap<String, f64>, colour: HashMap<String, u32>, col: usize, pub calm: bool, dirty: bool, window: (f32, f32), area: D2D_RECT_F, pub snap: bool, pub busy: bool }

fn centre(r: &D2D_RECT_F) -> (f32, f32) { ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0) }
fn point(r: &D2D_RECT_F) -> D2D_RECT_F { let (x, y) = centre(r); rc(x, y, 0.0, 0.0) }
fn inset(r: &D2D_RECT_F, d: f32) -> D2D_RECT_F { D2D_RECT_F { left: r.left + d, top: r.top + d, right: (r.right - d).max(r.left + d), bottom: (r.bottom - d).max(r.top + d) } }
fn colour_of(rgb: u32, a: f32) -> D2D1_COLOR_F { let f = |s: u32| ((rgb >> s) & 255) as f32 / 255.0; D2D1_COLOR_F { r: f(16), g: f(8), b: f(0), a } }

/// The icon's own colour: an average in which strong colours count far more than grey, white and black.
fn average(p: &Pixels) -> u32 {
    let (mut sum, mut all, mut strong) = ([0f64; 3], 0f64, 0f64); let mut seen = 0f64;
    for c in p.bgra.chunks(4) { let a = c[3] as f64; if a < 128.0 { continue; } let v = [2, 1, 0].map(|i| (c[i] as f64 * 255.0 / a).min(255.0)); let (hi, lo) = (v[0].max(v[1]).max(v[2]), v[0].min(v[1]).min(v[2])); let sat = if hi > 0.0 { (hi - lo) / hi } else { 0.0 }; let w = sat * sat * (hi / 255.0) + 0.002; for i in 0..3 { sum[i] += v[i] * w; } all += w; seen += 1.0; if sat > 0.3 && hi > 60.0 { strong += 1.0; } }
    if all <= 0.0 || strong < seen * 0.04 { return SLATE; }
    let mut v = sum.map(|x| x / all); let hi = v[0].max(v[1]).max(v[2]); let lo = v[0].min(v[1]).min(v[2]); if hi - lo < 25.0 { return SLATE; }
    let k = 225.0 / hi; if k > 1.0 { v = v.map(|x| x * k); }
    // white text must stay readable: darken colours that are too light (yellow, lime, cyan)
    let luma = (0.30 * v[0] + 0.59 * v[1] + 0.11 * v[2]) / 255.0; if luma > 0.52 { v = v.map(|x| x * 0.52 / luma); }
    ((v[0] as u32) << 16) | ((v[1] as u32) << 8) | v[2] as u32
}

fn amount(col: usize, v: f64) -> String { match col { 1 | 3 => if v < 0.05 { "0%".into() } else if v < 10.0 { num(format!("{v:.1}%")) } else { format!("{v:.0}%") }, 5 => format!("{}/s", size(v)), _ => size(v) } }
/// Below this an app counts as not using the thing at all.
fn floor(col: usize) -> f64 { match col { 1 => 0.5, 3 => 1.0, 4 => 16.0 * 1048576.0, 5 => 50.0 * 1024.0, _ => 0.0 } }

/// Squarified treemap. With `keep` the same rows and columns are used again, so only the sizes change.
fn squarify(areas: &[f32], full: D2D_RECT_F, keep: Option<&[(usize, bool)]>) -> (Vec<D2D_RECT_F>, Vec<(usize, bool)>) {
    let (mut out, mut strips, mut r, mut i) = (Vec::new(), Vec::new(), full, 0usize);
    while i < areas.len() {
        let (w, h) = ((r.right - r.left).max(1.0), (r.bottom - r.top).max(1.0));
        let (n, column) = match keep.and_then(|k| k.get(strips.len())) {
            Some(&(n, c)) => (n.clamp(1, areas.len() - i), c),
            None => { let side = w.min(h); let worst = |a: &[f32]| { let s: f32 = a.iter().sum(); let t = s / side; a.iter().map(|x| { let l = x / t.max(0.001); (l / t).max(t / l.max(0.001)) }).fold(0.0, f32::max) }; let mut n = 1; while i + n < areas.len() && worst(&areas[i..i + n + 1]) <= worst(&areas[i..i + n]) { n += 1; } (n, w >= h) }
        };
        let row = &areas[i..i + n]; let sum: f32 = row.iter().sum(); let last = i + n == areas.len();
        let thick = if last { if column { w } else { h } } else { (sum / if column { h } else { w }).min(if column { w } else { h }) };
        let mut at = if column { r.top } else { r.left };
        for a in row { let len = a / sum.max(0.001) * if column { h } else { w }; out.push(if column { rc(r.left, at, thick, len) } else { rc(at, r.top, len, thick) }); at += len; }
        if column { r.left += thick; } else { r.top += thick; }
        strips.push((n, column)); i += n;
    }
    (out, strips)
}

/// Turns weights into areas that fill `total`, none smaller than `least`.
fn areas(weights: &[f64], total: f32, least: f32) -> Vec<f32> {
    let least = least.min(total / weights.len().max(1) as f32); let mut fixed = vec![false; weights.len()];
    loop {
        let used = fixed.iter().filter(|f| **f).count() as f32 * least; let sum: f64 = weights.iter().zip(&fixed).filter(|x| !*x.1).map(|x| *x.0).sum(); let k = (total - used).max(0.0) as f64 / sum.max(1e-12);
        let mut more = false; for (i, w) in weights.iter().enumerate() { if !fixed[i] && ((*w * k) as f32) < least { fixed[i] = true; more = true; } }
        if !more { return weights.iter().zip(&fixed).map(|(w, f)| if *f { least } else { (*w * k) as f32 }).collect(); }
    }
}

impl Blocks {
    /// New numbers, a new sort or a new filter. `free` = the mouse is not over the blocks, so they may change places.
    pub fn plan(&mut self, col: usize, list: &[&Group], free: bool) {
        let col = col.clamp(1, 5); let same = col == self.col; let top = list.iter().map(|g| g.u.col(col)).fold(0.0, f64::max);
        // once calm, stay calm until something really uses it, so the view does not flip every second
        let calm = col != 2 && top < floor(col) * if same && self.calm { 2.0 } else { 1.0 };
        let smooth = same && calm == self.calm && col != 2 && col != 4;
        let mut next = HashMap::with_capacity(list.len());
        for g in list { let v = if calm { g.u.mem as f64 } else { g.u.col(col) }; let v = match self.weight.get(&g.key) { Some(o) if smooth => (o + v) / 2.0, _ => v }; next.insert(g.key.clone(), v); }
        self.weight = next; if !same { self.slots.clear(); self.col = col; } self.calm = calm; if free || !same { self.dirty = true; }
    }
    pub fn regroup(&mut self) { self.tiles.clear(); self.slots.clear(); self.dirty = true; }
    pub fn settle(&mut self) { self.tiles.retain(|t| !t.dead); for t in &mut self.tiles { t.t0 = None; t.from = t.to; t.born = false; } }
    pub fn rect(&self, key: &str) -> Option<D2D_RECT_F> { self.tiles.iter().find(|t| !t.dead && t.key == key).map(|t| inset(&t.to, GAP / 2.0)) }
    pub fn keys(&self) -> &[String] { &self.slots }

    /// The nearest block in the direction of an arrow key.
    pub fn neighbour(&self, from: Option<&str>, dx: f32, dy: f32) -> Option<String> {
        let live = || self.tiles.iter().filter(|t| !t.dead && t.key != REST);
        let Some(s) = from.and_then(|k| live().find(|t| t.key == k)) else { return self.slots.iter().find(|k| *k != REST).cloned() };
        let (a, ac) = (s.to, centre(&s.to));
        live().filter(|t| t.key != s.key).filter_map(|t| { let (b, c) = (t.to, centre(&t.to));
            let ahead = if dx > 0.0 { b.left - a.right } else if dx < 0.0 { a.left - b.right } else if dy > 0.0 { b.top - a.bottom } else { a.top - b.bottom };
            if ahead < -1.0 { return None; }
            let shared = if dx != 0.0 { a.bottom.min(b.bottom) - a.top.max(b.top) } else { a.right.min(b.right) - a.left.max(b.left) };
            let side = if dx != 0.0 { (c.1 - ac.1).abs() } else { (c.0 - ac.0).abs() };
            Some((ahead * 4.0 + side + if shared > 1.0 { 0.0 } else { 10000.0 }, t.key.clone())) }).min_by(|x, y| x.0.total_cmp(&y.0)).map(|x| x.1)
    }

    /// Chooses the blocks, places them and starts the glides towards the new places.
    fn place(&mut self, groups: &HashMap<&str, &Group>, order: &[String], area: D2D_RECT_F, window: (f32, f32), over: bool, sel: Option<&str>) {
        let full = inset(&area, -GAP / 2.0); let total = (full.right - full.left).max(1.0) * (full.bottom - full.top).max(1.0);
        let col = self.col; let resized = window != self.window && !over; self.window = window;
        let w = |k: &str| self.weight.get(k).copied().unwrap_or(0.0); let mem = |k: &str| groups.get(k).map(|g| g.u.mem).unwrap_or(0);
        let have: HashSet<&str> = order.iter().map(|s| s.as_str()).collect();
        let fresh = self.dirty || resized || self.slots.is_empty(); self.dirty = false;
        if fresh {
            let was: Vec<&str> = self.slots.iter().map(|s| s.as_str()).filter(|k| have.contains(k)).collect(); let old: HashSet<&str> = was.iter().copied().collect();
            let lead = |k: &str| w(k) * if old.contains(k) { LEAD } else { 1.0 };
            let mut all: Vec<&str> = order.iter().map(|s| s.as_str()).filter(|k| groups.contains_key(k)).collect(); all.sort_by(|a, b| lead(b).total_cmp(&lead(a)).then(mem(b).cmp(&mem(a))));
            let used = if self.calm { all.len() } else { all.iter().filter(|k| w(k) > floor(col) * 0.1).count() };
            let room = ((total / 14000.0) as usize).clamp(6, MOST); let mut n = used.max(6).min(room).min(all.len());
            loop {
                let count = if all.len() == n + 1 { n + 1 } else { n };
                let mut top: Vec<&str> = all[..count].to_vec(); if let Some(s) = sel { if count < all.len() && !top.contains(&s) { if let (Some(x), Some(l)) = (all.iter().find(|k| **k == s), top.last_mut()) { *l = x; } } }
                // keep the places of last time; an app moves ahead only when clearly bigger
                let mut show: Vec<&str> = was.iter().copied().filter(|k| top.contains(k)).collect(); show.extend(top.iter().copied().filter(|k| !old.contains(k)));
                for i in 1..show.len() { let mut j = i; while j > 0 && (w(show[j]) > w(show[j - 1]) * LEAD || (w(show[j - 1]) == 0.0 && w(show[j]) == 0.0 && mem(show[j]) as f64 > mem(show[j - 1]) as f64 * LEAD)) { show.swap(j, j - 1); j -= 1; } }
                let mut slots: Vec<String> = show.iter().map(|s| s.to_string()).collect(); if count < all.len() { slots.push(REST.into()); }
                let (rects, strips) = self.split(&slots, &have, full, total, None);
                if n > 4 && rects.iter().any(|r| (r.right - r.left).min(r.bottom - r.top) < 56.0 + GAP) { n -= 1; continue; }
                self.slots = slots; self.strips = strips; break;
            }
        }
        let mut same = false;
        if !fresh {
            // the mouse is on the blocks: the same ones in the same places; an app that ended leaves its row
            let was = self.slots.len(); let mut at = 0; let mut strips = vec![]; for &(n, c) in &self.strips { let end = (at + n).min(self.slots.len()); let k = self.slots[at.min(end)..end].iter().filter(|k| *k == REST || have.contains(k.as_str())).count(); at = end; if k > 0 { strips.push((k, c)); } }
            self.slots.retain(|k| k == REST || have.contains(k.as_str())); self.strips = strips; same = over && was == self.slots.len();
        }
        // with the mouse on them nothing moves, so a click always lands on the app that was aimed at; a new height only stretches them
        let old = inset(&self.area, -GAP / 2.0); self.area = area; same = same && self.slots.iter().all(|k| self.tiles.iter().any(|t| !t.dead && t.key == *k));
        let rects: Vec<D2D_RECT_F> = if same { let (sx, sy) = ((full.right - full.left) / (old.right - old.left).max(1.0), (full.bottom - full.top) / (old.bottom - old.top).max(1.0));
            self.slots.iter().filter_map(|k| self.tiles.iter().find(|t| !t.dead && t.key == *k)).map(|t| D2D_RECT_F { left: full.left + (t.to.left - old.left) * sx, top: full.top + (t.to.top - old.top) * sy, right: full.left + (t.to.right - old.left) * sx, bottom: full.top + (t.to.bottom - old.top) * sy }).collect()
        } else { self.split(&self.slots, &have, full, total, Some(&self.strips)).0 };
        let shown: HashSet<&str> = self.slots.iter().map(|s| s.as_str()).collect(); let rest: Vec<&str> = order.iter().map(|s| s.as_str()).filter(|k| !shown.contains(k)).collect();
        let restsum: f64 = rest.iter().filter_map(|k| groups.get(k)).map(|g| g.u.col(col)).sum();
        let moved = |t: &Tile, r: &D2D_RECT_F| (t.to.left - r.left).abs().max((t.to.top - r.top).abs()).max((t.to.right - r.right).abs()).max((t.to.bottom - r.bottom).abs());
        // tiny changes of the numbers are ignored, so that nothing crawls all the time
        let live = self.tiles.iter().filter(|t| !t.dead).count();
        let change = live != self.slots.len() || self.slots.iter().zip(&rects).any(|(k, r)| self.tiles.iter().find(|t| !t.dead && t.key == *k).map(|t| moved(t, r) > 6.0).unwrap_or(true));
        let snap = self.snap;
        for t in &mut self.tiles { if !t.dead && !shown.contains(t.key.as_str()) { let p = point(&t.now()); t.go(p, snap); t.dead = true; } }
        for (k, r) in self.slots.iter().zip(&rects) {
            let (name, path, value) = if k == REST { (if words::ro() { format!("{} {}aplicații mici", rest.len(), words::de(rest.len())) } else { format!("{} smaller apps", rest.len()) }, String::new(), amount(col, if col == 1 || col == 3 { restsum.min(100.0) } else { restsum })) } else { let Some(g) = groups.get(k.as_str()) else { continue }; (g.name.clone(), g.path.clone(), amount(col, g.u.col(col))) };
            match self.tiles.iter_mut().find(|t| t.key == *k) {
                Some(t) => { t.name = name; t.value = value; t.path = path; if t.dead { t.dead = false; t.go(*r, snap); } else if change && moved(t, r) > 0.5 { t.go(*r, snap); } }
                None => { let mut t = Tile { key: k.clone(), name, path, value, from: point(r), to: *r, t0: Some(Instant::now()), born: true, dead: false, hv: 0.0 }; if snap { t.go(*r, true); } self.tiles.push(t); }
            }
        }
        self.tiles.retain(|t| !(t.dead && t.t() >= 1.0));
    }
    /// Sizes of the blocks in `slots`; the last one, "smaller apps", never takes more than a small corner.
    fn split(&self, slots: &[String], have: &HashSet<&str>, full: D2D_RECT_F, total: f32, keep: Option<&[(usize, bool)]>) -> (Vec<D2D_RECT_F>, Vec<(usize, bool)>) {
        if slots.is_empty() { return (vec![], vec![]); }
        let w = |k: &str| self.weight.get(k).copied().unwrap_or(0.0);
        let mut v: Vec<f64> = slots.iter().map(|k| w(k)).collect();
        if let Some(i) = slots.iter().position(|k| k == REST) { let inside: HashSet<&str> = slots.iter().map(|s| s.as_str()).collect(); let others: f64 = have.iter().filter(|k| !inside.contains(*k)).map(|k| w(k)).sum(); let shown: f64 = v.iter().sum(); v[i] = others.min(shown * 0.09); }
        // one giant may not squeeze everybody else into crumbs: it gets at most about two thirds, the numbers on the blocks stay true
        if v.len() >= 4 { let sum: f64 = v.iter().sum(); if let Some(i) = (0..v.len()).max_by(|a, b| v[*a].total_cmp(&v[*b])) { let others = sum - v[i]; if others > 0.0 { v[i] = v[i].min(others * BIGGEST / (1.0 - BIGGEST)); } } }
        if v.iter().sum::<f64>() <= 0.0 { v.iter_mut().for_each(|x| *x = 1.0); }
        let least = (total / (slots.len() as f32 * 1.7)).min(8200.0);
        squarify(&areas(&v, total, least), full, keep)
    }
}

/// Short forms of long Windows names that still say what the thing is.
const NICK: &[(&str, &str)] = &[("Desktop, taskbar and files", "Desktop"), ("Windows antivirus (Defender)", "Defender"), ("Window drawing (DWM)", "DWM"), ("Windows Command Processor", "Command Prompt"), ("Windows Start Experience Host", "Start menu"), ("Windows services", "Services"), ("Windows search index", "Search"), ("Compressed memory", "Compressed"), ("Windows kernel", "Kernel"), ("Windows registry", "Registry"), ("Task Manager", "Tasks"),
    ("Desktop, bară și fișiere", "Desktop"), ("Antivirus Windows (Defender)", "Defender"), ("Desenarea ferestrelor (DWM)", "DWM"), ("Servicii Windows", "Servicii"), ("Căutarea Windows", "Căutare"), ("Memorie comprimată", "Comprimată"), ("Nucleul Windows", "Nucleu"), ("Registrul Windows", "Registru")];
/// The name, then shorter forms of it by whole words. A form that no longer says which app it is gets left out.
fn shorter(name: &str) -> Vec<String> {
    let full = name.split("  (").next().unwrap_or(name).trim(); let mut out = vec![full.to_string()]; if let Some(x) = NICK.iter().find(|x| x.0 == full) { out.push(x.1.to_string()); }
    let base = full.split(" (").next().unwrap_or(full); let base = base.strip_prefix("Microsoft ").unwrap_or(base);
    let words: Vec<&str> = base.split_whitespace().collect();
    for n in (1..=words.len()).rev() { let mut w = words[..n].to_vec(); while w.len() > 1 && ["and", "of", "the", "for", "inside", "-", "&", "și", "de", "din", "în"].contains(&w[w.len() - 1]) { w.pop(); } if w.len() == 1 && words.len() > 1 && ["Windows", "Window", "Task", "Web", "The", "Desktop,", "Compressed", "Antivirus", "Desenarea", "Memorie", "Nucleul", "Registrul", "Servicii", "Căutarea", "Pagină"].contains(&w[0]) { continue; } out.push(w.join(" ")); }
    out.dedup(); out
}

impl App {
    /// One line or two of text that fits the width; returns it with its height. Nothing is ever cut inside a word.
    unsafe fn fit(&self, s: &str, f: usize, w: f32, lines: u32) -> Option<(IDWriteTextLayout, f32)> {
        for cand in &shorter(s) {
            let u: Vec<u16> = cand.encode_utf16().collect(); let Ok(l) = self.dw.CreateTextLayout(&u, &self.bf[f], w.max(1.0), 200.0) else { continue };
            let two = lines > 1 && cand.contains(' '); if two { let _ = l.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP); }
            let mut m = DWRITE_TEXT_METRICS::default(); if l.GetMetrics(&mut m).is_err() { continue; }
            let mut min = 0.0; if let Ok(x) = l.DetermineMinWidth() { min = x; }
            if m.width <= w + 0.5 && m.lineCount <= if two { lines } else { 1 } && (!two || min <= w + 0.5) { return Some((l, m.height)); }
        }
        None
    }
    unsafe fn put(&self, l: &IDWriteTextLayout, x: f32, y: f32, rgb: u32, a: f32) { let g = self.g.as_ref().unwrap(); g.rt.DrawTextLayout(D2D_POINT_2F { x, y }, l, g.c(rgb, a), D2D1_DRAW_TEXT_OPTIONS_NONE); }
    unsafe fn picture_of(&mut self, path: &str, r: D2D_RECT_F, a: f32) {
        let g = self.g.as_mut().unwrap(); g.icon(path, &self.pix);
        if let Some(b) = g.icons.get(path) { g.rt.DrawBitmap(b, Some(&r), a, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None); } else { let s = r.right - r.left; g.round(r, s * 0.28, 0xFFFFFF, 0.10 * a); g.text("\u{E713}", &self.f[if s >= 36.0 { 7 } else { 6 }], r, MIST, a); }
    }
    /// The inside of one block. What is shown depends on the size the block is heading for.
    unsafe fn face(&mut self, i: usize, r: D2D_RECT_F) {
        let t = &self.bl.tiles[i]; let (key, name, path, value) = (t.key.clone(), t.name.clone(), t.path.clone(), t.value.clone()); let e = t.ease(); let a = if t.dead { 1.0 - e } else if t.born { e } else { 1.0 };
        let goal = if t.dead { t.from } else { t.to }; let (w, h) = (goal.right - goal.left - GAP, goal.bottom - goal.top - GAP); let (cw, ch) = (r.right - r.left, r.bottom - r.top); if cw < 8.0 || ch < 8.0 { return; }
        let rest = key == REST; let dim = if rest { 0.7 } else { 1.0 };
        if rest {
            let n = name.split(' ').next().unwrap_or("");
            let big = w >= 150.0 && h >= 90.0;
            if big { let pad = 16.0; if let Some((l, th)) = self.fit(&name, 2, cw - 2.0 * pad, 2) { if let Some((v, vh)) = self.fit(&value, 3, cw - 2.0 * pad, 1) { self.put(&l, r.left + pad, r.bottom - pad - th - vh, TEXT, 0.85 * a); self.put(&v, r.left + pad, r.bottom - pad - vh, MIST, a); } } self.g.as_ref().unwrap().text("\u{E71D}", &self.f[7], rc(r.left + pad - 2.0, r.top + pad - 2.0, 30.0, 30.0), MIST, a); }
            else if let Some((l, th)) = self.fit(&format!("+{n}"), 1, cw - 8.0, 1) { let _ = l.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER); let more = h >= 56.0; let sub = if more { self.fit(tr("more", "în plus"), 4, cw - 8.0, 1) } else { None }; let sh = sub.as_ref().map(|s| s.1).unwrap_or(0.0); let y = r.top + (ch - th - sh) / 2.0; self.put(&l, r.left + 4.0, y, TEXT, 0.85 * a); if let Some((s, _)) = sub { let _ = s.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER); self.put(&s, r.left + 4.0, y + th, MIST, a); } }
            return;
        }
        if w >= 200.0 && h >= 176.0 {
            let pad = 20.0; let ic = (w.min(h) * 0.34).clamp(64.0, 96.0);
            let Some((v, vh)) = self.fit(&value, 6, cw - 2.0 * pad, 1) else { return };
            let room = if h - 2.0 * pad - ic - vh >= 70.0 { 2 } else { 1 };
            self.picture_of(&path, rc(r.left + pad, r.top + pad, ic, ic), a);
            if let Some((l, th)) = self.fit(&name, if w >= 260.0 { 5 } else { 7 }, cw - 2.0 * pad, room) { self.put(&l, r.left + pad, r.bottom - pad + 4.0 - vh - th, TEXT, a * dim); }
            self.put(&v, r.left + pad, r.bottom - pad + 4.0 - vh, TEXT, 0.82 * a);
        } else if w >= 124.0 && h >= 112.0 {
            let pad = 14.0; let ic = if h >= 140.0 && w >= 150.0 { 48.0 } else { 40.0 };
            let Some((v, vh)) = self.fit(&value, 3, cw - 2.0 * pad, 1) else { return };
            self.picture_of(&path, rc(r.left + pad, r.top + pad, ic, ic), a);
            let room = if h - 2.0 * pad - ic - vh >= 42.0 { 2 } else { 1 };
            if let Some((l, th)) = self.fit(&name, 2, cw - 2.0 * pad, room) { self.put(&l, r.left + pad, r.bottom - pad + 3.0 - vh - th, TEXT, a); }
            self.put(&v, r.left + pad, r.bottom - pad + 3.0 - vh, TEXT, 0.78 * a);
        } else if w >= 108.0 && h < 72.0 {
            // wide and low: icon on the left, name and value beside it
            let ic = (h - 20.0).clamp(22.0, 34.0); let x = 12.0 + ic + 10.0;
            self.picture_of(&path, rc(r.left + 12.0, r.top + (ch - ic) / 2.0, ic, ic), a);
            let l = self.fit(&name, 1, cw - x - 8.0, 1); let v = self.fit(&value, 4, cw - x - 8.0, 1);
            match (l, v) { (Some((l, th)), Some((v, vh))) if h >= 44.0 => { let y = r.top + (ch - th - vh) / 2.0; self.put(&l, r.left + x, y, TEXT, a); self.put(&v, r.left + x, y + th, TEXT, 0.75 * a); } (Some((l, th)), _) => self.put(&l, r.left + x, r.top + (ch - th) / 2.0, TEXT, a), _ => {} }
        } else {
            let ic = if w >= 72.0 && h >= 96.0 { 36.0 } else { (w.min(h) - 22.0).clamp(20.0, 32.0) };
            let l = if w >= 56.0 && h >= ic + 30.0 { self.fit(&name, 4, cw - 6.0, if h >= ic + 40.0 { 2 } else { 1 }) } else { None };
            let v = if l.as_ref().is_some_and(|x| h >= ic + x.1 + 30.0) { self.fit(&value, 4, cw - 10.0, 1) } else { None };
            let lh = l.as_ref().map(|x| x.1 + 4.0).unwrap_or(0.0) + v.as_ref().map(|x| x.1).unwrap_or(0.0); let y = r.top + (ch - ic - lh) / 2.0;
            self.picture_of(&path, rc(r.left + (cw - ic) / 2.0, y, ic, ic), a);
            if let Some((l, th)) = l { let _ = l.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER); self.put(&l, r.left + 3.0, y + ic + 4.0, TEXT, a); if let Some((v, _)) = v { let _ = v.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER); self.put(&v, r.left + 5.0, y + ic + 4.0 + th, TEXT, 0.72 * a); } }
        }
    }
    /// The whole treemap inside `area`.
    pub unsafe fn map(&mut self, mut area: D2D_RECT_F, window: (f32, f32)) -> Result<()> {
        let rt = self.g.as_ref().unwrap().rt.clone();
        if self.bl.calm && !self.order.is_empty() {
            let what = match self.sort { 1 => tr("the processor", "procesorul"), 3 => tr("the graphics card", "placa video"), 4 => tr("video memory", "memoria video"), _ => tr("the disks", "discurile") };
            self.g.as_ref().unwrap().text(&if words::ro() { format!("Nimic nu folosește acum {what}. Mărimea blocurilor arată memoria.") } else { format!("Nothing uses {what} right now. Block sizes show memory.") }, &self.f[5], rc(area.left, area.top - 4.0, area.right - area.left, 22.0), MIST, 1.0); area.top += 26.0;
        }
        let over = hit(&self.list, self.mouse.0, self.mouse.1);
        { let gm: HashMap<&str, &Group> = self.s.groups.iter().map(|g| (g.key.as_str(), g)).collect(); self.bl.place(&gm, &self.order, area, window, over, self.sel.as_deref()); }
        if self.order.is_empty() && self.s.procs > 0 { self.g.as_ref().unwrap().text(tr("No app matches. Press Esc to clear the search.", "Nicio aplicație găsită. Apasă Esc ca să ștergi căutarea."), &self.f[0], rc(M + 8.0, area.top + 10.0, 500.0, 30.0), MIST, 1.0); }
        let hover = match &self.hover { Some(Act::Row(k)) => Some(k.clone()), Some(Act::Rest) => Some(REST.to_string()), _ => None };
        let mut busy = false;
        for t in &mut self.bl.tiles { let goal = if !t.dead && hover.as_deref() == Some(t.key.as_str()) { 1.0 } else { 0.0 }; if self.bl.snap || (goal - t.hv).abs() < 0.04 { t.hv = goal; } else { t.hv += (goal - t.hv) * 0.4; busy = true; } if t.t() < 1.0 { busy = true; } }
        self.bl.busy = busy;
        // leaving blocks underneath, the hovered one on top
        let mut draw: Vec<usize> = (0..self.bl.tiles.len()).collect(); draw.sort_by_key(|&i| { let t = &self.bl.tiles[i]; if t.dead { 0 } else if t.hv > 0.0 { 2 } else { 1 } });
        rt.PushAxisAlignedClip(&inset(&area, -4.0), D2D1_ANTIALIAS_MODE_ALIASED);
        for i in draw {
            let (key, path, base, hv, a, dead) = { let t = &self.bl.tiles[i]; let e = t.ease(); (t.key.clone(), t.path.clone(), t.now(), t.hv, if t.dead { 1.0 - e } else if t.born { e } else { 1.0 }, t.dead) };
            let mut r = inset(&base, GAP / 2.0); let (w, h) = (r.right - r.left, r.bottom - r.top); if w < 2.0 || h < 2.0 { continue; }
            let grow = 0.0075 * hv; r = inset(&r, 0.0); r.left -= w * grow; r.right += w * grow; r.top -= h * grow; r.bottom += h * grow;
            let rad = 14f32.min(w / 2.0).min(h / 2.0); let shape = D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad };
            let rgb = if key == REST { SLATE } else if let Some(c) = self.bl.colour.get(&path) { *c } else if let Some(p) = self.pix.get(&path) { let c = average(p); self.bl.colour.insert(path.clone(), c); c } else { SLATE };
            let (hi, lo) = if key == REST { (0.30, 0.14) } else { (0.80, 0.33) };
            // a solid dark back, so that blocks crossing each other while they glide do not show through
            let g = self.g.as_mut().unwrap(); g.round(r, rad, 0x171C32, a);
            let id = ((rgb as u64) << 1) | (key == REST) as u64;
            if !g.fills.contains_key(&id) { let st = rt.CreateGradientStopCollection(&[D2D1_GRADIENT_STOP { position: 0.0, color: colour_of(rgb, hi) }, D2D1_GRADIENT_STOP { position: 1.0, color: colour_of(rgb, lo) }], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?; let b = rt.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES::default(), None, &st)?; g.fills.insert(id, b); }
            let b = &g.fills[&id]; b.SetStartPoint(D2D_POINT_2F { x: r.left, y: r.top }); b.SetEndPoint(D2D_POINT_2F { x: r.right, y: r.bottom }); b.SetOpacity(a);
            rt.FillRoundedRectangle(&shape, b); if hv > 0.0 { g.round(r, rad, 0xFFFFFF, 0.08 * hv * a); }
            let sel = !dead && self.sel.as_deref() == Some(key.as_str());
            let line = |d: f32| D2D1_ROUNDED_RECT { rect: inset(&r, d), radiusX: (rad - d).max(0.0), radiusY: (rad - d).max(0.0) };
            if sel { rt.DrawRoundedRectangle(&line(1.0), g.c(0xFFFFFF, a), 2.0, None); } else { rt.DrawRoundedRectangle(&line(0.5), g.c(0xFFFFFF, (0.13 + 0.12 * hv) * a), 1.0, None); }
            let moving = self.bl.tiles[i].t() < 1.0; if moving { rt.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_ALIASED); }
            self.face(i, r);
            if moving { rt.PopAxisAlignedClip(); }
        }
        rt.PopAxisAlignedClip();
        // hit areas follow what is on screen
        for t in self.bl.tiles.iter().filter(|t| !t.dead) { let r = inset(&t.now(), GAP / 2.0); self.hits.push((r, if t.key == REST { Act::Rest } else { Act::Row(t.key.clone()) })); }
        Ok(())
    }
    /// Small label by the mouse with the full name of the block under it.
    pub unsafe fn tip(&mut self, width: f32, height: f32) {
        if self.view != 0 { return; }
        let s = match &self.hover { Some(Act::Row(k)) => self.bl.tiles.iter().find(|t| !t.dead && t.key == *k).map(|t| format!("{}   {}", t.name, t.value)), Some(Act::Rest) => Some(tr("Show every app as cards", "Vezi toate aplicațiile ca niște carduri").to_string()), _ => None };
        let Some(s) = s else { return };
        let u: Vec<u16> = s.encode_utf16().collect(); let Ok(l) = self.dw.CreateTextLayout(&u, &self.bf[4], 600.0, 40.0) else { return }; let mut m = DWRITE_TEXT_METRICS::default(); if l.GetMetrics(&mut m).is_err() { return; }
        let (w, h) = (m.width + 22.0, m.height + 10.0); let x = (self.mouse.0 + 14.0).min(width - w - 6.0).max(6.0); let y = if self.mouse.1 + 22.0 + h > height - 6.0 { self.mouse.1 - h - 10.0 } else { self.mouse.1 + 22.0 };
        let g = self.g.as_ref().unwrap(); let r = rc(x, y, w, h); g.round(r, 8.0, 0x0B0E1B, 0.96); g.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: 8.0, radiusY: 8.0 }, g.c(0xFFFFFF, 0.16), 1.0, None); self.put(&l, x + 11.0, y + 5.0, TEXT, 1.0);
    }
}
