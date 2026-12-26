//! The flower behind the welcome and progress pages: 27 petals over a dark glow, drawn once per window size.
use super::*;

/// (turn in degrees, colour, the petal's two curves from the centre to the tip and back: control, control, tip, control, control)
#[rustfmt::skip]
const PETALS: [(f32, usize, [f32; 10]); 27] = [
    (-98.0, 1, [-138.0, -192.0, -250.0, -507.0, -25.0, -685.0, 180.0, -637.0, 165.0, -233.0]),
    (98.0, 1, [-138.0, -192.0, -250.0, -507.0, -25.0, -685.0, 180.0, -637.0, 165.0, -233.0]),
    (-78.4, 0, [-138.0, -192.0, -250.0, -507.0, -25.0, -686.0, 180.0, -638.0, 165.0, -233.0]),
    (78.4, 0, [-138.0, -192.0, -250.0, -507.0, -25.0, -686.0, 180.0, -638.0, 165.0, -233.0]),
    (-58.8, 1, [-138.0, -195.0, -250.0, -514.0, -25.0, -695.0, 180.0, -646.0, 165.0, -236.0]),
    (58.8, 1, [-138.0, -195.0, -250.0, -514.0, -25.0, -695.0, 180.0, -646.0, 165.0, -236.0]),
    (-39.2, 0, [-138.0, -199.0, -250.0, -527.0, -25.0, -712.0, 180.0, -662.0, 165.0, -242.0]),
    (39.2, 0, [-138.0, -199.0, -250.0, -527.0, -25.0, -712.0, 180.0, -662.0, 165.0, -242.0]),
    (-19.6, 1, [-138.0, -206.0, -250.0, -544.0, -25.0, -735.0, 180.0, -683.0, 165.0, -250.0]),
    (19.6, 1, [-138.0, -206.0, -250.0, -544.0, -25.0, -735.0, 180.0, -683.0, 165.0, -250.0]),
    (0.0, 0, [-138.0, -213.0, -250.0, -562.0, -25.0, -760.0, 180.0, -707.0, 165.0, -258.0]),
    (-85.0, 3, [-113.0, -149.0, -205.0, -393.0, -20.0, -531.0, 148.0, -494.0, 135.0, -181.0]),
    (85.0, 3, [-113.0, -149.0, -205.0, -393.0, -20.0, -531.0, 148.0, -494.0, 135.0, -181.0]),
    (-63.8, 2, [-113.0, -150.0, -205.0, -397.0, -20.0, -537.0, 148.0, -499.0, 135.0, -183.0]),
    (63.8, 2, [-113.0, -150.0, -205.0, -397.0, -20.0, -537.0, 148.0, -499.0, 135.0, -183.0]),
    (-42.5, 3, [-113.0, -154.0, -205.0, -407.0, -20.0, -550.0, 148.0, -512.0, 135.0, -187.0]),
    (42.5, 3, [-113.0, -154.0, -205.0, -407.0, -20.0, -550.0, 148.0, -512.0, 135.0, -187.0]),
    (-21.2, 2, [-113.0, -159.0, -205.0, -421.0, -20.0, -569.0, 148.0, -529.0, 135.0, -193.0]),
    (21.2, 2, [-113.0, -159.0, -205.0, -421.0, -20.0, -569.0, 148.0, -529.0, 135.0, -193.0]),
    (0.0, 3, [-113.0, -165.0, -205.0, -437.0, -20.0, -590.0, 148.0, -549.0, 135.0, -201.0]),
    (-70.0, 5, [-82.0, -107.0, -150.0, -282.0, -15.0, -381.0, 108.0, -354.0, 99.0, -129.0]),
    (70.0, 5, [-82.0, -107.0, -150.0, -282.0, -15.0, -381.0, 108.0, -354.0, 99.0, -129.0]),
    (-46.7, 4, [-82.0, -109.0, -150.0, -288.0, -15.0, -389.0, 108.0, -362.0, 99.0, -132.0]),
    (46.7, 4, [-82.0, -109.0, -150.0, -288.0, -15.0, -389.0, 108.0, -362.0, 99.0, -132.0]),
    (-23.3, 5, [-82.0, -113.0, -150.0, -298.0, -15.0, -403.0, 108.0, -375.0, 99.0, -137.0]),
    (23.3, 5, [-82.0, -113.0, -150.0, -298.0, -15.0, -403.0, 108.0, -375.0, 99.0, -137.0]),
    (0.0, 4, [-82.0, -118.0, -150.0, -311.0, -15.0, -420.0, 108.0, -391.0, 99.0, -143.0]),
];
/// Colours from the root of a petal over its middle (58 %) to the tip.
const COLORS: [[u32; 3]; 6] = [
    [0x5a1a07, 0xc2480f, 0xff9a56], [0x421003, 0x9c330b, 0xf0722c],
    [0x7a2408, 0xdc5a18, 0xffb279], [0x5a1605, 0xb7410e, 0xfb8b45],
    [0x8f2d0a, 0xee7430, 0xffd0a4], [0x6c1e07, 0xcf5216, 0xffa668],
];
const GLOW: [(f32, u32); 3] = [(0.0, 0x8a2c0b), (0.55, 0x330d03), (1.0, 0x140502)];
const K: f32 = WIN_W / 1640.0; // the drawing is 1640 wide
const CENTER: (f32, f32) = (820.0 * K, 1170.0 * K);

thread_local! { static DONE: Cell<(HBITMAP, i32, i32)> = const { Cell::new((null_mut(), 0, 0)) }; }

pub(crate) unsafe fn paint(ui: &Ui) {
    let (w, h) = (ui.px(WIN_W), ui.px(WIN_H));
    let (mut bmp, dw, dh) = DONE.get();
    if bmp.is_null() || (dw, dh) != (w, h) {
        DeleteObject(bmp);
        bmp = draw(ui, w, h);
        DONE.set((bmp, w, h));
    }
    let dc = CreateCompatibleDC(ui.dc);
    let old = SelectObject(dc, bmp);
    BitBlt(ui.dc, 0, 0, w, h, dc, 0, 0, SRCCOPY);
    SelectObject(dc, old);
    DeleteDC(dc);
}

unsafe fn draw(ui: &Ui, w: i32, h: i32) -> HBITMAP {
    let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..zeroed() }, ..zeroed() };
    let mut bits = null_mut();
    let bmp = CreateDIBSection(ui.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bmp.is_null() || bits.is_null() {
        return bmp;
    }
    let px = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
    let mut noise = 0x2545_f491u32;
    for (k, p) in px.iter_mut().enumerate() {
        let (x, y) = ((k as i32 % w) as f32 / ui.s / K, (k as i32 / w) as f32 / ui.s / K);
        let r = ((x - 820.0) / 1640.0).hypot((y - 1110.0) / 1110.0);
        noise ^= noise << 13;
        noise ^= noise >> 17;
        noise ^= noise << 5;
        *p = glow(r, (noise >> 24) as f32 / 256.0); // the noise hides the steps of a dark gradient
    }
    let dc = CreateCompatibleDC(ui.dc);
    let old = SelectObject(dc, bmp);
    let mut g = null_mut::<GpGraphics>();
    GdipCreateFromHDC(dc, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    PETALS.iter().for_each(|p| petal(g, ui.s, p));
    GdipDeleteGraphics(g);
    SelectObject(dc, old);
    DeleteDC(dc);
    bmp
}

fn glow(r: f32, noise: f32) -> u32 {
    let r = r.min(1.0);
    let k = if r < GLOW[1].0 { 0 } else { 1 };
    let ((a, from), (b, to)) = (GLOW[k], GLOW[k + 1]);
    let t = (r - a) / (b - a);
    [16, 8, 0].into_iter().fold(0, |c, sh| {
        let (f, t2) = ((from >> sh & 255) as f32, (to >> sh & 255) as f32);
        c | ((f + (t2 - f) * t + noise) as u32).min(255) << sh
    })
}

unsafe fn petal(g: *mut GpGraphics, s: f32, (turn, color, c): &(f32, usize, [f32; 10])) {
    let (sin, cos) = turn.to_radians().sin_cos();
    let at = |x: f32, y: f32| PointF { X: (CENTER.0 + (x * cos - y * sin) * K) * s, Y: (CENTER.1 + (x * sin + y * cos) * K) * s };
    let mut path = null_mut::<GpPath>();
    GdipCreatePath(FillModeAlternate, &mut path);
    let p = [at(0.0, 0.0), at(c[0], c[1]), at(c[2], c[3]), at(c[4], c[5]), at(c[6], c[7]), at(c[8], c[9]), at(0.0, 0.0)];
    GdipAddPathBezier(path, p[0].X, p[0].Y, p[1].X, p[1].Y, p[2].X, p[2].Y, p[3].X, p[3].Y);
    GdipAddPathBezier(path, p[3].X, p[3].Y, p[4].X, p[4].Y, p[5].X, p[5].Y, p[6].X, p[6].Y);
    GdipClosePathFigure(path);
    // the line runs half its length past both ends: a GDI+ gradient starts over there instead of going on
    let tip = c[5];
    let width = -tip * 0.37;
    let (from, to) = ((-width * 0.2, 0.0), (width * 0.2, tip));
    let (dx, dy) = ((to.0 - from.0) / 2.0, (to.1 - from.1) / 2.0);
    let (a, b) = (at(from.0 - dx, from.1 - dy), at(to.0 + dx, to.1 + dy));
    let mut br = null_mut::<GpLineGradient>();
    GdipCreateLineBrush(&a, &b, 0, 0, WrapModeTileFlipXY, &mut br);
    let [root, middle, end] = COLORS[*color].map(|c| c | 0xff00_0000);
    GdipSetLinePresetBlend(br, [root, root, middle, end, end].as_ptr(), [0.0, 0.25, 0.54, 0.75, 1.0].as_ptr(), 5);
    GdipFillPath(g, br as *mut GpBrush, path);
    GdipDeleteBrush(br as *mut GpBrush);
    let mut pen = null_mut::<GpPen>();
    GdipCreatePen1(0x47ff_d9bd, 1.5 * K * s, UnitPixel, &mut pen);
    GdipDrawPath(g, pen, path);
    GdipDeletePen(pen);
    GdipDeletePath(path);
}
