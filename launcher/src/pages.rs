//! What every page looks like.
use crate::app::{Act, App, Ask, Checked, Overlay, Page, Progress, LINKS, PAGES};
use crate::data::{self, Preview, Tweak};
use crate::run::{End, Task, BROWSERS, CHANGED, EDITIONS};
use crate::ui::*;
use crate::words::{self as w, num, t};
use windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED;

const ICONS: [&str; 6] = ["\u{E80F}", "\u{E9F5}", "\u{E7F4}", "\u{E950}", "\u{E958}", "\u{E7A7}"];
const NAMES: [w::Two; 6] = [w::HOME, w::OPTIMIZE, w::DESKTOP, w::DRIVERS, w::ISO, w::UNDO];
const PAD: f32 = 24.0;

fn elevated_text() -> w::Two {
    if crate::run::mode() == crate::run::Mode::AllProtected {
        w::ELEVATED_ALWAYS
    } else {
        w::ELEVATED
    }
}

fn profile_name(p: &str) -> String {
    data::PROFILES.iter().position(|x| *x == p).map(|i| t(w::PROFILE_NAMES[i]).to_string()).unwrap_or_else(|| p.to_string())
}

/// Draws the whole window. Returns what can be clicked, and leaves the scroll limits in `a`.
pub fn draw(a: &mut App, g: &Gfx, width: f32, height: f32) -> Vec<Hit> {
    let mut ui = Ui { g, hits: vec![], hover: a.hover.clone(), focus: a.focus.clone(), clip: None };
    g.background(width, height);
    if a.blocked {
        blocked(&mut ui, width, height);
        return ui.hits;
    }
    let nav = if width < 960.0 { 184.0 } else { 212.0 };
    sidebar(a, &mut ui, nav, height);
    let footer = if a.page == Page::Optimize { 66.0 } else { 0.0 };
    let view = r(nav, 0.0, width - nav, height - footer);
    let i = PAGES.iter().position(|p| *p == a.page).unwrap_or(0);
    let (x, cw) = (nav + PAD, (width - nav - 2.0 * PAD).min(980.0));
    ui.clip = Some(view);
    unsafe { g.rt.PushAxisAlignedClip(&view.d2(), D2D1_ANTIALIAS_MODE_ALIASED) };
    let top = 18.0 - a.scroll[i];
    let end = match a.page {
        Page::Home => home(a, &mut ui, x, top, cw),
        Page::Optimize => optimize(a, &mut ui, x, top, cw, view),
        Page::Desktop => desktop(a, &mut ui, x, top, cw),
        Page::Drivers => drivers(a, &mut ui, x, top, cw, view),
        Page::Iso => iso(a, &mut ui, x, top, cw),
        Page::Undo => undo(a, &mut ui, x, top, cw),
    };
    unsafe { g.rt.PopAxisAlignedClip() };
    ui.clip = None;
    a.over = (end + PAD - top - view.h).max(0.0);
    a.scroll[i] = a.scroll[i].clamp(0.0, a.over);
    scrollbar(g, view, a.scroll[i], a.over);
    if footer > 0.0 {
        apply_bar(a, &mut ui, r(nav, height - footer, width - nav, footer));
    }
    if a.overlay.is_some() {
        // only the window on top can be used
        ui.hits.clear();
        overlay(a, &mut ui, width, height);
    }
    ui.hits
}

/// Started "as administrator": nothing runs, the window only says how to start it.
fn blocked(ui: &mut Ui, width: f32, height: f32) {
    let g = ui.g;
    let cw = (width - 48.0).min(520.0);
    let inner = cw - 48.0;
    let th = g.para(t(w::START_NORMALLY), F::Title, 0.0, 0.0, inner, TEXT, false);
    let bh = g.para(t(w::START_NORMALLY_SUB), F::Body, 0.0, 0.0, inner, MIST, false);
    let ch = 24.0 + th + 12.0 + bh + 24.0 + 36.0 + 22.0;
    let (x, y) = ((width - cw) / 2.0, ((height - ch) / 2.0).max(8.0));
    ui.card(r(x, y, cw, ch));
    g.para(t(w::START_NORMALLY), F::Title, x + 24.0, y + 24.0, inner, TEXT, true);
    g.para(t(w::START_NORMALLY_SUB), F::Body, x + 24.0, y + 36.0 + th, inner, MIST, true);
    let label = t(w::CLOSE);
    let bw = ui.button_width(label).max(120.0);
    ui.button(r(x + cw - 24.0 - bw, y + ch - 58.0, bw, 36.0), label, Act::Quit, Kind::Primary, true);
}

fn scrollbar(g: &Gfx, view: R, at: f32, over: f32) {
    if over > 0.5 {
        let h = (view.h * view.h / (view.h + over)).max(30.0);
        g.fill(r(view.x + view.w - 8.0, view.y + 4.0 + (view.h - h - 8.0) * at / over, 4.0, h), 2.0, TEXT, 0.22);
    }
}

fn sidebar(a: &App, ui: &mut Ui, nav: f32, height: f32) {
    let g = ui.g;
    g.fill(r(0.0, 0.0, nav, height), 0.0, NAV_BG, 0.75);
    g.fill(r(18.0, 16.0, 34.0, 34.0), 10.0, ACCENT, 1.0);
    g.text("D", F::Head, r(18.0, 16.0, 34.0, 34.0), TEXT, Align::Center);
    g.text("DaniOS", F::Head, r(62.0, 16.0, nav - 70.0, 34.0), TEXT, Align::Left);
    let step = ((height - 70.0 - 56.0) / 6.0).clamp(36.0, 46.0);
    for (i, p) in PAGES.iter().enumerate() {
        let q = r(10.0, 66.0 + i as f32 * step, nav - 20.0, step - 4.0);
        let act = Act::Go(*p);
        let on = a.page == *p;
        if on || ui.hot(&act) {
            g.fill(q, 9.0, TEXT, if on { 0.10 } else { 0.055 });
        }
        if on {
            g.fill(r(q.x, q.y + 9.0, 3.0, q.h - 18.0), 1.5, ACCENT, 1.0);
        }
        g.text(ICONS[i], F::Icon, r(q.x + 10.0, q.y, 26.0, q.h), if on { ACCENT } else { MIST }, Align::Center);
        g.text(t(NAMES[i]), F::Body, r(q.x + 44.0, q.y, q.w - 48.0, q.h), if on { TEXT } else { MIST }, Align::Left);
        ui.ring(q, &act, 9.0);
        ui.hit(q, act);
    }
    let q = r(10.0, height - 46.0, nav - 20.0, 36.0);
    if ui.hot(&Act::Lang) {
        g.fill(q, 9.0, TEXT, 0.055);
    }
    g.text("\u{E774}", F::Icon, r(q.x + 10.0, q.y, 26.0, q.h), MIST, Align::Center);
    g.text(t(w::OTHER_LANGUAGE), F::Body, r(q.x + 44.0, q.y, q.w - 48.0, q.h), MIST, Align::Left);
    ui.ring(q, &Act::Lang, 9.0);
    ui.hit(q, Act::Lang);
}

/// Title and one line under it; returns where the page goes on.
fn heading(ui: &Ui, title: &str, sub: &str, x: f32, y: f32, width: f32) -> f32 {
    ui.g.text(title, F::Title, r(x, y, width, 34.0), TEXT, Align::Left);
    let h = ui.g.para(sub, F::Body, x, y + 38.0, width, MIST, true);
    y + 38.0 + h + 16.0
}

/// A card with a wrapped text and buttons under it; returns its bottom.
fn note(ui: &mut Ui, x: f32, y: f32, width: f32, title: &str, lines: &[(&str, u32)], buttons: &[(String, Act, Kind, bool)]) -> f32 {
    let inner = width - 36.0;
    let mut h = 14.0;
    if !title.is_empty() {
        h += ui.g.para(title, F::Head, 0.0, 0.0, inner, TEXT, false) + 8.0;
    }
    for (s, _) in lines {
        h += ui.g.para(s, F::Body, 0.0, 0.0, inner, TEXT, false) + 6.0;
    }
    let rows = |ui: &Ui| {
        let (mut cx, mut n) = (0.0, 1.0);
        for b in buttons {
            let bw = ui.button_width(&b.0).min(inner);
            if cx + bw > inner + 0.5 {
                cx = 0.0;
                n += 1.0;
            }
            cx += bw + 10.0;
        }
        n
    };
    if !buttons.is_empty() {
        h += rows(ui) * 44.0 - 4.0;
    }
    h += 8.0;
    ui.card(r(x, y, width, h));
    let mut cy = y + 14.0;
    if !title.is_empty() {
        cy += ui.g.para(title, F::Head, x + 18.0, cy, inner, TEXT, true) + 8.0;
    }
    for (s, c) in lines {
        cy += ui.g.para(s, F::Body, x + 18.0, cy, inner, *c, true) + 6.0;
    }
    if !buttons.is_empty() {
        ui.row(x + 18.0, cy + 4.0, inner, buttons);
    }
    y + h
}

fn home(a: &App, ui: &mut Ui, x: f32, y: f32, width: f32) -> f32 {
    let mut y = heading(ui, "DaniOS", t(w::HOME_SUB), x, y, width);
    let g = ui.g;
    if a.root.is_none() {
        y = note(ui, x, y, width, "", &[(t(w::NO_FOLDER), WARN)], &[]) + 12.0;
    }
    // what is applied
    let open = a.open_changes();
    if open > 0 || a.desk.installed {
        let mut lines = vec![];
        let first;
        if open > 0 {
            let last = a.runs.iter().flatten().rev().find(|r| r.open() > 0);
            first = format!("{} {}{}", w::changes(open), t(w::NOT_UNDONE), last.map(|r| format!(" ({}, {})", profile_name(&r.profile), data::when(&r.id))).unwrap_or_default());
            lines.push((first.as_str(), TEXT));
        }
        if a.desk.installed {
            lines.push((t(w::APPLIED_DESK), TEXT));
        }
        let top = y;
        y = note(ui, x, y, width, t(w::APPLIED), &lines, &[(t(w::UNDO_ALL).to_string(), Act::AskUndo(None), Kind::Danger, true)]);
        ui.g.line(r(x, top, width, y - top), 14.0, WARN, 0.55, 1.0);
        y += 12.0;
    } else {
        let s = if a.runs.is_none() && a.root.is_some() { t(w::LOADING) } else { t(w::NOTHING_APPLIED) };
        y += g.para(s, F::Body, x, y, width, GOOD, true) + 12.0;
    }
    // the three choices
    let choices = [(Page::Optimize, ICONS[1], w::CHOICE_OPT, w::CHOICE_OPT_SUB), (Page::Desktop, ICONS[2], w::CHOICE_DESK, w::CHOICE_DESK_SUB), (Page::Iso, ICONS[4], w::CHOICE_ISO, w::CHOICE_ISO_SUB)];
    let side = width >= 640.0;
    let cw = if side { (width - 24.0) / 3.0 } else { width };
    let tx = if side { cw - 32.0 } else { cw - 82.0 };
    let tall = choices.iter().map(|c| g.para(t(c.2), F::Head, 0.0, 0.0, tx, TEXT, false) + 6.0 + g.para(t(c.3), F::Body, 0.0, 0.0, tx, MIST, false)).fold(0.0, f32::max);
    let ch = if side { tall + 76.0 } else { tall + 28.0 };
    for (i, c) in choices.iter().enumerate() {
        let q = if side { r(x + i as f32 * (cw + 12.0), y, cw, ch) } else { r(x, y + i as f32 * (ch + 10.0), cw, ch) };
        ui.choice(q, Act::Go(c.0), false);
        let (ix, iy, lx, ly) = if side { (q.x + 16.0, q.y + 16.0, q.x + 16.0, q.y + 60.0) } else { (q.x + 16.0, q.y + 14.0, q.x + 66.0, q.y + 14.0) };
        g.fill(r(ix, iy, 36.0, 36.0), 11.0, ACCENT, 0.25);
        g.text(c.1, F::Icon, r(ix, iy, 36.0, 36.0), TEXT, Align::Center);
        let h = g.para(t(c.2), F::Head, lx, ly, tx, TEXT, true);
        g.para(t(c.3), F::Body, lx, ly + h + 6.0, tx, MIST, true);
    }
    y += if side { ch + 14.0 } else { 3.0 * (ch + 10.0) + 4.0 };
    // this PC
    let p = &a.pc;
    let unknown = t(w::UNKNOWN);
    let or = |s: &str| if s.is_empty() { unknown.to_string() } else { s.to_string() };
    let items = [
        (w::WINDOWS, or(&p.windows)),
        (w::CPU, or(&p.cpu)),
        (w::GPU, or(&p.gpu)),
        (w::MEMORY, num(format!("{:.1} GB {} {:.1} GB", p.ram_used, t(w::OF), p.ram_total))),
        (w::PROCESSES, p.processes.to_string()),
    ];
    let label = 150.0f32.min(width * 0.3);
    let vw = width - label - 36.0;
    let heights: Vec<f32> = items.iter().map(|i| g.para(&i.1, F::Body, 0.0, 0.0, vw, TEXT, false).max(18.0) + 6.0).collect();
    let h = 50.0 + heights.iter().sum::<f32>() + 10.0;
    ui.card(r(x, y, width, h));
    g.text(t(w::THIS_PC), F::Head, r(x + 18.0, y + 12.0, width - 36.0, 24.0), TEXT, Align::Left);
    let mut cy = y + 46.0;
    for (i, (name, value)) in items.iter().enumerate() {
        g.para(t(*name), F::Body, x + 18.0, cy, label - 8.0, MIST, true);
        g.para(value, F::Body, x + 18.0 + label, cy, vw, TEXT, true);
        cy += heights[i];
    }
    y + h
}

fn risk(x: &Tweak) -> (&'static str, u32) {
    match x.risk.as_str() {
        "none" => (t(w::RISK_NONE), GOOD),
        "low" => (t(w::RISK_LOW), MIST),
        _ => (t(w::RISK_MEDIUM), WARN),
    }
}

/// One setting with its switch; returns the height.
fn tweak_row(ui: &mut Ui, x: f32, y: f32, width: f32, tw: &Tweak, i: usize, on: bool, seen: R) -> f32 {
    let g = ui.g;
    let inner = width - 92.0;
    let breaks = format!("{}: {}", t(w::MAY_BREAK), tw.breaks());
    let h1 = g.para(tw.title(), F::Bold, 0.0, 0.0, inner, TEXT, false);
    let h2 = g.para(tw.why(), F::Body, 0.0, 0.0, inner, MIST, false);
    let h3 = g.para(&breaks, F::Small, 0.0, 0.0, inner, MIST, false);
    let h = 12.0 + h1 + 4.0 + h2 + 4.0 + h3 + 8.0 + 20.0 + 10.0;
    let act = Act::Toggle(i);
    if y + h >= seen.y && y <= seen.bottom() {
        ui.card(r(x, y, width, h));
        let mut cy = y + 12.0;
        g.para(tw.title(), F::Bold, x + 16.0, cy, inner, TEXT, true);
        cy += h1 + 4.0;
        g.para(tw.why(), F::Body, x + 16.0, cy, inner, MIST, true);
        cy += h2 + 4.0;
        g.para(&breaks, F::Small, x + 16.0, cy, inner, MIST, true);
        cy += h3 + 8.0;
        let (name, ink) = risk(tw);
        let mut tx = x + 16.0;
        tx += ui.tag(tx, cy, name, ink) + 8.0;
        if tw.restart {
            tx += ui.tag(tx, cy, t(w::RESTART), MIST) + 8.0;
        }
        if !tw.apps.is_empty() {
            ui.tag(tx, cy, t(w::TAG_REMOVES), HOT);
        }
    }
    ui.switch(x + width - 58.0, y + 14.0, on, act);
    h
}

/// Another browser, and then Edge only where Windows allows it (optimizer\\browser.ps1).
fn browser_row(a: &App, ui: &mut Ui, x: f32, y: f32, width: f32) -> f32 {
    let g = ui.g;
    let inner = width - 36.0;
    let sub = g.para(t(w::BROWSER_SUB), F::Body, 0.0, 0.0, inner, MIST, false);
    let chips: Vec<_> = BROWSERS.iter().enumerate().map(|(i, b)| (b.to_string(), Act::Browser(i), if a.browser == i { Kind::Primary } else { Kind::Normal }, true)).collect();
    let h = 44.0 + sub + 10.0 + 34.0 + 12.0 + 34.0 + 14.0;
    ui.card(r(x, y, width, h));
    g.text(t(w::BROWSER), F::Head, r(x + 18.0, y + 10.0, inner, 24.0), TEXT, Align::Left);
    g.para(t(w::BROWSER_SUB), F::Body, x + 18.0, y + 38.0, inner, MIST, true);
    let mut cy = y + 44.0 + sub + 4.0;
    ui.row(x + 18.0, cy, inner, &chips);
    cy += 46.0;
    ui.switch(x + 18.0, cy + 7.0, a.remove_edge, Act::RemoveEdge);
    let bw = ui.button_width(t(w::INSTALL));
    g.text(t(w::ALSO_EDGE), F::Body, r(x + 70.0, cy, inner - 62.0 - bw, 34.0), TEXT, Align::Left);
    ui.button(r(x + width - 18.0 - bw, cy, bw, 34.0), t(w::INSTALL), Act::AskBrowser, Kind::Normal, a.root.is_some());
    y + h
}

fn optimize(a: &App, ui: &mut Ui, x: f32, y: f32, width: f32, view: R) -> f32 {
    let mut y = heading(ui, t(w::OPTIMIZE), t(w::OPT_SUB), x, y, width);
    let g = ui.g;
    let Some(tweaks) = &a.tweaks else {
        let s = a.list_error.as_deref().unwrap_or(if a.root.is_none() { t(w::NO_FOLDER) } else { t(w::LOADING) });
        return y + g.para(s, F::Body, x, y, width, if a.list_error.is_some() { HOT } else { MIST }, true);
    };
    // the two main choices are big, the other two smaller
    let cw = (width - 10.0) / 2.0;
    let tall = |i: usize| g.para(t(w::PROFILE_TEXT[i]), F::Body, 0.0, 0.0, cw - 28.0, MIST, false);
    for (row, pair) in [[3usize, 0], [1, 2]].into_iter().enumerate() {
        let big = row == 0;
        let th = tall(pair[0]).max(tall(pair[1]));
        let ch = if big { 40.0 + 28.0 + th + 34.0 } else { 38.0 + th + 28.0 };
        for (col, i) in pair.into_iter().enumerate() {
            let q = r(x + col as f32 * (cw + 10.0), y, cw, ch);
            ui.choice(q, Act::Profile(i), a.profile == i);
            g.text(t(w::PROFILE_NAMES[i]), if big { F::Title } else { F::Head }, r(q.x + 14.0, q.y + 8.0, cw - 28.0, if big { 32.0 } else { 24.0 }), TEXT, Align::Left);
            let mut ty = q.y + 36.0;
            if big {
                let (tag, ink) = if i == 3 { (w::WEAK, ACCENT) } else { (w::FEWEST, GOOD) };
                ui.tag(q.x + 14.0, q.y + 44.0, t(tag), if i == 3 { 0x9DB0FF } else { ink });
                ty = q.y + 72.0;
            }
            g.para(t(w::PROFILE_TEXT[i]), F::Body, q.x + 14.0, ty, cw - 28.0, MIST, true);
            let n = tweaks.iter().filter(|x| x.profiles[i]).count();
            let c: usize = tweaks.iter().filter(|x| x.profiles[i]).map(|x| x.actions).sum();
            g.text(&format!("{}, {}", w::settings(n), w::changes(c)), F::Small, r(q.x + 14.0, q.bottom() - 24.0, cw - 28.0, 16.0), TEXT, Align::Left);
        }
        y += ch + 10.0;
    }
    if a.desk.has_browser {
        y = browser_row(a, ui, x, y, width) + 10.0;
    }
    y += 4.0;
    // search
    let q = r(x, y, width.min(420.0), 36.0);
    g.fill(q, 18.0, TEXT, if ui.hot(&Act::Search) { 0.11 } else { 0.07 });
    g.text("\u{E721}", F::Icon, r(q.x + 8.0, q.y, 26.0, q.h), MIST, Align::Center);
    let s = if a.search.is_empty() { t(w::SEARCH).to_string() } else { format!("{}|", a.search) };
    g.text(&s, F::Body, r(q.x + 40.0, q.y, q.w - 76.0, q.h), if a.search.is_empty() { MIST } else { TEXT }, Align::Left);
    ui.ring(q, &Act::Search, 18.0);
    ui.hit(q, Act::Search);
    if !a.search.is_empty() {
        let c = r(q.x + q.w - 34.0, q.y + 4.0, 28.0, 28.0);
        g.text("\u{E711}", F::Icon, c, TEXT, Align::Center);
        ui.ring(c, &Act::ClearSearch, 14.0);
        ui.hit(c, Act::ClearSearch);
    }
    y += 46.0;
    if w::ro() && tweaks.iter().any(|x| x.ro.iter().any(|s| s.is_empty())) {
        y += g.para(t(w::ENGLISH_ONLY), F::Small, x, y, width, MIST, true) + 6.0;
    }
    let mut group = "";
    let mut any = false;
    for (i, tw) in tweaks.iter().enumerate() {
        if !a.shown(tw) {
            continue;
        }
        any = true;
        if tw.group != group {
            group = &tw.group;
            g.text(w::group(group), F::Head, r(x, y + 6.0, width, 28.0), TEXT, Align::Left);
            y += 40.0;
        }
        y += tweak_row(ui, x, y, width, tw, i, a.on.get(i) == Some(&true), view) + 8.0;
    }
    if !any {
        y += g.para(t(w::NO_MATCH), F::Body, x, y + 6.0, width, MIST, true) + 6.0;
    }
    y
}

fn apply_bar(a: &App, ui: &mut Ui, q: R) {
    let g = ui.g;
    g.fill(q, 0.0, NAV_BG, 0.85);
    let n = a.selected().count();
    let c: usize = a.selected().map(|x| x.actions).sum();
    let apply = t(w::APPLY);
    let preview = if a.previewing { t(w::LOADING) } else { t(w::PREVIEW) };
    let (aw, pw) = (ui.button_width(apply).max(130.0), ui.button_width(preview).max(130.0));
    let ax = q.x + q.w - PAD - aw;
    let px = ax - 10.0 - pw;
    let tw = px - q.x - PAD - 12.0;
    g.text(&format!("{}: {}", t(w::SELECTED), w::settings(n)), F::Bold, r(q.x + PAD, q.y + 12.0, tw, 22.0), TEXT, Align::Left);
    g.text(&w::changes(c), F::Small, r(q.x + PAD, q.y + 34.0, tw, 18.0), MIST, Align::Left);
    ui.button(r(px, q.y + 15.0, pw, 36.0), preview, Act::Preview, Kind::Normal, n > 0 && !a.previewing);
    ui.button(r(ax, q.y + 15.0, aw, 36.0), apply, Act::AskApply, Kind::Primary, n > 0);
}

fn desktop(a: &App, ui: &mut Ui, x: f32, y: f32, width: f32) -> f32 {
    let mut y = heading(ui, t(w::DESKTOP), t(w::DESK_SUB), x, y, width);
    let g = ui.g;
    let d = &a.desk;
    ui.tag(x, y, t(if d.installed { w::INSTALLED } else { w::NOT_INSTALLED }), if d.installed { GOOD } else { MIST });
    y += 30.0;
    g.text(t(w::LOOK), F::Head, r(x, y, width, 24.0), TEXT, Align::Left);
    y += 30.0;
    let n = if width >= 560.0 { 3 } else { 1 };
    let cw = (width.min(840.0) - 12.0 * (n - 1) as f32) / n as f32;
    let ch = 44.0 + w::LOOK_TEXT.iter().map(|s| g.para(t(*s), F::Body, 0.0, 0.0, cw - 28.0, MIST, false)).fold(0.0, f32::max) + 12.0;
    for i in 0..3 {
        let q = r(x + (i % n) as f32 * (cw + 12.0), y + (i / n) as f32 * (ch + 10.0), cw, ch);
        if d.has_look {
            ui.choice(q, Act::Look(i), a.look == i);
        } else {
            g.fill(q, 14.0, CARD, 0.45);
        }
        g.text(t(w::LOOK_NAMES[i]), F::Head, r(q.x + 14.0, q.y + 10.0, cw - 28.0, 24.0), if d.has_look { TEXT } else { MIST }, Align::Left);
        g.para(t(w::LOOK_TEXT[i]), F::Body, q.x + 14.0, q.y + 40.0, cw - 28.0, MIST, true);
    }
    y += (3 / n) as f32 * (ch + 10.0) + 2.0;
    if a.root.is_some() && !(d.has_look && d.has_no_tasks) {
        y += g.para(t(w::CHOICE_MISSING), F::Small, x, y, width, WARN, true) + 4.0;
    }
    y += 8.0;
    for (label, on, act, enabled) in [(w::TASK_MANAGER, a.tasks, Act::TaskManager, d.has_no_tasks), (w::AUTOSTART, a.autostart, Act::Autostart, true)] {
        if enabled {
            ui.switch(x, y + 2.0, on, act);
        } else {
            g.fill(r(x, y + 2.0, 40.0, 20.0), 10.0, TEXT, 0.06);
        }
        g.text(t(label), F::Body, r(x + 54.0, y, width - 54.0, 24.0), if enabled { TEXT } else { MIST }, Align::Left);
        y += 32.0;
    }
    y += 8.0;
    if d.elevated {
        y += g.para(t(elevated_text()), F::Body, x, y, width, WARN, true) + 10.0;
    } else if !d.has_dist && a.root.is_some() {
        y += g.para(t(w::NO_DIST), F::Body, x, y, width, WARN, true) + 10.0;
    }
    let mut buttons = vec![(t(if d.installed { w::UPDATE } else { w::INSTALL }).to_string(), Act::Install, Kind::Primary, d.has_dist && !d.elevated)];
    if d.installed {
        buttons.push((t(w::REMOVE).to_string(), Act::AskRemove, Kind::Danger, !d.elevated && a.root.is_some()));
    }
    y + ui.row(x, y, width, &buttons)
}

fn drivers(a: &App, ui: &mut Ui, x: f32, y: f32, width: f32, view: R) -> f32 {
    let mut y = heading(ui, t(w::DRIVERS), t(w::DRV_SUB), x, y, width);
    let ready = a.root.is_some() && !a.drivers_busy;
    y += ui.row(x, y, width, &[(t(w::DRV_CHECK).to_string(), Act::DriversCheck, Kind::Primary, ready), (t(w::DRV_INSTALL).to_string(), Act::AskDrivers, Kind::Normal, ready && a.drivers.is_some())]) + 14.0;
    let g = ui.g;
    let text = a.drivers.clone().unwrap_or_else(|| t(if a.drivers_busy { w::DRV_ASKING } else { w::DRV_HINT }).to_string());
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end()).filter(|l| !l.is_empty()).collect();
    let inner = width - 36.0;
    let mut body = lines.join("\n");
    if a.drivers_busy && a.drivers.is_some() {
        body = format!("{body}\n{}", t(w::DRV_ASKING));
    }
    let h = g.para(&body, F::Body, 0.0, 0.0, inner, TEXT, false) + 28.0;
    ui.card(r(x, y, width, h));
    if y + h >= view.y && y <= view.bottom() {
        g.para(&body, F::Body, x + 18.0, y + 14.0, inner, if a.drivers.is_some() { TEXT } else { MIST }, true);
    }
    y += h + 16.0;
    y += g.para(t(w::DRV_MAKERS), F::Body, x, y, width, MIST, true) + 10.0;
    let links: Vec<_> = LINKS.iter().enumerate().map(|(i, l)| (format!("{}  \u{2197}", l.0), Act::Link(i), Kind::Normal, true)).collect();
    y + ui.row(x, y, width, &links)
}

/// Chips of which one is chosen; returns the height used.
fn chips(ui: &mut Ui, x: f32, y: f32, width: f32, items: &[(String, Act, bool)]) -> f32 {
    let list: Vec<_> = items.iter().map(|i| (i.0.clone(), i.1.clone(), if i.2 { Kind::Primary } else { Kind::Normal }, true)).collect();
    ui.row(x, y, width, &list)
}

fn iso(a: &App, ui: &mut Ui, x: f32, y: f32, width: f32) -> f32 {
    let mut y = heading(ui, t(w::ISO), t(w::ISO_SUB), x, y, width);
    let g = ui.g;
    for (title, value, act) in [(w::ISO_SOURCE, &a.iso, Act::PickIso), (w::ISO_TARGET, &a.out, Act::PickOut)] {
        let bw = ui.button_width(t(w::CHOOSE));
        ui.card(r(x, y, width, 62.0));
        g.text(t(title), F::Bold, r(x + 16.0, y + 9.0, width - bw - 48.0, 22.0), TEXT, Align::Left);
        g.text(if value.is_empty() { t(w::NOT_CHOSEN) } else { value }, F::Body, r(x + 16.0, y + 32.0, width - bw - 48.0, 20.0), MIST, Align::Left);
        ui.button(r(x + width - bw - 14.0, y + 14.0, bw, 34.0), t(w::CHOOSE), act, Kind::Normal, true);
        y += 70.0;
    }
    y += 6.0;
    g.text(t(w::EDITION), F::Head, r(x, y, width, 24.0), TEXT, Align::Left);
    y += 30.0;
    let ed: Vec<_> = EDITIONS.iter().enumerate().map(|(i, e)| (e.trim_start_matches("Windows 11 ").to_string(), Act::Edition(i), a.edition == i)).collect();
    y += chips(ui, x, y, width, &ed) + 12.0;
    g.text(t(w::PROFILE), F::Head, r(x, y, width, 24.0), TEXT, Align::Left);
    y += 30.0;
    let pr: Vec<_> = (0..4).map(|i| (t(w::PROFILE_NAMES[i]).to_string(), Act::IsoProfile(i), a.iso_profile == i)).collect();
    y += chips(ui, x, y, width, &pr) + 6.0;
    y += g.para(t(w::PROFILE_TEXT[a.iso_profile]), F::Body, x, y, width, MIST, true) + 14.0;
    if !a.iso_ready() {
        y += g.para(t(w::ISO_NEED), F::Body, x, y, width, WARN, true) + 10.0;
    }
    let ready = a.iso_ready() && a.root.is_some();
    if a.iso_blocked() {
        y += g.para(t(w::ISO_DEV), F::Body, x, y, width, WARN, true) + 10.0;
    }
    y += ui.row(x, y, width, &[(t(w::ISO_CHECK).to_string(), Act::IsoCheck, Kind::Normal, ready), (t(w::ISO_BUILD).to_string(), Act::AskIso, Kind::Primary, ready && !a.iso_blocked())]) + 14.0;
    y + g.para(t(w::ISO_PREVIEW), F::Small, x, y, width, MIST, true)
}

fn undo(a: &App, ui: &mut Ui, x: f32, y: f32, width: f32) -> f32 {
    let mut y = heading(ui, t(w::UNDO), t(w::UNDO_SUB), x, y, width);
    let g = ui.g;
    if a.open_changes() > 0 || a.desk.installed {
        y += ui.row(x, y, width, &[(t(w::UNDO_ALL).to_string(), Act::AskUndo(None), Kind::Danger, a.root.is_some())]) + 14.0;
    }
    match &a.runs {
        None => y += g.para(t(w::LOADING), F::Body, x, y, width, MIST, true) + 12.0,
        Some(v) if v.is_empty() => y += g.para(t(w::NO_RUNS), F::Body, x, y, width, MIST, true) + 12.0,
        Some(v) => {
            for run in v.iter().rev() {
                let bw = ui.button_width(t(w::UNDO_ONE));
                ui.card(r(x, y, width, 62.0));
                g.text(&format!("{}   {}", data::when(&run.id), profile_name(&run.profile)), F::Bold, r(x + 16.0, y + 9.0, width - bw - 48.0, 22.0), TEXT, Align::Left);
                let mut s = w::changes(run.changes);
                if run.undone > 0 {
                    s += &format!(", {} {}", run.undone, t(w::RUN_UNDONE));
                }
                if run.failed > 0 {
                    s += &format!(", {} {}", run.failed, t(w::RUN_FAILED));
                }
                g.text(&s, F::Body, r(x + 16.0, y + 32.0, width - bw - 48.0, 20.0), MIST, Align::Left);
                if run.open() > 0 {
                    ui.button(r(x + width - bw - 14.0, y + 14.0, bw, 34.0), t(w::UNDO_ONE), Act::AskUndo(Some(run.id.clone())), Kind::Normal, a.root.is_some());
                } else {
                    g.text(t(w::ALL_UNDONE), F::Body, r(x + width - 140.0, y, 124.0, 62.0), GOOD, Align::Right);
                }
                y += 70.0;
            }
        }
    }
    y += 8.0;
    let ready = a.root.is_some() && !a.measuring;
    let buttons = [(t(w::MEASURE_BEFORE).to_string(), Act::Measure(false), Kind::Normal, ready), (t(w::MEASURE_AFTER).to_string(), Act::Measure(true), Kind::Normal, ready)];
    y = note(ui, x, y, width, t(w::MEASURE), &[(t(if a.measuring { w::MEASURING } else { w::MEASURE_SUB }), MIST)], &buttons);
    if a.measured.iter().any(|m| m.is_some()) {
        y += 10.0;
        let h = 40.0 + w::METRICS.len() as f32 * 24.0 + 10.0;
        ui.card(r(x, y, width, h));
        let col = (width * 0.18).min(120.0);
        let (bx, ax) = (x + width - 2.0 * col - 16.0, x + width - col - 16.0);
        g.text(t(w::BEFORE), F::Bold, r(bx, y + 10.0, col, 22.0), TEXT, Align::Right);
        g.text(t(w::AFTER), F::Bold, r(ax, y + 10.0, col, 22.0), TEXT, Align::Right);
        for (i, (key, name)) in w::METRICS.iter().enumerate() {
            let cy = y + 40.0 + i as f32 * 24.0;
            g.text(t(*name), F::Body, r(x + 16.0, cy, bx - x - 24.0, 22.0), MIST, Align::Left);
            for (m, cx) in a.measured.iter().zip([bx, ax]) {
                let v = m.as_ref().and_then(|m| m.num(key)).map(|v| num(format!("{v}"))).unwrap_or_else(|| "-".into());
                g.text(&v, F::Body, r(cx, cy, col, 22.0), TEXT, Align::Right);
            }
        }
        y += h;
    }
    y
}

// ---------------------------------------------------------------- the window on top

/// Draws the middle part of a dialog at (x, y); returns its height.
fn body(a: &App, ui: &mut Ui, x: f32, y: f32, width: f32) -> f32 {
    let g = ui.g;
    let start = y;
    let mut y = y;
    let say = |y: &mut f32, s: &str, f: F, c: u32| *y += g.para(s, f, x, *y, width, c, true) + 8.0;
    match &a.overlay {
        Some(Overlay::Ask(Ask::Apply)) => {
            say(&mut y, t(w::CONFIRM_APPLY_SUB), F::Body, MIST);
            let n = a.selected().count();
            let c: usize = a.selected().map(|x| x.actions).sum();
            say(&mut y, &format!("{}: {}, {}", t(w::SELECTED), w::settings(n), w::changes(c)), F::Bold, TEXT);
            // the restore point
            let (s, ink) = match a.restore {
                Some(true) => (w::RESTORE_ON, GOOD),
                Some(false) => (w::RESTORE_OFF, WARN),
                None => (w::RESTORE_UNKNOWN, WARN),
            };
            say(&mut y, t(s), F::Body, ink);
            if a.restore == Some(false) {
                y += ui.row(x, y, width, &[(t(w::RESTORE_OPEN).to_string(), Act::Protection, Kind::Normal, true)]) + 10.0;
            }
            // medium risk settings of the profile, each can still be left out
            let medium: Vec<(usize, &Tweak)> = a.tweaks.iter().flatten().enumerate().filter(|(i, x)| x.risk == "medium" && (x.profiles[a.profile] || a.on.get(*i) == Some(&true))).collect();
            if !medium.is_empty() {
                y += 6.0;
                say(&mut y, t(w::MEDIUM_SWITCH), F::Head, WARN);
                for (i, tw) in &medium {
                    let top = y;
                    let h1 = g.para(tw.title(), F::Bold, x, y, width - 56.0, TEXT, true);
                    let h2 = g.para(&format!("{}: {}", t(w::MAY_BREAK), tw.breaks()), F::Small, x, y + h1 + 2.0, width - 56.0, MIST, true);
                    ui.switch(x + width - 42.0, top + 2.0, a.on.get(*i) == Some(&true), Act::Toggle(*i));
                    y += h1 + 2.0 + h2 + 12.0;
                }
            }
            let apps: Vec<&str> = a.selected().flat_map(|x| x.apps.iter().map(|s| s.as_str())).collect();
            if !apps.is_empty() {
                y += 6.0;
                say(&mut y, t(w::APPS_LIST), F::Head, HOT);
                say(&mut y, &apps.join(", "), F::Body, TEXT);
                say(&mut y, t(w::APPS_NOTE), F::Small, MIST);
            }
            if medium.is_empty() && apps.is_empty() {
                say(&mut y, t(w::NONE_MEDIUM), F::Body, MIST);
            }
            if a.selected().any(|x| x.restart) {
                say(&mut y, t(w::RESTART_NOTE), F::Small, MIST);
            }
        }
        Some(Overlay::Ask(Ask::Undo(id))) => {
            say(&mut y, t(w::CONFIRM_UNDO_SUB), F::Body, MIST);
            let changes = match id {
                Some(id) => a.runs.iter().flatten().filter(|r| &r.id == id).map(|r| r.open()).sum(),
                None => a.open_changes(),
            };
            if changes > 0 {
                say(&mut y, &w::changes(changes), F::Bold, TEXT);
            }
            if id.is_none() && a.desk.installed {
                say(&mut y, t(if a.desk.elevated { elevated_text() } else { w::CONFIRM_UNDO_DESK }), F::Body, TEXT);
            }
        }
        Some(Overlay::Ask(Ask::Remove)) => say(&mut y, t(w::CONFIRM_REMOVE_SUB), F::Body, MIST),
        Some(Overlay::Ask(Ask::Browser)) => {
            say(&mut y, BROWSERS[a.browser.min(2)], F::Bold, TEXT);
            say(&mut y, t(w::BROWSER_CONFIRM_SUB), F::Body, MIST);
            if a.remove_edge {
                say(&mut y, t(w::BROWSER_EDGE_NOTE), F::Body, WARN);
            }
        }
        Some(Overlay::Ask(Ask::Drivers)) => say(&mut y, t(w::DRV_CONFIRM_SUB), F::Body, MIST),
        Some(Overlay::Ask(Ask::Iso)) => {
            say(&mut y, t(w::ISO_CONFIRM_SUB), F::Body, MIST);
            say(&mut y, &format!("{}\n\u{2192} {}", a.iso, a.out), F::Body, TEXT);
            say(&mut y, &format!("{}, {}", EDITIONS[a.edition.min(EDITIONS.len() - 1)], t(w::PROFILE_NAMES[a.iso_profile])), F::Bold, TEXT);
        }
        Some(Overlay::Preview(p)) => preview(p, a.tweaks.as_deref().unwrap_or_default(), &mut y, g, x, width),
        Some(Overlay::Progress(p)) => progress(p, ui, &mut y, x, width),
        None => {}
    }
    y - start
}

fn preview(p: &Preview, tweaks: &[Tweak], y: &mut f32, g: &Gfx, x: f32, width: f32) {
    let mut say = |s: &str, f: F, c: u32, gap: f32| *y += g.para(s, f, x, *y, width, c, true) + gap;
    if p.total == 0 {
        say(t(w::PREVIEW_NONE), F::Body, GOOD, 8.0);
    } else {
        say(&format!("{} {}", w::changes(p.total), t(w::PREVIEW_WOULD)), F::Head, TEXT, 12.0);
    }
    for plan in &p.plans {
        // the script prints English; its title finds the Romanian texts
        let known = tweaks.iter().find(|x| x.title == plan.title);
        say(&format!("{}  ({})", known.map(|x| x.title()).unwrap_or(&plan.title), plan.changes.len()), F::Bold, TEXT, 2.0);
        say(&format!("{}: {}", t(w::MAY_BREAK), known.map(|x| x.breaks()).unwrap_or(&plan.breaks)), F::Small, MIST, 2.0);
        for c in &plan.changes {
            say(c, F::Small, ACCENT, 1.0);
        }
        say(" ", F::Small, MIST, 0.0);
    }
    say(t(w::PREVIEW_ADMIN), F::Small, MIST, 4.0);
}

fn progress(p: &Progress, ui: &mut Ui, y: &mut f32, x: f32, width: f32) {
    let g = ui.g;
    let say = |y: &mut f32, s: &str, f: F, c: u32| *y += g.para(s, f, x, *y, width, c, true) + 8.0;
    match &p.end {
        None => say(y, t(w::WORKING), F::Bold, ACCENT),
        Some(End::Declined) => say(y, t(w::DECLINED), F::Bold, WARN),
        Some(End::Error(e)) => say(y, &format!("{}: {e}", t(w::START_FAILED)), F::Bold, HOT),
        Some(End::Code(CHANGED)) if p.task.needs_admin() => say(y, t(w::CHANGED_FILES), F::Bold, HOT),
        Some(End::Code(4)) if matches!(p.task, Task::Browser { .. }) => say(y, t(w::EDGE_STAYS), F::Bold, WARN),
        Some(End::Code(_)) => say(y, t(if p.problems { w::FAILED } else { w::DONE }), F::Head, if p.problems { WARN } else { GOOD }),
    }
    // the last lines are enough on screen
    let lines: Vec<&str> = p.text.split(['\n', '\u{c}']).map(|l| l.trim_end()).filter(|l| !l.is_empty()).collect();
    let tail = lines[lines.len().saturating_sub(150)..].join("\n");
    if !tail.is_empty() {
        say(y, &tail, F::Small, MIST);
    }
    match &p.checked {
        Some(Checked::Waiting) => say(y, t(w::CHECKING), F::Bold, ACCENT),
        Some(Checked::Nothing) => say(y, t(w::CHECK_NONE), F::Bold, TEXT),
        Some(Checked::Run(_, ok, all, features)) => {
            let good = ok == all;
            say(y, &format!("{}: {ok} {} {all}", t(w::CHECKED), t(w::OF)), F::Bold, if good { GOOD } else { WARN });
            if !good {
                say(y, t(if all - ok <= *features { w::CHECK_FEATURES } else { w::CHECK_MISSING }), F::Body, MIST);
            }
            if matches!(p.task, Task::Apply { .. }) {
                say(y, t(w::RESTART_NOTE), F::Small, MIST);
            }
        }
        None => {}
    }
}

fn overlay(a: &mut App, ui: &mut Ui, width: f32, height: f32) {
    let g = ui.g;
    g.fill(r(0.0, 0.0, width, height), 0.0, 0x000000, 0.62);
    let (title, mut buttons): (&str, Vec<(String, Act, Kind, bool)>) = match &a.overlay {
        Some(Overlay::Ask(k)) => {
            let (title, yes, kind) = match k {
                Ask::Apply => (w::CONFIRM_APPLY, w::YES_APPLY, Kind::Primary),
                Ask::Undo(_) => (w::CONFIRM_UNDO, w::YES_UNDO, Kind::Primary),
                Ask::Remove => (w::CONFIRM_REMOVE, w::YES_REMOVE, Kind::Danger),
                Ask::Browser => (w::BROWSER_CONFIRM, w::YES_INSTALL, Kind::Primary),
                Ask::Drivers => (w::DRV_CONFIRM, w::YES_INSTALL, Kind::Primary),
                Ask::Iso => (w::ISO_CONFIRM, w::YES_BUILD, Kind::Primary),
            };
            let enabled = *k != Ask::Apply || a.selected().next().is_some();
            (t(title), vec![(t(w::CANCEL).to_string(), Act::Close, Kind::Normal, true), (t(yes).to_string(), Act::Yes, kind, enabled)])
        }
        Some(Overlay::Preview(_)) => (t(w::PREVIEW_TITLE), vec![(t(w::CLOSE).to_string(), Act::Close, Kind::Primary, true)]),
        Some(Overlay::Progress(p)) => {
            let mut b = vec![];
            if let Some(Checked::Run(id, _, all, _)) = &p.checked {
                if *all > 0 {
                    b.push((t(w::UNDO_THESE).to_string(), Act::AskUndo(Some(id.clone())), Kind::Danger, true));
                }
            }
            b.push((t(w::CLOSE).to_string(), Act::Close, Kind::Primary, p.end.is_some()));
            (p.title, b)
        }
        None => return,
    };
    let pw = (width - 40.0).min(680.0);
    let px = (width - pw) / 2.0;
    let inner = pw - 48.0;
    let bh = 58.0 + 66.0;
    // once to measure (outside the window), once to draw
    let keep = ui.hits.len();
    let h = body(a, ui, px + 24.0, height + 4000.0, inner);
    ui.hits.truncate(keep);
    let ph = (h + bh).clamp(200.0, height - 32.0);
    let py = (height - ph) / 2.0;
    g.fill(r(px, py, pw, ph), 16.0, DIALOG, 1.0);
    g.line(r(px, py, pw, ph), 16.0, TEXT, 0.12, 1.0);
    g.text(title, F::Head, r(px + 24.0, py + 14.0, inner, 30.0), TEXT, Align::Left);
    let view = r(px, py + 54.0, pw, ph - bh);
    a.overlay_over = (h - view.h).max(0.0);
    if a.follow {
        a.overlay_scroll = a.overlay_over;
    }
    a.overlay_scroll = a.overlay_scroll.clamp(0.0, a.overlay_over);
    ui.clip = Some(view);
    unsafe { g.rt.PushAxisAlignedClip(&view.d2(), D2D1_ANTIALIAS_MODE_ALIASED) };
    body(a, ui, px + 24.0, view.y - a.overlay_scroll, inner);
    unsafe { g.rt.PopAxisAlignedClip() };
    ui.clip = None;
    scrollbar(g, view, a.overlay_scroll, a.overlay_over);
    let mut bx = px + pw - 24.0;
    buttons.reverse();
    for (label, act, kind, enabled) in buttons {
        let bw = ui.button_width(&label).max(110.0);
        bx -= bw;
        ui.button(r(bx, py + ph - 52.0, bw, 36.0), &label, act, kind, enabled);
        bx -= 10.0;
    }
}
