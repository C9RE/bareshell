//! Windows' "Animation effects" switch (Settings -> Accessibility -> Visual effects), read through
//! SPI_GETCLIENTAREAANIMATION. Every self-drawn WinRust animation follows it, as wintools always did: when it is off,
//! hover and press highlights, slides, fades and the island's spring jump straight to their end state.
//!
//! The value is cached for about a second, like the language file: painters may ask once per frame and button without
//! a system call each time, and a change in Settings shows up on the next frames.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

static ON: AtomicBool = AtomicBool::new(true);
static READ_AT: AtomicU64 = AtomicU64::new(0);

/// Whether Windows' animation effects are on.
pub fn enabled() -> bool {
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
    let now = unsafe { GetTickCount64() };
    let at = READ_AT.load(Relaxed);
    if at == 0 || now.saturating_sub(at) >= 1000 {
        let mut on = 1i32;
        unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut on as *mut i32).cast(), 0) };
        ON.store(on != 0, Relaxed);
        READ_AT.store(now, Relaxed);
    }
    ON.load(Relaxed)
}

/// Movement that behaves like a weight on a spring: it can be sent somewhere else at any moment and turns from where it
/// is, at the speed it has, instead of starting over. The state at any time follows from the start alone, so a missed
/// frame changes nothing. The caller asks for frames only until `settled`.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    from: f32,
    speed: f32, // per second, at `since`
    pub to: f32,
    since: u64, // ms
}

/// How fast it goes (rad/s) and how much of the swing is taken out (1.0: none left).
const PULL: f32 = 24.0;
const DAMP: f32 = 0.78;

impl Spring {
    /// At rest at `at`.
    pub const fn rest(at: f32) -> Self {
        Self { from: at, speed: 0.0, to: at, since: 0 }
    }

    /// From `from`, already moving at `speed` a second, to `to`.
    pub const fn new(from: f32, speed: f32, to: f32, now: u64) -> Self {
        Self { from, speed, to, since: now }
    }

    /// Where it is, and its speed a second. With Windows' animation effects off it is there already.
    pub fn at(&self, now: u64) -> (f32, f32) {
        if enabled() { self.swing(now) } else { (self.to, 0.0) }
    }

    fn swing(&self, now: u64) -> (f32, f32) {
        let t = now.saturating_sub(self.since) as f32 / 1000.0;
        let w = PULL * (1.0 - DAMP * DAMP).sqrt();
        let (a, k) = (self.from - self.to, DAMP * PULL);
        let b = (self.speed + k * a) / w;
        let (sin, cos) = (w * t).sin_cos();
        let e = (-k * t).exp();
        (self.to + e * (a * cos + b * sin), e * ((b * w - k * a) * cos - (a * w + k * b) * sin))
    }

    /// Sends it to `to` from where it is now, at the speed it has now.
    pub fn turn(&self, to: f32, now: u64) -> Self {
        let (from, speed) = self.at(now);
        Self { from, speed, to, since: now }
    }

    /// Nothing more to see: less than `near` from its goal, and too slow to leave it again.
    pub fn settled(&self, now: u64, near: f32) -> bool {
        let (x, v) = self.at(now);
        (x - self.to).abs() < near && v.abs() < near * PULL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spring_arrives_soon_and_swings_past_only_a_little() {
        let s = Spring::new(0.0, 0.0, 1.0, 1000);
        assert_eq!(s.swing(1000), (0.0, 0.0));
        let top = (0..600).map(|t| s.swing(1000 + t).0).fold(0.0, f32::max);
        assert!(top > 1.0 && top < 1.03, "{top}");
        let (x, v) = s.swing(1300);
        assert!((x - 1.0).abs() < 0.02 && v.abs() < 0.5, "{x} {v}");
        assert_eq!(s.swing(9000).0, 1.0);
    }

    #[test]
    fn turned_halfway_it_neither_jumps_nor_stops() {
        let s = Spring::new(0.0, 0.0, 1.0, 1000);
        let (x, v) = s.swing(1060);
        assert!(x > 0.2 && x < 0.8 && v > 1.0);
        let back = Spring { from: x, speed: v, to: 0.0, since: 1060 };
        assert_eq!(back.swing(1060).0, x);
        assert!((back.swing(1060).1 - v).abs() < 0.001);
        assert!(back.swing(1068).0 > x, "it still goes on for a moment");
        assert!(back.swing(1500).0.abs() < 0.01);
    }

    #[test]
    fn the_speed_is_the_slope_of_the_way() {
        let s = Spring::new(3.0, -40.0, 1.0, 0);
        for t in [5, 40, 90, 200] {
            let slope = (s.swing(t + 1).0 - s.swing(t - 1).0) * 500.0;
            assert!((slope - s.swing(t).1).abs() < 0.5, "at {t}: {slope} {}", s.swing(t).1);
        }
    }
}
