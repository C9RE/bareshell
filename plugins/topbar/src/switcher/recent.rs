//! Remember the last Alt+Tab handoff and the order before Show desktop. A minimized source can sink to the
//! bottom of the Z-order before the next Alt+Tab.
use super::*;

static TOGGLING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0); // Show desktop presses still at work

thread_local! {
    static DESKTOP: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) }; // the cards Show desktop minimized, in their order before it
    static LAST: Cell<Option<(HWND, HWND)>> = const { Cell::new(None) };
}

/// A modal popup can hold focus while only its owner has a card. Prefer an
/// exact card, then the nearest listed owner (the root may be a hidden proxy).
pub(super) fn card_for(mut w: HWND, cards: &[HWND]) -> Option<HWND> {
    for _ in 0..16 {
        if w.is_null() { break; }
        if cards.contains(&w) { return Some(w); }
        w = unsafe { GetWindow(w, GW_OWNER) };
    }
    None
}

pub(super) fn remember(from: HWND, to: HWND) {
    restored(to);
    let from = SW.with_borrow(|(cards, _)| card_for(from, cards));
    LAST.set(from.filter(|&w| w != to).map(|w| (w, to)));
}

pub(super) unsafe fn live_order(windows: &[HWND], front: HWND) -> Vec<HWND> {
    let wins: Vec<_> = windows.iter().map(|&w| (w, GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0)).collect();
    order(&wins, front)
}

/// The Show desktop shortcut: notes the order of the cards, then minimizes the windows (or brings them back) on a worker.
pub(crate) unsafe fn show_desktop() {
    use winrust_common::desktop;
    let mut cards: Vec<HWND> = Vec::new();
    EnumWindows(Some(collect), &mut cards as *mut _ as LPARAM);
    if cards.iter().any(|&w| IsIconic(w) == 0) {
        let fg = GetForegroundWindow();
        let front = card_for(fg, &cards).unwrap_or(fg);
        cards = live_order(&cards, front);
        apply_desktop(&mut cards, front);
        DESKTOP.set(cards);
    }
    TOGGLING.fetch_add(1, Relaxed);
    let started = crate::shared::spawn(|| {
        if desktop::primary_only() { desktop::toggle_primary_report(); } else { desktop::toggle_report(); }
        TOGGLING.fetch_sub(1, Relaxed);
    });
    if !started {
        TOGGLING.fetch_sub(1, Relaxed);
        DESKTOP.take();
    }
}

/// Puts the cards in their order before Show desktop. True: the user is in none of them, so the first one is next.
pub(super) unsafe fn apply_desktop(cards: &mut [HWND], front: HWND) -> bool {
    // while the windows go, Windows gives the focus to each of them in turn: nobody chose those
    let passing = TOGGLING.load(Relaxed) != 0 || IsIconic(front) != 0;
    desktop_order(cards, front, passing)
}

/// Windows already brought back keep their live order; the ones still minimized follow in their old one.
fn desktop_order(cards: &mut [HWND], front: HWND, passing: bool) -> bool {
    DESKTOP.with_borrow_mut(|saved| {
        if !cards.iter().any(|w| saved.contains(w)) { return false; }
        let active = cards.contains(&front) && !(passing && saved.contains(&front));
        if active { saved.retain(|&w| w != front); }
        cards.sort_by_cached_key(|w| saved.iter().position(|s| s == w));
        !active
    })
}

pub(super) fn order(wins: &[(HWND, bool)], front: HWND) -> Vec<HWND> {
    let mut cards = alt_order::switcher_order(wins, Some(front));
    alt_order::keep_previous(&mut cards, front, LAST.get());
    cards
}

pub(crate) fn foreground(w: HWND) {
    if w != SWWND.get() && LAST.get().is_some_and(|(_, to)| card_for(w, &[to]).is_none()) {
        LAST.set(None);
    }
}

/// `w` is no longer minimized: its place is the live one again.
pub(crate) fn restored(w: HWND) {
    DESKTOP.with_borrow_mut(|saved| saved.retain(|&card| card != w));
}

pub(crate) fn forget(w: HWND) {
    restored(w);
    if LAST.get().is_some_and(|(from, to)| from == w || to == w) {
        LAST.set(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn after_show_desktop_the_cards_keep_their_old_order() {
        let [a, b, c] = [1, 2, 3].map(|i| i as HWND);
        DESKTOP.set(vec![a, b, c]);
        let mut cards = [c, b, a];
        assert!(desktop_order(&mut cards, c, true), "the focus only passed through c");
        assert_eq!(cards, [a, b, c]);
        restored(a); // the first Alt+Tab
        let mut cards = [a, c, b];
        assert!(!desktop_order(&mut cards, a, false));
        assert_eq!(cards, [a, b, c]);
        forget(b);
        assert_eq!(DESKTOP.take(), [c]);
        assert!(!desktop_order(&mut cards, null_mut(), false), "nothing noted: the live order");
    }

    #[test]
    fn a_window_brought_back_leads_the_ones_still_minimized() {
        let [a, b, c, d] = [1, 2, 3, 4].map(|i| i as HWND);
        DESKTOP.set(vec![a, b, c, d]);
        restored(b);
        let mut cards = [b, d, c, a];
        assert!(!desktop_order(&mut cards, b, false));
        assert_eq!(cards, [b, a, c, d]);
        DESKTOP.take();
    }

    // Hidden native windows model a disabled owner and its modal popup without taking focus.
    fn window(owner: HWND, style: u32) -> HWND {
        let w = unsafe { CreateWindowExA(0, c"STATIC".as_ptr().cast(), null(), WS_POPUP | style,
            0, 0, 100, 100, owner, null_mut(), null_mut(), null()) };
        assert!(!w.is_null());
        w
    }

    fn with_dialog(check: impl FnOnce(HWND, HWND, HWND, HWND)) {
        let owner = window(null_mut(), WS_DISABLED);
        let dialog = window(owner, 0);
        let other = window(null_mut(), 0);
        let third = window(null_mut(), 0);
        SW.set((vec![owner, other, third], 1));
        check(owner, dialog, other, third);
        LAST.set(None);
        SW.take();
        unsafe { DestroyWindow(owner); DestroyWindow(other); DestroyWindow(third); }
    }

    #[test]
    fn nested_dialog_prefers_the_nearest_card_and_respects_filtered_windows() {
        with_dialog(|owner, dialog, other, _| {
            let nested = window(dialog, 0);
            assert_eq!(card_for(nested, &[owner, dialog]), Some(dialog));
            assert_eq!(card_for(nested, &[owner]), Some(owner));
            assert_eq!(card_for(nested, &[other]), None);
            assert_eq!(card_for(dialog, &[owner, dialog]), Some(dialog));
        });
    }

    #[test]
    fn switch_from_owned_dialog_remembers_the_listed_owner() {
        with_dialog(|owner, dialog, other, third| {
            remember(dialog, other);
            foreground(other);
            assert_eq!(order(&[(other, false), (third, false), (owner, true)], other), [other, owner, third]);
        });
    }

    #[test]
    fn switch_to_owned_dialog_keeps_the_previous_app_until_focus_moves_elsewhere() {
        with_dialog(|owner, dialog, other, third| {
            remember(other, owner);
            foreground(dialog);
            let wins = [(owner, false), (third, false), (other, false)];
            let front = card_for(dialog, &[other, third, owner]).unwrap();
            assert_eq!(order(&wins, front), [owner, other, third]);
            foreground(third);
            assert_eq!(order(&wins, owner), [owner, third, other]);
        });
    }
}
