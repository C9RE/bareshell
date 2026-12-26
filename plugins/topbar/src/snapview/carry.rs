//! A window carried by its preview card: while the card is dragged, a see-through copy shows where the window will land,
//! and the drop puts it there. The screen edges snap by the same rule as a window dragged by its title bar.

use super::cache::{MonitorSnap, drop_edges, hover_edge, pick_monitor};
use super::overlay::{PREVIEW, Pmv2, hide, refresh_accent, show_at, window};
use super::window::snapshot_monitors;
use super::*;
use windows_sys::Win32::Foundation::SIZE;
use windows_sys::Win32::Graphics::Dwm::*;

/// What is carried, and where a drop would put it.
struct Carry {
    w: HWND,
    size: (i32, i32), // its size when it is neither maximized nor minimized
    dpi: i32,         // the scale that size belongs to
    home: Rt,         // the monitor it comes from
    max: bool,        // it is maximized, or would be once restored
    snaps: bool,
    mons: Vec<MonitorSnap>,
    dwell: Dwell,
    thumb: isize,
}

/// Where the window goes: the rectangle, and whether it is maximized there.
#[derive(Clone, Copy)]
pub(crate) struct Landing { rect: RECT, max: bool }

thread_local! {
    static CARRY: RefCell<Option<Carry>> = const { RefCell::new(None) };
}

/// Its place with the pointer on the middle of its title bar: its own size at the new monitor's scale, all of it on the
/// work area `a`.
pub(crate) fn floating(pt: POINT, size: (i32, i32), from_dpi: i32, dpi: i32, a: RECT) -> RECT {
    let scale = |v: i32| (i64::from(v) * i64::from(dpi) / i64::from(from_dpi.max(1))) as i32;
    let (w, h) = (scale(size.0), scale(size.1));
    let (left, top) = (pt.x - w / 2, pt.y - 16 * dpi / 96);
    let mut r = RECT { left, top, right: left + w, bottom: top + h };
    crate::placement::clamp_rect(&mut r, a);
    r
}

unsafe fn begin(w: HWND) -> Option<Carry> {
    let mut wp: WINDOWPLACEMENT = zeroed();
    wp.length = size_of::<WINDOWPLACEMENT>() as u32;
    if window().is_null() || GetWindowPlacement(w, &mut wp) == 0 {
        return None;
    }
    let mut r: RECT = zeroed();
    GetWindowRect(w, &mut r);
    let small = IsIconic(w) != 0;
    let mons = snapshot_monitors();
    let on = |r: RECT| pick_monitor(&mons, POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 });
    let shown = on(r)?;
    if small || IsZoomed(w) != 0 {
        r = wp.rcNormalPosition;
    }
    let own = on(r)?; // where its own size belongs: a maximized window can be on another monitor than that
    let home = if small { own } else { shown };
    refresh_accent();
    let max = IsZoomed(w) != 0 || small && wp.flags & WPF_RESTORETOMAXIMIZED != 0;
    let snaps = crate::opt(crate::Opt::NoDragSnap) == 0 && GetWindowLongW(w, GWL_STYLE) as u32 & WS_THICKFRAME != 0;
    Some(Carry { w, size: (r.right - r.left, r.bottom - r.top), dpi: own.dpi, home: home.monitor, max, snaps, mons, dwell: Dwell::default(), thumb: 0 })
}

impl Carry {
    /// Off the edges: at the pointer, or maximized when a maximized window comes to another monitor.
    fn free(&self, pt: POINT) -> Option<Landing> {
        let m = pick_monitor(&self.mons, pt)?;
        let work = RECT { left: m.work.0, top: m.work.1, right: m.work.2, bottom: m.work.3 };
        if self.max && m.monitor != self.home {
            return Some(Landing { rect: work, max: true });
        }
        Some(Landing { rect: floating(pt, self.size, self.dpi, m.dpi, work), max: false })
    }

    /// The live picture of the window, over the whole see-through copy.
    unsafe fn picture(&mut self, r: RECT) {
        if self.thumb == 0 && DwmRegisterThumbnail(PREVIEW.get(), self.w, &mut self.thumb) != 0 {
            self.thumb = 0;
            return;
        }
        let mut src = SIZE { cx: 0, cy: 0 };
        DwmQueryThumbnailSourceSize(self.thumb, &mut src);
        let p = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
            rcDestination: RECT { left: 0, top: 0, right: r.right - r.left, bottom: r.bottom - r.top },
            rcSource: zeroed(),
            opacity: 255,
            fVisible: (src.cx > 0 && IsIconic(self.w) == 0) as i32,
            fSourceClientAreaOnly: 0,
        };
        DwmUpdateThumbnailProperties(self.thumb, &p);
    }
}

/// The card of window `w` is being dragged and the pointer is off the previews: shows where a drop would put the window.
/// `above`: the previews' own window, which stays on top.
pub(crate) unsafe fn carry(w: HWND, above: HWND) {
    let _pm = Pmv2::enter();
    CARRY.with_borrow_mut(|c| {
        if c.as_ref().is_none_or(|c| c.w != w) {
            *c = begin(w);
        }
        let Some(c) = c else { return };
        let mut pt: POINT = zeroed();
        GetCursorPos(&mut pt);
        let edge = if c.snaps { hover_edge(pt, &c.mons) } else { None };
        let at = tick(&mut c.dwell, edge, GetTickCount64()).or_else(|| c.free(pt).map(|l| l.rect));
        let Some(r) = at else { return };
        show_at(above, r);
        c.picture(r);
    });
}

/// The pointer is back over the previews or the bar: a drop here moves nothing, so nothing is shown.
pub(crate) unsafe fn carry_pause() {
    CARRY.with_borrow_mut(|c| {
        if let Some(c) = c {
            c.dwell = Dwell::default();
            hide(PREVIEW.get());
        }
    });
}

/// The drag is over. Returns where the window goes when it was dropped at the pointer.
pub(crate) unsafe fn carry_end() -> Option<Landing> {
    let c = CARRY.take()?;
    if c.thumb != 0 {
        DwmUnregisterThumbnail(c.thumb);
    }
    hide(PREVIEW.get());
    let _pm = Pmv2::enter();
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    let [rested, plain] = if c.snaps { drop_edges(pt, &c.mons) } else { [None; 2] };
    match drop_target(&c.dwell, rested, plain, GetTickCount64()) {
        Some((e, rect)) => Some(Landing { rect, max: e == Edge::Max }),
        None => c.free(pt),
    }
}

/// Puts window `w` where it was dropped and brings it to the front. On a thread of its own: the window's program answers
/// for every step, and a slow one must not hold up the bar.
pub(crate) fn land(w: HWND, to: Landing) {
    let raw = w as isize;
    crate::shared::spawn(move || unsafe {
        let w = raw as HWND;
        if IsHungAppWindow(w) != 0 {
            return;
        }
        let _pm = Pmv2::enter();
        let mut wp: WINDOWPLACEMENT = zeroed();
        wp.length = size_of::<WINDOWPLACEMENT>() as u32;
        if (IsIconic(w) != 0 || IsZoomed(w) != 0) && GetWindowPlacement(w, &mut wp) != 0 {
            // straight to its new place: restored first, it would show up at the old one for a moment
            if !to.max {
                wp.rcNormalPosition = to.rect;
            }
            wp.flags = 0;
            wp.showCmd = SW_SHOWNOACTIVATE as u32;
            SetWindowPlacement(w, &wp);
        }
        if to.max {
            // maximizing takes the monitor the window is on: it goes there first, at its own size
            let mut r: RECT = zeroed();
            GetWindowRect(w, &mut r);
            crate::placement::clamp_rect(&mut r, to.rect);
            window::put(w, r);
            ShowWindow(w, SW_MAXIMIZE);
        } else {
            window::put(w, to.rect);
        }
        PostMessageW(crate::BAR.load(Relaxed) as HWND, crate::FOCUS_WIN, w as WPARAM, 0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: RECT = RECT { left: 1920, top: 0, right: 3840, bottom: 1032 };

    #[test]
    fn the_window_hangs_from_the_pointer_by_its_title_bar() {
        assert_eq!(t(floating(POINT { x: 2800, y: 200 }, (800, 600), 96, 96, WORK)), (2400, 184, 3200, 784));
    }

    #[test]
    fn it_stays_on_the_monitor_it_is_dropped_on() {
        assert_eq!(t(floating(POINT { x: 1930, y: 1000 }, (800, 600), 96, 96, WORK)), (1920, 432, 2720, 1032));
        assert_eq!(t(floating(POINT { x: 2800, y: 10 }, (5000, 3000), 96, 96, WORK)), (1920, 0, 3840, 1032));
    }

    #[test]
    fn it_keeps_its_apparent_size_on_a_monitor_with_another_scale() {
        assert_eq!(t(floating(POINT { x: 2800, y: 200 }, (1200, 900), 144, 96, WORK)), (2400, 184, 3200, 784));
    }
}
