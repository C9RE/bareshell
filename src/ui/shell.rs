//! The shell behind every page: one picture, fitted once per window size and moved up and down as a whole.
//! scripts/wallpaper.py of the website draws it.
use super::*;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::Interface;

const PICTURE: &[u8] = include_bytes!("../../assets/shell.jpg");

thread_local! { static DONE: Cell<(HBITMAP, i32, i32)> = const { Cell::new((null_mut(), 0, 0)) }; }

/// Where the top of the shell is in the picture, logical px.
const TOP: f32 = 178.0;

/// The night with the shell's top at `top`, over what is there: 1.0 covers it, less lets it through.
pub(crate) unsafe fn paint(ui: &Ui, top: f32, cover: f32) {
    let (w, h) = (ui.px(WIN_W), ui.px(WIN_H));
    let (mut bmp, dw, dh) = DONE.get();
    if bmp.is_null() || (dw, dh) != (w, h) {
        DeleteObject(bmp);
        bmp = draw(ui, w, h);
        DONE.set((bmp, w, h));
    }
    let dc = CreateCompatibleDC(ui.dc);
    let old = SelectObject(dc, bmp);
    // GDI+ keeps shapes back until it has to draw: let them out before GDI goes over them
    GdipFlush(ui.g, FlushIntentionSync);
    let down = ui.px((top - TOP).max(0.0)).min(h);
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (cover.clamp(0.0, 1.0) * 255.0).round() as u8, AlphaFormat: 0 };
    if down > 0 {
        AlphaBlend(ui.dc, 0, 0, w, down, dc, 0, 0, 1, 1, blend); // above the picture the night goes on, one colour
    }
    if down < h {
        AlphaBlend(ui.dc, 0, down, w, h - down, dc, 0, 0, w, h - down, blend);
    }
    SelectObject(dc, old);
    DeleteDC(dc);
}

unsafe fn draw(ui: &Ui, w: i32, h: i32) -> HBITMAP {
    let bmp = CreateCompatibleBitmap(ui.dc, w, h);
    let dc = CreateCompatibleDC(ui.dc);
    let old = SelectObject(dc, bmp);
    PatBlt(dc, 0, 0, w, h, BLACKNESS); // white text stays readable if the picture cannot be drawn
    if let Some(stream) = SHCreateMemStream(Some(PICTURE)) {
        let (mut g, mut pic) = (null_mut::<GpGraphics>(), null_mut::<GpBitmap>());
        GdipCreateFromHDC(dc, &mut g);
        if GdipCreateBitmapFromStream(stream.as_raw(), &mut pic) == 0 {
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf); // or the bicubic edge mixes with nothing and shows as a line
            GdipDrawImageRectI(g, pic as *mut GpImage, 0, 0, w, h);
            GdipDisposeImage(pic as *mut GpImage);
        }
        GdipDeleteGraphics(g);
    }
    SelectObject(dc, old);
    DeleteDC(dc);
    bmp
}
