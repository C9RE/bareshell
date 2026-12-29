//! Pure shortcut-table matchers for the low-level keyboard hook.

use super::*;

/// The modifiers Windows holds around the F22 it injects for a three-finger tap set to "Search": exactly Win+Ctrl+Shift.
pub(super) fn touchpad_search_tap(win: bool, ctrl: bool, shift: bool, alt: bool) -> bool {
    win && ctrl && shift && !alt
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ShellHook { Files, Desktop, Settings, Terminal }

pub(super) fn match_shell_hook(table: &i18n::shortcuts::Table, cur: u32, vk: u32) -> Option<ShellHook> {
    [
        (Action::ShellOpenFiles, ShellHook::Files),
        (Action::ShellShowDesktop, ShellHook::Desktop),
        (Action::ShellOpenSettings, ShellHook::Settings),
        (Action::ShellOpenTerminal, ShellHook::Terminal),
    ]
    .into_iter()
    .find_map(|(act, hook)| table[act as usize].matches(cur, vk).then_some(hook))
}

/// Default Win+E belongs to WinRust only while its file manager replaces Explorer. Otherwise leave the key
/// to Windows or to another file manager's integration (e.g. Arke, #1070); a user's own remap is still ours.
pub(super) fn owns_shell_hook(act: ShellHook, files_default: bool, has_file_manager: bool) -> bool {
    act != ShellHook::Files || !files_default || has_file_manager
}

pub(super) fn match_window_mgmt_hook(table: &i18n::shortcuts::Table, cur: u32, vk: u32, explorer_up: bool) -> Option<(u32, usize, isize)> {
    use i18n::shortcuts::Action;
    for (act, msg, wp, lp) in [
        (Action::BarSnapLeft, WIN_ARROW, 0, 0),
        (Action::BarSnapRight, WIN_ARROW, 1, 0),
        (Action::BarSnapUp, WIN_ARROW, 2, 0),
        (Action::BarSnapDown, WIN_ARROW, 3, 0),
        (Action::BarMoveLeftMonitor, WIN_ARROW, 0, 1),
        (Action::BarMoveRightMonitor, WIN_ARROW, 1, 1),
        (Action::BarMinimizeAll, WIN_MIN, 0, 0),
        (Action::BarRestoreAll, WIN_MIN, 1, 0),
        (Action::BarMinimizeOthers, WIN_MIN, 2, 0),
    ] {
        let configured = table[act as usize];
        if (!explorer_up || configured != act.default()) && configured.matches(cur, vk) {
            return Some((msg, wp, lp));
        }
    }
    None
}

pub(super) fn matches_win_q_fallback(table: &i18n::shortcuts::Table, cur: u32, vk: u32) -> bool {
    use i18n::shortcuts::{self as sc, Action};
    vk == 0x51
        && cur == sc::MOD_WIN
        && table[Action::SearchWinS as usize] == Action::SearchWinS.default()
        && !sc::ALL.iter().any(|&a| a.global() && table[a as usize].matches(sc::MOD_WIN, 0x51))
}

pub(super) fn matches_emoji_hook(table: &i18n::shortcuts::Table, cur: u32, vk: u32, explorer_up: bool) -> bool {
    use i18n::shortcuts::{self as sc, Action};
    let configured = table[Action::BarEmoji as usize];
    let is_default = configured == Action::BarEmoji.default();
    if (!explorer_up || !is_default) && configured.matches(cur, vk) {
        return true;
    }
    !explorer_up
        && is_default
        && cur == sc::MOD_WIN
        && vk == VK_OEM_1 as u32
        && !sc::ALL.iter().any(|&a| a.global() && table[a as usize].matches(sc::MOD_WIN, VK_OEM_1 as u32))
}

/// Whether this event is a new press of a Win+key shortcut, not the auto-repeat of the key in `held`.
pub(super) fn first_press(held: &AtomicU32, vk: u32, down: bool) -> bool {
    down && held.swap(vk, Relaxed) != vk
}

/// The key in `WIN_HELD` after this event. Pressing Win clears it too: a release on the UAC or lock screen never gets here.
pub(super) fn held_after(held: u32, vk: u32, down: bool) -> u32 {
    let win = matches!(vk as u16, VK_LWIN | VK_RWIN);
    let over = if down { win } else { held == vk };
    if over { 0 } else { held }
}

/// The Alt keys Windows still holds down although their release already went by.
pub(super) fn stuck_alt(seen: u8, system: u8) -> u8 {
    let mut stuck = system & !seen;
    if seen != 0 { stuck &= !4; }
    stuck
}

/// System Alt state as recovery bits: LAlt (1), RAlt (2), and generic `VK_MENU` (4) when neither L/R key reports
/// down. Windows keeps the generic `VK_MENU` state set by injected Alt-down apart from L/R; an L/R release or
/// L/R-only recovery never clears it, so a game that exits fullscreen mid-injection leaves every key Alt+key (#4387).
/// Windows can set generic `VK_MENU` just before L/R for a real press, so bit 4 is only reported when L/R are up.
pub(super) fn alt_system_bits(lmenu_down: bool, rmenu_down: bool, generic_down: bool) -> u8 {
    let lr = lmenu_down as u8 | (rmenu_down as u8) << 1;
    lr | ((generic_down && lr == 0) as u8) << 2
}

/// Tracks LAlt (1) and RAlt (2) from events the hook sees.
pub(super) fn alt_down_after(seen: u8, vk: u32, down: bool) -> u8 {
    let bit = match vk as u16 { VK_LMENU => 1, VK_RMENU => 2, VK_MENU if !down => 3, _ => return seen };
    if down { seen | bit } else { seen & !bit }
}

/// Stuck Win keys to release on a non-Win key-down or foreground switch, skipping remote desktop sessions.
pub(super) fn win_recovery_mask(seen: u8, system: u8, remote_fg: bool) -> u8 {
    if remote_fg { return 0; }
    super::synth::stuck_win(seen, system)
}

/// Stuck Alt keys to release on a non-Alt key-down, skipping AltGr (`Ctrl+RAlt`), remote desktop, and active Alt+Tab.
/// Generic `VK_MENU` (4) is also masked under Ctrl: Windows may set it just before RAlt for a real AltGr chord.
pub(super) fn alt_recovery_mask(seen: u8, system: u8, ctrl_down: bool, remote_fg: bool, switching: bool) -> u8 {
    if remote_fg || switching { return 0; }
    let stuck = stuck_alt(seen, system);
    if ctrl_down { stuck & !(2 | 4) } else { stuck }
}

/// `(vk, extended)` releases for the bits `alt_recovery_mask` returns: LAlt (1), RAlt (2), generic Alt (4).
pub(super) fn alt_release_targets(stuck: u8) -> impl Iterator<Item = (u16, bool)> {
    [(1, VK_LMENU, false), (2, VK_RMENU, true), (4, VK_MENU, false)]
        .into_iter()
        .filter_map(move |(bit, vk, ext)| (stuck & bit != 0).then_some((vk, ext)))
}

/// Whether `RecoverRelease` should inject a release: skip when the key cleared or was re-pressed, and keep AltGr
/// (`Ctrl+RAlt`, plus generic `VK_MENU` which Windows may report first under Ctrl) safe.
pub(super) fn should_release_stuck_alt(vk: u16, async_down: bool, tracked_down: bool, ctrl_down: bool) -> bool {
    async_down && !tracked_down && !(ctrl_down && matches!(vk, VK_RMENU | VK_MENU))
}

/// Whether the bar takes this event of a volume key: decided on the first press, the same for its repeats and its release, so
/// that no program sees half a press. `held`: the decision for a key that is down.
pub(super) fn volume_press(held: &mut Option<bool>, down: bool, ours: bool) -> bool {
    if down { *held.get_or_insert(ours) } else { held.take().unwrap_or(false) }
}

/// Whether a Win press may still open Start by itself: no other Win key and no modifier is down (`mods` counts the new Win).
pub(super) fn lone_win(prev_win: u8, mods: u32) -> bool {
    prev_win == 0 && mods & !sc::MOD_WIN == 0
}

/// The lock keys: the system toggles them on the press itself, so a key the hook eats never reaches the
/// toggle (no Caps/Num/Scroll Lock state, LED included, #2936). The generic swallow paths must let them
/// through; an explicit configured shortcut on one still goes through `handle_shortcuts`.
pub(super) fn is_lock_key(vk: u32) -> bool {
    matches!(vk as u16, VK_CAPITAL | VK_NUMLOCK | VK_SCROLL)
}

/// Only swallow a key-down during stuck-modifier recovery when a synthetic release was actually queued and the key
/// itself is neither a modifier nor a lock key (eating a modifier desyncs its own tracked state, eating a lock
/// key loses the toggle; eating when blocked freezes input).
pub(super) fn should_swallow_on_recovery(queued: bool, vk: u32) -> bool {
    queued && !sc::is_modifier_vk(vk) && !is_lock_key(vk)
}

/// Swallow a fresh `Win` down when `SendInput` is blocked and Explorer is running (so stock Start cannot be
/// masked), unless Windows already considers that `Win` key stuck down (#3152). When Explorer is absent (#3941),
/// never swallow `Win` so third-party `Win+` shortcuts (e.g. PowerToys `Win+Ctrl+T`) keep seeing the real key.
pub(super) fn should_swallow_win_down(blocked: bool, sys_down: bool, explorer_up: bool) -> bool {
    explorer_up && blocked && !sys_down
}

/// Whether a lone `Win` release opens our Start menu: when `[0xE8, Win-up]` was queued to suppress Explorer's Start,
/// or whenever Explorer is absent (no stock Start can double-open even if `SendInput` is blocked, #3941).
pub(super) fn should_open_start_on_win_up(queued: bool, explorer_up: bool) -> bool {
    queued || !explorer_up
}

/// Synthetic mask events that mark `Win` as used by a chord (`0xE8` key-down used by Windows/WinRust, or `0xFF`
/// key-up/down injected by third-party hooks such as PowerToys and AutoHotkey, #3941).
pub(super) fn is_win_mask_vk(vk: u32, down: bool) -> bool {
    (vk == 0xE8 && down) || vk == 0xFF
}

/// True when a `Win+<key>` chord requested `0xE8` masking during this `Win` hold and `kb-synth` has not confirmed it yet.
pub(super) fn chord_needs_masked_release(chord_needs_e8: bool, session: u64, masked_session: u64) -> bool {
    chord_needs_e8 && session != 0 && masked_session != session
}

/// Tracks consecutive `RecoverRelease` attempts where `SendInput` returned success yet the key stayed logically down
/// (UIPI or kernel anti-cheat silent drop): two consecutive drops trip `SENDINPUT_BLOCKED` so recovery never loops.
pub(super) fn drop_streak_blocks(still_stuck: bool, streak: u8) -> (u8, bool) {
    if !still_stuck { return (0, false); }
    let next = streak.saturating_add(1);
    (next, next >= 2)
}

/// Windows UIPI blocks `SendInput` to higher-integrity targets and to UIAccess targets at the same integrity level.
pub(super) fn uipi_blocks_send_input(my_il: u32, my_uiaccess: bool, fg_il: u32, fg_uiaccess: bool) -> bool {
    fg_il > my_il || (fg_il == my_il && fg_uiaccess && !my_uiaccess)
}

#[test]
fn a_volume_key_goes_one_way_from_press_to_release() {
    let mut held = None;
    // Ctrl let go before the key itself: still the other program's
    assert_eq!([(true, false), (true, true), (false, true)].map(|(down, ours)| volume_press(&mut held, down, ours)), [false; 3]);
    // Ctrl pressed while the key repeats: still the bar's
    assert_eq!([(true, true), (true, false), (false, false)].map(|(down, ours)| volume_press(&mut held, down, ours)), [true; 3]);
    assert!(!volume_press(&mut held, false, true), "a release without its press is left alone");
}

#[test]
fn a_modifier_held_before_win_never_opens_start() {
    assert!(lone_win(0, sc::MOD_WIN));
    assert!(!lone_win(1, sc::MOD_WIN));
    for held in [sc::MOD_CONTROL, sc::MOD_SHIFT, sc::MOD_ALT] {
        assert!(!lone_win(0, held | sc::MOD_WIN));
    }
}

#[test]
fn lock_keys_are_the_three_toggles_only() {
    for vk in [VK_CAPITAL, VK_NUMLOCK, VK_SCROLL] {
        assert!(is_lock_key(vk as u32), "vk {vk:#x}");
    }
    for vk in [b'A' as u16, VK_F1, VK_LWIN, VK_CAPITAL + 1, VK_SCROLL + 1] {
        assert!(!is_lock_key(vk as u32), "vk {vk:#x}");
    }
}

#[test]
fn a_held_win_shortcut_acts_once_per_press() {
    const WIN: u32 = VK_LWIN as u32;
    let presses = |keys: &[(u32, bool)]| {
        let held = AtomicU32::new(0);
        keys.iter().filter(|&&(vk, down)| {
            held.store(held_after(held.load(Relaxed), vk, down), Relaxed);
            vk != WIN && first_press(&held, vk, down)
        }).count()
    };
    let (win, one, one_up, two) = ((WIN, true), (0x31, true), (0x31, false), (0x32, true));
    assert_eq!(presses(&[win, one, one, one, one_up]), 1, "auto-repeat");
    assert_eq!(presses(&[win, one, one_up, one, one_up]), 2, "pressed twice while Win stays down");
    assert_eq!(presses(&[win, one, two, two]), 2, "another key");
    // UAC or the lock screen took the releases: the next Win press starts over
    assert_eq!(presses(&[win, one, win, one]), 2, "a lost release");
}
