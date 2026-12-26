//! Start button navigation metrics and the Bareshell mark on it.

use super::*;

/// Use the same scaled size on each bar without changing hit targets.
pub(crate) fn navigation_px(r: RECT) -> Option<i32> {
    app_icon::navigation_px(opt(Opt::NavigationIconPx), display_scale(), (r.right - r.left).min(r.bottom - r.top))
}

pub(crate) unsafe fn start_logo(dc: HDC, r: RECT, hover: f32, press: f32) {
    let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
    if win7() {
        // the round glass orb under a white mark, brighter on hover
        let d = h.min(w) * 0.94;
        let (x, y) = (cx - d / 2.0, cy - d / 2.0);
        crate::mac::fill_round(dc, x, y, d, d, d / 2.0, mix(rgb(24, 92, 168), pal().accent, 0.5 * hover), 1.0);
        crate::mac::fill_round(dc, x + d * 0.15, y + d * 0.05, d * 0.7, d * 0.42, d * 0.21, rgb(255, 255, 255), 0.25 + 0.15 * hover);
        return mark(dc, cx, cy, h * 0.5 * (1.0 + 0.08 * hover) * (1.0 - 0.10 * press), rgb(255, 255, 255));
    }
    let g = sc(1).max(1);
    let side = 2 * (app_icon::start_tile(navigation_px(r), g, icon_sc(8)) + g);
    let tall = side as f32 * 1.2 * (1.0 + 0.12 * hover) * (1.0 - 0.2 * press); // narrower than the square it stands in for
    mark(dc, cx, cy, tall.min(w.min(h) - 2.0), mix(pal().accent, pal().text, 0.25 * hover));
}

/// The Bareshell mark, `tall` px high in the middle of (cx, cy): one round stroke down and around, a "b" winding into a
/// shell. Same path as the logo: M78 54 V143 A56 56 0 0 0 190 143 A33 33 0 0 0 124 143, 30 wide.
unsafe fn mark(dc: HDC, cx: f32, cy: f32, tall: f32, col: u32) {
    let k = tall.max(6.0) / 175.0; // the ink: 63..205 by 39..214
    let (x, y) = (|v: f32| cx + (v - 134.0) * k, |v: f32| cy + (v - 126.5) * k);
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let mut pen: *mut GpPen = null_mut();
    if GdipCreatePen1(0xFF00_0000 | (col & 255) << 16 | (col & 0xFF00) | (col >> 16 & 255), 30.0 * k, UnitPixel, &mut pen) == 0 && !pen.is_null() {
        GdipSetPenStartCap(pen, LineCapRound);
        GdipSetPenEndCap(pen, LineCapRound);
        GdipDrawLine(g, pen, x(78.0), y(54.0), x(78.0), y(143.0));
        GdipDrawArc(g, pen, x(78.0), y(87.0), 112.0 * k, 112.0 * k, 180.0, -180.0);
        GdipDrawArc(g, pen, x(124.0), y(110.0), 66.0 * k, 66.0 * k, 0.0, -180.0);
        GdipDeletePen(pen);
    }
    GdipDeleteGraphics(g);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws the mark on black, 200 px high, and reads points on the stroke and beside it.
    #[test]
    fn the_mark_is_a_b_that_winds_inwards() {
        unsafe {
            let mut token = 0;
            GdiplusStartup(&mut token, &GdiplusStartupInput { GdiplusVersion: 1, ..std::mem::zeroed() }, null_mut());
            let screen = GetDC(null_mut());
            let (dc, bmp) = (CreateCompatibleDC(screen), CreateCompatibleBitmap(screen, 256, 256));
            let old = SelectObject(dc, bmp);
            mark(dc, 134.0, 126.5, 175.0, rgb(255, 255, 255));
            let lit = |x, y| GetPixel(dc, x, y) & 255 > 200;
            for (x, y) in [(78, 54), (78, 143), (134, 199), (190, 143), (157, 110), (124, 143)] {
                assert!(lit(x, y), "no ink at {x},{y}");
            }
            for (x, y) in [(134, 54), (157, 143), (101, 110), (30, 126), (230, 126)] {
                assert!(!lit(x, y), "ink at {x},{y}");
            }
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
            ReleaseDC(null_mut(), screen);
        }
    }
}
