//! What moves in the window: the shell on its way to where the page wants it, a new page coming in, a switch's knob.
use super::*;
use winrust_common::motion::{Spring, enabled};

/// The shell is big: it takes its time, three times as long as a flyout.
const HEAVY: u64 = 3;
/// How long a new page takes to come in, ms.
const COME: f32 = 260.0;

pub(super) fn tick() -> u64 {
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() }
}

pub(super) struct Motion {
    /// The page on screen and since when.
    page: Option<(Page, u64)>,
    sun: Spring,
    knobs: Vec<(Id, Spring)>,
}
impl Motion {
    pub(super) const fn new() -> Self {
        Self { page: None, sun: Spring::rest(DOWN), knobs: Vec::new() }
    }

    /// The page about to be painted: whatever is not where it wants it sets off.
    pub(super) fn meet(&mut self, page: Page, v: &View, now: u64) {
        let new = self.page.is_none_or(|(p, _)| p != page);
        if new {
            self.page = Some((page, now));
        }
        if let Some(to) = v.sun.filter(|to| *to != self.sun.to) {
            self.sun = self.sun.turn(to, now / HEAVY);
        }
        let on = v.items.iter().filter_map(|i| match i.look { Look::Toggle(on) => Some((i.id, on as u8 as f32)), _ => None });
        self.knobs = on.map(|(id, to)| (id, match self.knobs.iter().find(|k| k.0 == id && !new) {
            Some((_, s)) if s.to == to => *s,
            Some((_, s)) => s.turn(to, now),
            None => Spring::rest(to),
        })).collect();
    }

    pub(super) fn paint(&self, now: u64, f: impl FnOnce(&Moving)) {
        let t = match self.page { Some((_, since)) if enabled() => (now.saturating_sub(since) as f32 / COME).min(1.0), _ => 1.0 };
        let knob = |id, on| self.knobs.iter().find(|k| k.0 == id).map_or(on as u8 as f32, |k| k.1.at(now).0);
        f(&Moving { sun: self.sun.at(now / HEAVY).0, shown: 1.0 - (1.0 - t).powi(3), knob: &knob })
    }

    /// Another frame is needed.
    pub(super) fn going(&self, now: u64) -> bool {
        enabled() && (self.page.is_some_and(|(_, since)| now.saturating_sub(since) < COME as u64) || !self.sun.settled(now / HEAVY, 0.3) || self.knobs.iter().any(|k| !k.1.settled(now, 0.01)))
    }
}
