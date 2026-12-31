//! Dessin Direct2D / DirectWrite dans une image mémoire. Coordonnées logiques (96 ppp).
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use windows::core::{Result, BOOL, HSTRING};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rc {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn rc(x: f32, y: f32, w: f32, h: f32) -> Rc {
    Rc { x, y, w, h }
}

impl Rc {
    pub fn r(&self) -> f32 {
        self.x + self.w
    }
    pub fn b(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn has(&self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.0 < self.r() && p.1 >= self.y && p.1 < self.b()
    }
    pub fn inset(&self, d: f32) -> Rc {
        rc(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.r(), bottom: self.b() }
    }
}

pub type Color = D2D1_COLOR_F;

pub fn rgb(hex: &str) -> (u8, u8, u8) {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0x8DBF67);
    ((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub fn col(hex: &str, alpha: f32) -> Color {
    let (r, g, b) = rgb(hex);
    Color { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: alpha }
}

pub struct Theme {
    pub bg: &'static str,
    pub card: &'static str,
    pub field: &'static str,
    pub hover: &'static str,
    pub line: &'static str,
    pub text: &'static str,
    pub muted: &'static str,
    pub zone: &'static str,
    pub ink: &'static str,
}

pub const DARK: Theme = Theme { bg: "#171A18", card: "#1F2421", field: "#2A302C", hover: "#333A35",
    line: "#363E38", text: "#E9EDE7", muted: "#99A49B", zone: "#131714", ink: "#FFFFFF" };
pub const LIGHT: Theme = Theme { bg: "#F1F3EE", card: "#FFFFFF", field: "#E8EBE4", hover: "#DCE1D7",
    line: "#D3D9CE", text: "#1D231F", muted: "#626D64", zone: "#F7F9F4", ink: "#000000" };

pub fn theme(name: &str) -> &'static Theme {
    if name == "light" { &LIGHT } else { &DARK }
}

pub fn on_accent(accent: &str) -> &'static str {
    let (r, g, b) = rgb(accent);
    let light = (r.max(g).max(b) as u32 + r.min(g).min(b) as u32) / 2;
    if light > 115 { "#10140F" } else { "#FFFFFF" }
}

/// Image 32 bits partagée entre GDI et Direct2D.
pub struct Surface {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    pub w: i32,
    pub h: i32,
}

impl Surface {
    pub fn new(w: i32, h: i32) -> Result<Surface> {
        let (w, h) = (w.max(1), h.max(1));
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let old = SelectObject(dc, bmp.into());
            Ok(Surface { dc, bmp, old, w, h })
        }
    }
}

#[cfg(test)]
impl Surface {
    /// Enregistre l'image au format BMP, pour contrôler le rendu sans rien afficher.
    pub fn save(&self, path: &str) {
        let n = self.w * self.h * 4;
        let mut px = vec![0u8; n as usize];
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: self.w, biHeight: -self.h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        unsafe { GetDIBits(self.dc, self.bmp, 0, self.h as u32, Some(px.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS); }
        let mut out = b"BM".to_vec();
        [54 + n, 0, 54, 40, self.w, -self.h, 1 | 32 << 16, 0, n, 0, 0, 0, 0].iter().for_each(|v: &i32| out.extend(v.to_le_bytes()));
        out.extend(px);
        std::fs::write(path, out).unwrap();
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font {
    Body,
    Strong,
    Title,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Gfx {
    factory: ID2D1Factory,
    rt: ID2D1DCRenderTarget,
    dw: IDWriteFactory,
    formats: RefCell<HashMap<(Font, &'static str, &'static str), (IDWriteTextFormat, IDWriteInlineObject)>>,
    /// Police du skin en cours, pour le texte courant ; vide : celle de Windows.
    family: Cell<&'static str>,
    round: ID2D1StrokeStyle,
    scale: Cell<f32>,
}

impl Gfx {
    pub fn new() -> Result<Gfx> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let rt = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            })?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let round = factory.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, ..Default::default()
            }, None)?;
            Ok(Gfx { factory, rt, dw, formats: Default::default(), family: Cell::new(""), round, scale: Cell::new(1.0) })
        }
    }

    fn format(&self, font: Font) -> Option<(IDWriteTextFormat, IDWriteInlineObject)> {
        let skin = if matches!(font, Font::Body | Font::Strong) { self.family.get() } else { "" };
        // La langue guide le choix de la police de secours : sans elle, le chinois sort en glyphes japonais.
        let locale = crate::lang::locale();
        if let Some(f) = self.formats.borrow().get(&(font, skin, locale)) {
            return Some(f.clone());
        }
        let (name, weight, size) = match font {
            Font::Body => ("Segoe UI Variable Text", DWRITE_FONT_WEIGHT_NORMAL, 13.0),
            Font::Strong => ("Segoe UI Variable Text", DWRITE_FONT_WEIGHT_SEMI_BOLD, 13.0),
            Font::Title => ("Segoe UI Variable Display", DWRITE_FONT_WEIGHT_SEMI_BOLD, 24.0),
        };
        unsafe {
            let mut fonts = None;
            let _ = self.dw.GetSystemFontCollection(&mut fonts, false);
            let exists = |n: &str| fonts.as_ref().is_some_and(|f| {
                let (mut i, mut ok) = (0, BOOL(0));
                let _ = f.FindFamilyName(&HSTRING::from(n), &mut i, &mut ok);
                ok.as_bool()
            });
            let family = [skin, name].into_iter().find(|n| !n.is_empty() && exists(n)).unwrap_or("Segoe UI");
            let f = self.dw.CreateTextFormat(&HSTRING::from(family), None, weight, DWRITE_FONT_STYLE_NORMAL,
                                             DWRITE_FONT_STRETCH_NORMAL, size, &HSTRING::from(locale)).ok()?;
            let dots = self.dw.CreateEllipsisTrimmingSign(&f).ok()?;
            self.formats.borrow_mut().insert((font, skin, locale), (f.clone(), dots.clone()));
            Some((f, dots))
        }
    }

    /// Exécute `f` avec la police d'un skin.
    pub fn with_family<R>(&self, family: &'static str, f: impl FnOnce() -> R) -> R {
        let old = self.family.replace(family);
        let r = f();
        self.family.set(old);
        r
    }

    /// Dessine dans `s` ; `scale` convertit les unités logiques en pixels.
    pub fn paint(&self, s: &Surface, scale: f32, f: impl FnOnce(&Gfx)) -> Result<()> {
        unsafe {
            self.rt.BindDC(s.dc, &RECT { left: 0, top: 0, right: s.w, bottom: s.h })?;
            self.rt.BeginDraw();
            self.rt.SetTransform(&Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: 0.0, M32: 0.0 });
            self.scale.set(scale);
            self.rt.Clear(Some(&Color::default()));
            f(self);
            self.rt.EndDraw(None, None)
        }
    }

    fn brush(&self, c: Color) -> ID2D1SolidColorBrush {
        unsafe { self.rt.CreateSolidColorBrush(&c, None).expect("pinceau Direct2D") }
    }

    pub fn fill(&self, r: Rc, radius: f32, c: Color) {
        let rr = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius };
        unsafe { self.rt.FillRoundedRectangle(&rr, &self.brush(c)) }
    }

    /// Rectangle arrondi en dégradé, vertical ou horizontal.
    pub fn gradient(&self, r: Rc, radius: f32, from: Color, to: Color, vertical: bool) {
        let stops = [D2D1_GRADIENT_STOP { position: 0.0, color: from }, D2D1_GRADIENT_STOP { position: 1.0, color: to }];
        let end = if vertical { Vector2 { X: r.x, Y: r.b() } } else { Vector2 { X: r.r(), Y: r.y } };
        let rr = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius };
        unsafe {
            let brush = self.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).and_then(|c| {
                let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: r.x, Y: r.y }, endPoint: end };
                self.rt.CreateLinearGradientBrush(&p, None, &c)
            });
            match brush {
                Ok(b) => self.rt.FillRoundedRectangle(&rr, &b),
                Err(_) => self.fill(r, radius, from),
            }
        }
    }

    pub fn stroke(&self, r: Rc, radius: f32, c: Color, width: f32) {
        let rr = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius };
        unsafe { self.rt.DrawRoundedRectangle(&rr, &self.brush(c), width, None) }
    }

    pub fn dot(&self, x: f32, y: f32, radius: f32, c: Color) {
        self.fill(rc(x - radius, y - radius, 2.0 * radius, 2.0 * radius), radius, c);
    }

    pub fn polyline(&self, pts: &[(f32, f32)], c: Color, width: f32) {
        let b = self.brush(c);
        for w in pts.windows(2) {
            unsafe {
                self.rt.DrawLine(Vector2 { X: w[0].0, Y: w[0].1 }, Vector2 { X: w[1].0, Y: w[1].1 }, &b, width, &self.round)
            }
        }
    }

    pub fn polygon(&self, pts: &[(f32, f32)], c: Color, border: f32) -> Result<()> {
        unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(Vector2 { X: pts[0].0, Y: pts[0].1 }, D2D1_FIGURE_BEGIN_FILLED);
            for p in &pts[1..] {
                sink.AddLine(Vector2 { X: p.0, Y: p.1 });
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            let b = self.brush(c);
            self.rt.FillGeometry(&path, &b, None);
            self.rt.DrawGeometry(&path, &b, border, &self.round);
            Ok(())
        }
    }

    pub fn clip(&self, r: Rc, f: impl FnOnce()) {
        unsafe {
            self.rt.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
            f();
            self.rt.PopAxisAlignedClip();
        }
    }

    fn layout(&self, text: &str, font: Font, w: f32, h: f32, wrap: bool) -> Option<IDWriteTextLayout> {
        let (format, dots) = &self.format(font)?;
        let utf: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let l = self.dw.CreateTextLayout(&utf, format, w.max(1.0), h.max(1.0)).ok()?;
            let _ = l.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_EMERGENCY_BREAK } else { DWRITE_WORD_WRAPPING_NO_WRAP });
            let _ = l.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, dots);
            Some(l)
        }
    }

    pub fn text(&self, text: &str, r: Rc, font: Font, c: Color, align: Align) {
        if let Some(l) = self.layout(text, font, r.w, r.h, false) {
            unsafe {
                let _ = l.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                self.draw(&l, r, c, align);
            }
        }
    }

    unsafe fn draw(&self, l: &IDWriteTextLayout, r: Rc, c: Color, align: Align) {
        let _ = l.SetTextAlignment(match align {
            Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
            Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
        });
        self.rt.DrawTextLayout(Vector2 { X: r.x, Y: r.y }, l, &self.brush(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
    }

    /// Texte à la ligne, sans limite de hauteur.
    pub fn paragraph(&self, text: &str, r: Rc, font: Font, c: Color, align: Align) {
        if let Some(l) = self.layout(text, font, r.w, 10000.0, true) {
            unsafe { self.draw(&l, r, c, align) }
        }
    }

    /// Nom d'un élément : deux lignes au plus, la seconde abrégée si nécessaire.
    pub fn caption(&self, text: &str, r: Rc, c: Color, shadow: bool) {
        let mut parts = vec![text.to_string()];
        if let Some(l) = self.layout(text, Font::Body, r.w, 1000.0, true) {
            let (mut m, mut n) = ([DWRITE_LINE_METRICS::default(); 32], 0);
            let ok = unsafe { l.GetLineMetrics(Some(&mut m), &mut n) }.is_ok();
            if ok && n > 1 || n > 32 {
                let utf: Vec<u16> = text.encode_utf16().collect();
                let cut = (m[0].length as usize).clamp(1, utf.len());
                parts = [&utf[..cut], &utf[cut..]].iter().map(|p| String::from_utf16_lossy(p).trim().to_string()).collect();
            }
        }
        for (i, p) in parts.iter().enumerate() {
            let line = rc(r.x, r.y + i as f32 * LINE, r.w, LINE);
            if shadow {
                self.text(p, rc(line.x, line.y + 1.0, line.w, line.h), Font::Body, col("#000000", 0.6), Align::Center);
            }
            self.text(p, line, Font::Body, c, Align::Center);
        }
    }

    pub fn measure(&self, text: &str, font: Font, max_w: f32) -> (f32, f32) {
        let mut m = DWRITE_TEXT_METRICS::default();
        if let Some(l) = self.layout(text, font, max_w, 10000.0, max_w < 9000.0) {
            unsafe { let _ = l.GetMetrics(&mut m); }
        }
        (m.widthIncludingTrailingWhitespace.ceil(), m.height)
    }

    pub fn bitmap(&self, pixels: &[u8], w: u32, h: u32) -> Option<ID2D1Bitmap> {
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0, dpiY: 96.0,
        };
        unsafe { self.rt.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(pixels.as_ptr() as _), w * 4, &props).ok() }
    }

    /// Dessine l'image centrée dans `r`, à sa taille réelle en pixels si elle tient.
    pub fn image(&self, bmp: &ID2D1Bitmap, r: Rc) {
        unsafe {
            let (s, px) = (self.scale.get(), bmp.GetPixelSize());
            let (mut w, mut h) = (px.width as f32 / s, px.height as f32 / s);
            let k = (r.w / w).min(r.h / h).min(1.0);
            w *= k;
            h *= k;
            let snap = |v: f32| (v * s).round() / s;
            let d = rc(snap(r.cx() - w / 2.0), snap(r.cy() - h / 2.0), w, h);
            self.rt.DrawBitmap(bmp, Some(&d.d2d()), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
    }

    /// Logo : un terrain vu en plan, découpé par des chemins obliques.
    pub fn logo(&self, x: f32, y: f32, size: f32) {
        let s = size / 100.0;
        for (pts, c) in [
            ([(8., 14.), (44., 6.), (50., 46.), (12., 54.)], "#8DBF67"),
            ([(54., 5.), (92., 12.), (90., 62.), (62., 58.)], "#E3A94B"),
            ([(13., 64.), (51., 56.), (56., 94.), (16., 90.)], "#4FB3A5"),
            ([(63., 69.), (89., 73.), (86., 92.), (67., 94.)], "#E2725B"),
        ] {
            let p: Vec<(f32, f32)> = pts.iter().map(|p| (x + p.0 * s, y + p.1 * s)).collect();
            let _ = self.polygon(&p, col(c, 1.0), 5.0 * s);
        }
    }

    pub fn button(&self, r: Rc, label: &str, t: &Theme, accent: &str, primary: bool, hover: bool, focus: bool, enabled: bool) {
        let bg = if primary { accent } else if hover { t.hover } else { t.field };
        self.fill(r, 7.0, col(bg, if primary && hover { 0.85 } else { 1.0 }));
        if !primary || focus {
            self.stroke(r.inset(0.5), 7.0, col(if focus { if primary { t.text } else { accent } } else { t.line }, 1.0), if focus { 1.6 } else { 1.0 });
        }
        let c = if !enabled { t.muted } else if primary { on_accent(accent) } else { t.text };
        self.text(label, r, if primary { Font::Strong } else { Font::Body }, col(c, 1.0), Align::Center);
    }
}

pub const LINE: f32 = 17.0;

