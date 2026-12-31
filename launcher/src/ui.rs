//! Drawing with Direct2D and DirectWrite: shapes, texts and the few controls.
use crate::app::Act;
use windows::core::{w, Interface, Result, PCWSTR};
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::DirectWrite::*;

pub const PANE: [u32; 2] = [0x131933, 0x0E1225];
pub const NAV_BG: u32 = 0x0B0E1E;
pub const CARD: u32 = 0x1C2445;
pub const CARD_HOVER: u32 = 0x232C54;
pub const DIALOG: u32 = 0x192040;
pub const ACCENT: u32 = 0x6480F0;
pub const TEXT: u32 = 0xFFFFFF;
pub const MIST: u32 = 0xA3ABC4;
pub const GOOD: u32 = 0x6FD6A0;
pub const WARN: u32 = 0xF7B955;
pub const HOT: u32 = 0xFF7B7B;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}
impl R {
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn d2(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
}

#[derive(Clone, Copy)]
pub enum F {
    Title,
    Head,
    Body,
    Bold,
    Small,
    Icon,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Gfx {
    pub rt: ID2D1RenderTarget,
    br: ID2D1SolidColorBrush,
    dw: IDWriteFactory,
    fonts: Vec<IDWriteTextFormat>,
}

fn colour(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let f = |s: u32| ((rgb >> s) & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: f(16), g: f(8), b: f(0), a }
}

impl Gfx {
    pub fn new<T: Interface>(target: &T) -> Result<Gfx> {
        unsafe {
            let rt: ID2D1RenderTarget = target.cast()?;
            let br = rt.CreateSolidColorBrush(&colour(TEXT, 1.0), None)?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let make = |family: PCWSTR, weight: DWRITE_FONT_WEIGHT, size: f32| -> Result<IDWriteTextFormat> { dw.CreateTextFormat(family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us")) };
            let (ui, display, icons) = (w!("Segoe UI Variable Text"), w!("Segoe UI Variable Display"), w!("Segoe Fluent Icons"));
            let (n, b) = (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD);
            let fonts = vec![make(display, DWRITE_FONT_WEIGHT_BOLD, 24.0)?, make(ui, b, 16.0)?, make(ui, n, 13.5)?, make(ui, b, 13.5)?, make(ui, n, 12.0)?, make(icons, n, 15.0)?];
            Ok(Gfx { rt, br, dw, fonts })
        }
    }
    fn brush(&self, rgb: u32, a: f32) -> &ID2D1SolidColorBrush {
        unsafe { self.br.SetColor(&colour(rgb, a)) };
        &self.br
    }
    pub fn fill(&self, q: R, radius: f32, rgb: u32, a: f32) {
        unsafe { self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.d2(), radiusX: radius, radiusY: radius }, self.brush(rgb, a)) }
    }
    pub fn line(&self, q: R, radius: f32, rgb: u32, a: f32, width: f32) {
        unsafe { self.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.d2(), radiusX: radius, radiusY: radius }, self.brush(rgb, a), width, None) }
    }
    pub fn background(&self, w: f32, h: f32) {
        unsafe {
            self.rt.Clear(Some(&colour(PANE[1], 1.0)));
            let stops = [D2D1_GRADIENT_STOP { position: 0.0, color: colour(PANE[0], 1.0) }, D2D1_GRADIENT_STOP { position: 1.0, color: colour(PANE[1], 1.0) }];
            if let Ok(s) = self.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
                let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: D2D_POINT_2F { x: 0.0, y: 0.0 }, endPoint: D2D_POINT_2F { x: 0.0, y: h } };
                if let Ok(b) = self.rt.CreateLinearGradientBrush(&p, None, &s) {
                    self.rt.FillRectangle(&r(0.0, 0.0, w, h).d2(), &b);
                }
            }
        }
    }
    fn layout(&self, s: &str, f: F, width: f32, wrap: bool) -> Option<IDWriteTextLayout> {
        unsafe {
            let u: Vec<u16> = s.encode_utf16().collect();
            let l = self.dw.CreateTextLayout(&u, &self.fonts[f as usize], width.max(1.0), 100000.0).ok()?;
            if !wrap {
                let _ = l.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                if let Ok(sign) = self.dw.CreateEllipsisTrimmingSign(&self.fonts[f as usize]) {
                    let _ = l.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign);
                }
            }
            Some(l)
        }
    }
    fn metrics(l: &IDWriteTextLayout) -> (f32, f32) {
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            let _ = l.GetMetrics(&mut m);
        }
        (m.widthIncludingTrailingWhitespace, m.height)
    }
    /// Width of one line.
    pub fn width(&self, s: &str, f: F) -> f32 {
        self.layout(s, f, 100000.0, false).map(|l| Self::metrics(&l).0).unwrap_or(0.0)
    }
    /// One line, centred in the height of the box, with dots if it does not fit.
    pub fn text(&self, s: &str, f: F, q: R, rgb: u32, al: Align) {
        let Some(l) = self.layout(s, f, q.w, false) else { return };
        unsafe {
            let _ = l.SetTextAlignment(match al {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let h = Self::metrics(&l).1;
            self.rt.DrawTextLayout(D2D_POINT_2F { x: q.x, y: q.y + (q.h - h) / 2.0 }, &l, self.brush(rgb, 1.0), D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
    }
    /// Text on as many lines as it needs; returns the height. `draw` = false only measures.
    pub fn para(&self, s: &str, f: F, x: f32, y: f32, w: f32, rgb: u32, draw: bool) -> f32 {
        let Some(l) = self.layout(s, f, w, true) else { return 0.0 };
        let h = Self::metrics(&l).1;
        if draw {
            unsafe { self.rt.DrawTextLayout(D2D_POINT_2F { x, y }, &l, self.brush(rgb, 1.0), D2D1_DRAW_TEXT_OPTIONS_NONE) };
        }
        h
    }
}

/// Something that can be clicked or reached with Tab.
#[derive(Clone, Debug)]
pub struct Hit {
    pub r: R,
    pub a: Act,
    /// the part of the window that cuts it off, when it scrolls
    pub clip: Option<R>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Normal,
    Danger,
}

/// One picture being drawn.
pub struct Ui<'a> {
    pub g: &'a Gfx,
    pub hits: Vec<Hit>,
    pub hover: Option<Act>,
    pub focus: Option<Act>,
    pub clip: Option<R>,
}

impl Ui<'_> {
    pub fn hit(&mut self, q: R, a: Act) {
        self.hits.push(Hit { r: q, a, clip: self.clip });
    }
    pub fn hot(&self, a: &Act) -> bool {
        self.hover.as_ref() == Some(a)
    }
    /// The white ring around what the keyboard is on.
    pub fn ring(&self, q: R, a: &Act, radius: f32) {
        if self.focus.as_ref() == Some(a) {
            self.g.line(r(q.x - 2.0, q.y - 2.0, q.w + 4.0, q.h + 4.0), radius + 2.0, TEXT, 0.9, 1.5);
        }
    }
    pub fn button_width(&self, label: &str) -> f32 {
        (self.g.width(label, F::Bold) + 36.0).max(96.0)
    }
    pub fn button(&mut self, q: R, label: &str, a: Act, kind: Kind, enabled: bool) {
        let hot = enabled && self.hot(&a);
        let (rgb, alpha) = match kind {
            Kind::Primary => (ACCENT, if hot { 1.0 } else { 0.9 }),
            Kind::Normal => (TEXT, if hot { 0.17 } else { 0.09 }),
            Kind::Danger => (HOT, if hot { 0.34 } else { 0.22 }),
        };
        self.g.fill(q, 8.0, rgb, if enabled { alpha } else { alpha * 0.3 });
        self.g.text(label, F::Bold, q, if enabled { TEXT } else { MIST }, Align::Center);
        if enabled {
            self.ring(q, &a, 8.0);
            self.hit(q, a);
        }
    }
    /// An on/off switch, 40 by 20.
    pub fn switch(&mut self, x: f32, y: f32, on: bool, a: Act) {
        let q = r(x, y, 40.0, 20.0);
        if on {
            self.g.fill(q, 10.0, ACCENT, 1.0);
            self.g.fill(r(x + 23.0, y + 3.0, 14.0, 14.0), 7.0, TEXT, 1.0);
        } else {
            self.g.fill(q, 10.0, TEXT, 0.08);
            self.g.line(q, 10.0, MIST, 0.8, 1.0);
            self.g.fill(r(x + 4.0, y + 4.0, 12.0, 12.0), 6.0, MIST, 1.0);
        }
        self.ring(q, &a, 10.0);
        self.hit(q, a);
    }
    /// A card that is a button; `on` marks the chosen one.
    pub fn choice(&mut self, q: R, a: Act, on: bool) {
        self.g.fill(q, 14.0, if self.hot(&a) { CARD_HOVER } else { CARD }, 1.0);
        if on {
            self.g.fill(q, 14.0, ACCENT, 0.22);
            self.g.line(q, 14.0, ACCENT, 1.0, 2.0);
        }
        self.ring(q, &a, 14.0);
        self.hit(q, a);
    }
    pub fn card(&self, q: R) {
        self.g.fill(q, 14.0, CARD, 1.0);
    }
    /// A small rounded label; returns its width.
    pub fn tag(&self, x: f32, y: f32, s: &str, rgb: u32) -> f32 {
        let w = self.g.width(s, F::Small) + 16.0;
        self.g.fill(r(x, y, w, 20.0), 10.0, rgb, 0.18);
        self.g.text(s, F::Small, r(x, y, w, 20.0), rgb, Align::Center);
        w
    }
    /// Buttons of one row that move to the next line when they do not fit; returns the height used.
    pub fn row(&mut self, x: f32, y: f32, w: f32, items: &[(String, Act, Kind, bool)]) -> f32 {
        let (mut cx, mut cy) = (x, y);
        for (label, a, kind, enabled) in items {
            let bw = self.button_width(label).min(w);
            if cx + bw > x + w + 0.5 {
                cx = x;
                cy += 44.0;
            }
            self.button(r(cx, cy, bw, 34.0), label, a.clone(), *kind, *enabled);
            cx += bw + 10.0;
        }
        cy + 34.0 - y
    }
}
