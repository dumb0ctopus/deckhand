//! The setup window, drawn with Direct2D in units of 1/96 inch. The logo fills the left side, and
//! the ring round its thumbstick shows the progress.

use windows::core::{w, Interface, Result, HSTRING};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows_numerics::Vector2;

pub const WIDTH: f32 = 700.0;
pub const HEIGHT: f32 = 380.0;
pub const TITLE_BAR: f32 = 40.0;
const PANEL: f32 = 290.0;
const COLUMN: f32 = 326.0;
/// The logo's 64-unit drawing, enlarged.
const SCALE: f32 = 5.4;
const LOGO: (f32, f32) = (145.0 - 32.2 * SCALE, 190.0 - 32.0 * SCALE);
const STICK: (f32, f32) = (LOGO.0 + 36.0 * SCALE, 190.0);

const INK: u32 = 0x0e1015;
const FRAME: u32 = 0x1b1e27;
const FRAME_2: u32 = 0x2a2f3c;
const SHELL: u32 = 0xf0f1f5;
const SHELL_2: u32 = 0xa9b0c0;
const BLUE: u32 = 0x3b78ff;
const RED: u32 = 0xe5484d;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Minimize,
    Close,
    Check(usize),
    Secondary,
    Primary,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum End {
    Good,
    Bad,
}

/// Everything on screen.
#[derive(Default)]
pub struct View {
    pub end: Option<End>,
    pub progress: Option<f32>,
    pub title: String,
    pub body: String,
    pub checks: Vec<(String, bool)>,
    pub secondary: Option<&'static str>,
    pub primary: Option<&'static str>,
    pub can_close: bool,
    pub hover: Option<Hit>,
    pub focus: Option<Hit>,
}

pub type Hits = Vec<(Hit, D2D_RECT_F)>;

pub struct Gfx {
    pub d2d: ID2D1Factory,
    write: IDWriteFactory,
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }
}

fn at(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn color(hex: u32) -> D2D1_COLOR_F {
    let c = |s: u32| ((hex >> s) & 0xff) as f32 / 255.0;
    D2D1_COLOR_F { r: c(16), g: c(8), b: c(0), a: 1.0 }
}

pub fn target_properties(dpi: f32) -> D2D1_RENDER_TARGET_PROPERTIES {
    D2D1_RENDER_TARGET_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: dpi,
        dpiY: dpi,
        ..Default::default()
    }
}

#[derive(Clone, Copy)]
enum Face {
    /// The deck's headings.
    Display,
    Text,
}

impl Gfx {
    pub fn new() -> Result<Gfx> {
        unsafe {
            Ok(Gfx {
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
            })
        }
    }

    fn layout(&self, text: &str, face: Face, size: f32, width: f32) -> Result<(IDWriteTextLayout, f32, f32)> {
        unsafe {
            let axis = |tag, value| DWRITE_FONT_AXIS_VALUE { axisTag: tag, value };
            let format: IDWriteTextFormat = match face {
                Face::Display => {
                    let axes = [axis(DWRITE_FONT_AXIS_TAG_WEIGHT, 600.0), axis(DWRITE_FONT_AXIS_TAG_WIDTH, 100.0)];
                    self.write.cast::<IDWriteFactory6>().and_then(|f| {
                        f.CreateTextFormat(w!("Bahnschrift"), None, &axes, size, w!("en-us"))?.cast()
                    })
                }
                Face::Text => Err(windows::core::Error::empty()),
            }
            .or_else(|_| {
                let (family, weight) = match face {
                    Face::Display => (w!("Bahnschrift"), DWRITE_FONT_WEIGHT_SEMI_BOLD),
                    Face::Text => (w!("Segoe UI"), DWRITE_FONT_WEIGHT_NORMAL),
                };
                self.write.CreateTextFormat(
                    family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us"),
                )
            })?;
            let layout = self.write.CreateTextLayout(&HSTRING::from(text), &format, width, 1000.0)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok((layout, m.widthIncludingTrailingWhitespace, m.height))
        }
    }

    /// The bowl of the logo's D.
    fn letter(&self) -> Result<ID2D1PathGeometry> {
        let p = |x: f32, y: f32| at(LOGO.0 + x * SCALE, LOGO.1 + y * SCALE);
        let arc = |x: f32, y: f32, r: f32| D2D1_ARC_SEGMENT {
            point: p(x, y),
            size: D2D_SIZE_F { width: r * SCALE, height: r * SCALE },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        };
        unsafe {
            let g = self.d2d.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(p(23.5, 11.0), D2D1_FIGURE_BEGIN_FILLED);
            s.AddLine(p(33.0, 11.0));
            s.AddArc(&arc(54.0, 32.0, 21.0));
            s.AddArc(&arc(33.0, 53.0, 21.0));
            s.AddLine(p(23.5, 53.0));
            s.AddArc(&arc(21.0, 50.5, 2.5));
            s.AddLine(p(21.0, 13.5));
            s.AddArc(&arc(23.5, 11.0, 2.5));
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            s.Close()?;
            Ok(g)
        }
    }
}

struct Canvas<'a> {
    rt: &'a ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
    gfx: &'a Gfx,
}

impl Canvas<'_> {
    fn ink(&self, hex: u32) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&color(hex)) };
        &self.brush
    }
    fn fill(&self, r: D2D_RECT_F, hex: u32) {
        unsafe { self.rt.FillRectangle(&r, self.ink(hex)) }
    }
    fn round(&self, r: D2D_RECT_F, radius: f32, hex: u32) {
        let r = D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius };
        unsafe { self.rt.FillRoundedRectangle(&r, self.ink(hex)) }
    }
    fn disc(&self, r: f32, hex: u32) {
        let e = D2D1_ELLIPSE { point: at(STICK.0, STICK.1), radiusX: r, radiusY: r };
        unsafe { self.rt.FillEllipse(&e, self.ink(hex)) }
    }
    fn line(&self, a: Vector2, b: Vector2, hex: u32, width: f32) {
        unsafe { self.rt.DrawLine(a, b, self.ink(hex), width, None) }
    }
    fn text(&self, l: &IDWriteTextLayout, x: f32, y: f32, hex: u32) {
        unsafe { self.rt.DrawTextLayout(at(x, y), l, self.ink(hex), D2D1_DRAW_TEXT_OPTIONS_NONE) }
    }
    /// A pie slice of the ring round the thumbstick, from the top, clockwise.
    fn ring(&self, fraction: f32, hex: u32) -> Result<()> {
        const R: f32 = 56.0;
        if fraction <= 0.001 {
            return Ok(());
        }
        if fraction >= 0.999 {
            self.disc(R, hex);
            return Ok(());
        }
        let a = fraction * std::f32::consts::TAU;
        unsafe {
            let g = self.gfx.d2d.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(at(STICK.0, STICK.1), D2D1_FIGURE_BEGIN_FILLED);
            s.AddLine(at(STICK.0, STICK.1 - R));
            s.AddArc(&D2D1_ARC_SEGMENT {
                point: at(STICK.0 + R * a.sin(), STICK.1 - R * a.cos()),
                size: D2D_SIZE_F { width: R, height: R },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if fraction > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            s.Close()?;
            self.rt.FillGeometry(&g, self.ink(hex), None);
        }
        Ok(())
    }
}

/// Draws the window and says where its controls are.
pub fn draw(rt: &ID2D1RenderTarget, gfx: &Gfx, v: &View) -> Result<Hits> {
    let c = Canvas { rt, brush: unsafe { rt.CreateSolidColorBrush(&color(0), None)? }, gfx };
    let mut hits = Hits::new();
    unsafe { rt.Clear(Some(&color(INK))) };

    c.fill(rect(0.0, 0.0, PANEL, HEIGHT), FRAME);
    let bar = rect(LOGO.0 + 10.5 * SCALE, LOGO.1 + 11.0 * SCALE, 6.5 * SCALE, 42.0 * SCALE);
    c.round(bar, 3.25 * SCALE, if v.end == Some(End::Bad) { RED } else { BLUE });
    let letter = gfx.letter()?;
    unsafe { rt.FillGeometry(&letter, c.ink(SHELL), None) };
    c.disc(11.5 * SCALE, FRAME);
    if let Some(p) = v.progress {
        c.disc(56.0, FRAME_2);
        c.ring(p, BLUE)?;
        c.disc(47.0, FRAME);
    }
    c.disc(7.5 * SCALE, SHELL);
    let (sx, sy) = STICK;
    match (v.end, v.progress) {
        (Some(End::Good), _) => {
            c.line(at(sx - 20.0, sy + 1.0), at(sx - 5.0, sy + 16.0), FRAME, 8.0);
            c.line(at(sx - 7.8, sy + 16.0), at(sx + 21.0, sy - 13.0), FRAME, 8.0);
        }
        (Some(End::Bad), _) => {
            c.fill(rect(sx - 4.0, sy - 22.0, 8.0, 28.0), FRAME);
            c.fill(rect(sx - 4.0, sy + 13.0, 8.0, 8.0), FRAME);
        }
        (_, Some(p)) => {
            let (l, w, h) = gfx.layout(&format!("{}%", (p * 100.0) as u32), Face::Display, 23.0, 200.0)?;
            c.text(&l, sx - w / 2.0, sy - h / 2.0, FRAME);
        }
        _ => {}
    }

    // Window buttons.
    let mut x = WIDTH - 46.0;
    for hit in [Hit::Close, Hit::Minimize] {
        if hit == Hit::Close && !v.can_close {
            continue;
        }
        let r = rect(x, 0.0, 46.0, 34.0);
        let lit = v.hover == Some(hit);
        if lit {
            c.fill(r, if hit == Hit::Close { RED } else { FRAME_2 });
        }
        let (cx, cy, ink) = (x + 23.0, 17.0, if lit { SHELL } else { SHELL_2 });
        if hit == Hit::Close {
            c.line(at(cx - 5.0, cy - 5.0), at(cx + 5.0, cy + 5.0), ink, 1.6);
            c.line(at(cx - 5.0, cy + 5.0), at(cx + 5.0, cy - 5.0), ink, 1.6);
        } else {
            c.line(at(cx - 5.0, cy), at(cx + 5.0, cy), ink, 1.6);
        }
        hits.push((hit, r));
        x -= 46.0;
    }

    // Words.
    let width = WIDTH - COLUMN - 40.0;
    // A third choice needs the room above.
    let mut y = if v.checks.len() > 2 { 56.0 } else { 78.0 };
    let (l, _, h) = gfx.layout(&v.title, Face::Display, 33.0, width)?;
    c.text(&l, COLUMN, y, SHELL);
    y += h + 8.0;
    let (l, _, h) = gfx.layout(&v.body, Face::Text, 15.0, width)?;
    c.text(&l, COLUMN, y, SHELL_2);
    y += h + 20.0;
    for (i, (label, on)) in v.checks.iter().enumerate() {
        let hit = Hit::Check(i);
        let (l, w, h) = gfx.layout(label, Face::Text, 15.0, width - 34.0)?;
        let lit = v.hover == Some(hit) || v.focus == Some(hit);
        c.round(rect(COLUMN - 2.0, y - 2.0, 24.0, 24.0), 8.0, if lit { SHELL } else if *on { BLUE } else { FRAME_2 });
        if lit || !*on {
            c.round(rect(COLUMN, y, 20.0, 20.0), 6.0, if *on { BLUE } else { FRAME_2 });
        }
        if *on {
            c.line(at(COLUMN + 4.5, y + 10.0), at(COLUMN + 9.0, y + 14.5), SHELL, 2.4);
            c.line(at(COLUMN + 8.1, y + 14.5), at(COLUMN + 16.0, y + 6.0), SHELL, 2.4);
        }
        c.text(&l, COLUMN + 32.0, y + 10.0 - h / 2.0, SHELL);
        hits.push((hit, rect(COLUMN - 6.0, y - 6.0, 32.0 + w + 12.0, 32.0)));
        y += 34.0;
    }

    // The main button first in the row, where the reading ends.
    let mut x = COLUMN;
    for (hit, label) in [(Hit::Primary, v.primary), (Hit::Secondary, v.secondary)] {
        let Some(label) = label else { continue };
        let (l, w, h) = gfx.layout(label, Face::Display, 19.0, 300.0)?;
        let r = rect(x, HEIGHT - 78.0, w + 48.0, 44.0);
        let lit = v.hover == Some(hit) || v.focus == Some(hit);
        if v.focus == Some(hit) {
            c.round(rect(x - 4.0, r.top - 4.0, w + 56.0, 52.0), 18.0, BLUE);
            c.round(rect(x - 2.0, r.top - 2.0, w + 52.0, 48.0), 16.0, INK);
        }
        let (back, ink) = match (hit, lit) {
            (Hit::Primary, true) => (0xffffff, INK),
            (Hit::Primary, false) => (SHELL, INK),
            (_, true) => (FRAME_2, SHELL),
            _ => (FRAME, SHELL),
        };
        c.round(r, 14.0, back);
        c.text(&l, x + 24.0, r.top + 22.0 - h / 2.0, ink);
        hits.push((hit, r));
        x += w + 58.0;
    }
    Ok(hits)
}
