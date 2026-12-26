//! The shell behind the welcome and progress pages: one picture, fitted once per window size. scripts/wallpaper.py of the
//! website draws it.
use super::*;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::Interface;

const PICTURE: &[u8] = include_bytes!("../../assets/shell.jpg");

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
