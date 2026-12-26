//! The painter: shapes, text and the small controls.
use super::*;

// ---------- drawing ----------
//
// One back buffer per paint: GDI+ for the anti-aliased shapes, then GDI (ClearType) for text on top.

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// COLORREF (0x00BBGGRR) + alpha -> GDI+ ARGB.
pub(crate) const fn argb(c: u32, a: u8) -> u32 {
    (a as u32) << 24 | (c & 255) << 16 | (c >> 8 & 255) << 8 | (c >> 16 & 255)
}

pub(crate) fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let m = |sh: u32| (((a >> sh & 255) as f32) * (1.0 - t) + ((b >> sh & 255) as f32) * t) as u32;
    m(0) | m(8) << 8 | m(16) << 16
}

pub(crate) struct Ui {
    pub(crate) dc: HDC,
    pub(crate) g: *mut GpGraphics,
    pub(crate) s: f32,
}
impl Ui {
    pub(crate) fn px(&self, v: f32) -> i32 {
        (v * self.s).round() as i32
    }
    pub(crate) unsafe fn shape(&self, b: Box4, rad: f32, color: u32) {
        let (s, mut path) = (self.s, null_mut::<GpPath>());
        let (x, y, w, h) = (b[0] * s, b[1] * s, (b[2] - b[0]) * s, (b[3] - b[1]) * s);
        let d = (rad * 2.0 * s).min(h).min(w).max(0.01);
        GdipCreatePath(FillModeAlternate, &mut path);
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
        let mut br = null_mut::<GpSolidFill>();
        GdipCreateSolidFill(color, &mut br);
        GdipFillPath(self.g, br as *mut GpBrush, path);
        GdipDeleteBrush(br as *mut GpBrush);
        GdipDeletePath(path);
    }
    pub(crate) unsafe fn line(&self, a: (f32, f32), b: (f32, f32), width: f32, color: u32) {
        let p = [a, b].map(|(x, y)| PointF { X: x * self.s, Y: y * self.s });
        let mut pen = null_mut::<GpPen>();
        GdipCreatePen1(color, width * self.s, UnitPixel, &mut pen);
        GdipDrawLines(self.g, pen, p.as_ptr(), 2);
        GdipDeletePen(pen);
    }
    /// Windows 11's Segoe UI Variable, on Windows 10 plain Segoe UI. `smooth`: grey edges instead of ClearType's coloured
    /// ones, for text on the picture.
    unsafe fn font(&self, f: Font, smooth: bool) -> HFONT {
        let (size, weight, _) = f.spec();
        let make = |face: &str| CreateFontW(-self.px(size), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, if smooth { 4 } else { 5 }, 0, wide(face).as_ptr());
        let want = if size > 20.0 { "Segoe UI Variable Display" } else { "Segoe UI Variable Text" };
        let h = make(want);
        let of = SelectObject(self.dc, h);
        let mut got = [0u16; 64];
        let n = GetTextFaceW(self.dc, 64, got.as_mut_ptr()).max(1) as usize - 1;
        SelectObject(self.dc, of);
        if String::from_utf16_lossy(&got[..n]).starts_with("Segoe UI Variable") {
            return h;
        }
        DeleteObject(h);
        make("Segoe UI")
    }
    unsafe fn with_font<T>(&self, f: Font, smooth: bool, run: impl FnOnce() -> T) -> T {
        let h = self.font(f, smooth);
        let of = SelectObject(self.dc, h);
        let extra = SetTextCharacterExtra(self.dc, (f.spec().2 * self.s).round() as i32);
        let r = run();
        SetTextCharacterExtra(self.dc, extra);
        SelectObject(self.dc, of);
        DeleteObject(h);
        r
    }
    pub(crate) unsafe fn text(&self, s: &str, b: Box4, f: Font, color: u32, flags: u32, smooth: bool) {
        self.with_font(f, smooth, || {
            SetTextColor(self.dc, color);
            SetBkMode(self.dc, TRANSPARENT as i32);
            let mut r = RECT { left: self.px(b[0]), top: self.px(b[1]), right: self.px(b[2]), bottom: self.px(b[3]) };
            let mut flags = flags;
            if flags & DT_CENTER != 0 && f.spec().2 != 0.0 {
                // DrawText centres as if the letters were not pulled together: measure without that and centre by hand
                let extra = SetTextCharacterExtra(self.dc, 0);
                let mut m: RECT = zeroed();
                DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut m, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
                SetTextCharacterExtra(self.dc, extra);
                let w = m.right + extra * (s.chars().count() as i32 - 1).max(0);
                r.left += ((r.right - r.left - w) / 2).max(0);
                flags = flags & !DT_CENTER | DT_LEFT;
            }
            DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut r, flags | DT_NOPREFIX);
        })
    }
    /// Width of a single line of text, logical px.
    pub(crate) unsafe fn width(&self, s: &str, f: Font) -> f32 {
        self.with_font(f, false, || {
            let mut r: RECT = zeroed();
            DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
            r.right as f32 / self.s
        })
    }
}

const BLUE: u32 = rgb(0, 113, 227);
const INK: u32 = rgb(29, 29, 31);
const GREY: u32 = rgb(104, 104, 110);
const ROWS: u32 = rgb(245, 245, 247);
const WHITE: u32 = rgb(255, 255, 255);

fn tone(t: Tone) -> u32 {
    match t { Tone::White => WHITE, Tone::Peach => rgb(255, 227, 209), Tone::Ink => INK, Tone::Grey => GREY }
}

/// Paints a whole page. `focus`: the item the keyboard is on.
pub(crate) unsafe fn page(ui: &Ui, v: &View, hover: Option<Id>, focus: Option<Id>) {
    if v.dark {
        flower::paint(ui);
    } else {
        ui.shape([-1.0, -1.0, WIN_W + 1.0, WIN_H + 1.0], 0.0, argb(WHITE, 255));
    }
    if v.strip {
        ui.shape([-1.0, STRIP_T, WIN_W + 1.0, WIN_H + 1.0], 0.0, argb(rgb(26, 8, 3), 232));
    }
    for (b, rows) in &v.groups {
        ui.shape(*b, 12.0, argb(ROWS, 255));
        let h = (b[3] - b[1]) / *rows as f32;
        for k in 1..*rows {
            let y = b[1] + h * k as f32;
            ui.line((b[0] + 16.0, y), (b[2] - 16.0, y), 1.0, argb(rgb(227, 227, 232), 255));
        }
    }
    if let Some((b, f)) = v.bar {
        ui.shape(b, 3.0, argb(WHITE, 48));
        ui.shape([b[0], b[1], b[0] + (b[2] - b[0]) * f.max(0.02), b[3]], 3.0, argb(WHITE, 255));
    }
    for t in &v.texts {
        let flags = if t.center { DT_CENTER } else { DT_LEFT } | if t.wrap { DT_WORDBREAK | DT_EDITCONTROL } else { DT_SINGLELINE | DT_VCENTER } | DT_END_ELLIPSIS;
        ui.text(&t.s, t.b, t.font, tone(t.tone), flags, v.dark);
    }
    for i in &v.items {
        item(ui, i, hover == Some(i.id), focus == Some(i.id), v.dark);
    }
}

unsafe fn item(ui: &Ui, i: &Item, hot: bool, focus: bool, dark: bool) {
    let (b, mid) = (i.b, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    let round = match i.look { Look::Link | Look::RedLink | Look::WhiteLink => 5.0, _ => (b[3] - b[1]) / 2.0 };
    if focus && i.look != Look::Cross {
        let (out, gap) = (if dark { WHITE } else { BLUE }, if dark { rgb(26, 8, 3) } else { WHITE });
        let grow = |d: f32| [b[0] - d, b[1] - d, b[2] + d, b[3] + d];
        ui.shape(grow(4.0), round + 4.0, argb(out, 255));
        ui.shape(grow(2.0), round + 2.0, argb(gap, 255));
    }
    let pill = |fill: u32, fg: u32| {
        ui.shape(b, round, argb(fill, 255));
        ui.text(&i.label, b, Font::Row, fg, mid, true);
    };
    match i.look {
        Look::Primary => pill(if hot { rgb(0, 124, 245) } else { BLUE }, WHITE),
        Look::Danger => pill(if hot { rgb(232, 20, 40) } else { rgb(215, 0, 21) }, WHITE),
        Look::Quiet => pill(if hot { rgb(220, 220, 226) } else { rgb(232, 232, 237) }, INK),
        Look::Off => pill(rgb(240, 240, 243), rgb(150, 150, 156)),
        Look::Link | Look::RedLink | Look::WhiteLink => {
            let c = match i.look { Look::Link => rgb(0, 102, 204), Look::RedLink => rgb(200, 0, 20), _ => WHITE };
            ui.text(&i.label, b, Font::Row, c, DT_LEFT | DT_VCENTER | DT_SINGLELINE, dark);
            if hot {
                ui.line((b[0], b[3] - 5.0), (b[2] - 2.0, b[3] - 5.0), 1.0, argb(c, 255));
            }
        }
        Look::Toggle(on) => {
            let track = if on { rgb(40, 160, 78) } else { rgb(196, 196, 202) };
            ui.shape(b, round, argb(if hot { lerp(track, 0, 0.08) } else { track }, 255));
            let x = if on { b[2] - 23.0 } else { b[0] + 2.0 };
            ui.shape([x, b[1] + 2.0, x + 21.0, b[3] - 2.0], 10.5, argb(WHITE, 255));
        }
        Look::Cross => {
            if hot || focus {
                ui.shape(b, 0.0, argb(rgb(196, 43, 28), 255));
            }
            let c = argb(if dark || hot || focus { WHITE } else { INK }, 255);
            let (x, y) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
            ui.line((x - 5.0, y - 5.0), (x + 5.0, y + 5.0), 1.1, c);
            ui.line((x - 5.0, y + 5.0), (x + 5.0, y - 5.0), 1.1, c);
        }
    }
}
