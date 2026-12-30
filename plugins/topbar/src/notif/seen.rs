//! Which notifications the user has already been shown, so that none pops up twice.
use super::Note;
use std::collections::{HashSet, VecDeque};

pub(super) const MAX_SEEN: usize = 1024;

#[derive(Default)]
pub(super) struct Seen {
    pub(super) live: HashSet<u32>,
    pub(super) recent: VecDeque<u32>,
    pub(super) recent_set: HashSet<u32>,
}

impl Seen {
    fn remember_recent(&mut self, id: u32) {
        if self.live.contains(&id) || !self.recent_set.insert(id) {
            return;
        }
        self.recent.push_back(id);
        while self.recent.len() > MAX_SEEN {
            if let Some(old) = self.recent.pop_front() {
                self.recent_set.remove(&old);
            }
        }
    }

    fn take_recent(&mut self, id: u32) {
        if self.recent_set.remove(&id) {
            self.recent.retain(|&x| x != id);
        }
    }
}

pub(super) fn record_seen(seen: &mut Option<Seen>, ids: &[u32]) {
    if let Some(s) = seen.as_mut() {
        for &id in ids {
            s.remember_recent(id);
        }
    }
}

/// Records every notification currently listed in Calendar as seen so a later poll does not re-pop them.
pub(super) fn remember_listed(seen: &mut Option<Seen>, now: &[Note]) { let _ = fresh(seen, now); }

/// Records an opened notification as seen immediately, initializing from the listed panel items if needed.
pub(super) fn mark_seen_in(seen: &mut Option<Seen>, listed: Option<&[Note]>, id: u32) {
    if seen.is_none() && let Some(now) = listed { remember_listed(seen, now); }
    seen.get_or_insert_with(Seen::default).remember_recent(id);
}

/// What is new in `now`; the first look only remembers.
/// Live IDs stay tracked in full, and vanished IDs stay remembered up to `MAX_SEEN`
/// (in last-seen order) so transient gaps or disappear/reappear cycles do not re-toast.
pub(super) fn fresh(seen: &mut Option<Seen>, now: &[Note]) -> Vec<Note> {
    let new_live: HashSet<u32> = now.iter().map(|n| n.id).collect();
    match seen.as_mut() {
        None => {
            *seen = Some(Seen { live: new_live, ..Seen::default() });
            Vec::new()
        }
        Some(s) => {
            let new: Vec<Note> = now.iter().filter(|n| !s.live.contains(&n.id) && !s.recent_set.contains(&n.id)).cloned().collect();
            for n in now {
                s.take_recent(n.id);
            }
            let old_live = std::mem::replace(&mut s.live, new_live);
            for id in old_live {
                if !s.live.contains(&id) {
                    s.remember_recent(id);
                }
            }
            new
        }
    }
}
