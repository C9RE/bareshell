use super::desktops::{index_in, lock_pressed};
use super::hook_match::{
    alt_down_after, alt_recovery_mask, alt_release_targets, alt_system_bits, should_release_stuck_alt, stuck_alt, touchpad_search_tap,
};
use super::synth::{
    SynthKey, arm_suppress, is_remote_desktop_window, recover_alt_modifiers, remote_win, should_probe_win,
    stuck_win, track_alt_state, win_down_after,
};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_LMENU, VK_LWIN, VK_MENU, VK_RMENU, VK_RWIN};

#[test]
fn touchpad_search_tap_is_win_ctrl_shift_only() {
    assert!(touchpad_search_tap(true, true, true, false));
    assert!(!touchpad_search_tap(true, true, true, true));
    assert!(!touchpad_search_tap(false, true, true, false));
    assert!(!touchpad_search_tap(true, false, true, false));
    assert!(!touchpad_search_tap(true, true, false, false));
}

#[test]
fn send_synth_is_nonblocking_and_respects_blocked_and_unavailable_states() {
    use super::synth::{SynthKey, send_synth};
    let (tx, rx) = std::sync::mpsc::sync_channel(2);
    let lwin = SynthKey::Release { vk: VK_LWIN, extended: true };
    let rwin = SynthKey::Release { vk: VK_RWIN, extended: true };
    assert!(!send_synth(None, false, lwin), "uninitialized worker falls back to real release");
    assert!(!send_synth(Some(&tx), true, lwin), "UIPI-blocked foreground falls back to real release");
    assert!(send_synth(Some(&tx), false, SynthKey::Mask { tag: 0 }));
    assert!(send_synth(Some(&tx), false, lwin));
    assert!(!send_synth(Some(&tx), false, rwin), "full channel must not block");
    assert_eq!(rx.recv().unwrap(), SynthKey::Mask { tag: 0 });
    assert_eq!(rx.recv().unwrap(), lwin);
    drop(rx);
    assert!(!send_synth(Some(&tx), false, lwin), "disconnected worker falls back to real release");
}

#[test]
fn probe_skips_auto_repeat_and_normal_desktop() {
    assert!(!should_probe_win(false, false, false, true));
    assert!(!should_probe_win(true, true, true, true));
    assert!(should_probe_win(true, false, false, true));
    assert!(should_probe_win(false, true, false, true));
    // Without Explorer there is no stock Start to suppress, so probing/swallowing Win is skipped (#3941).
    assert!(!should_probe_win(true, false, false, false));
    assert!(!should_probe_win(false, true, false, false));
    assert!(!should_probe_win(true, true, false, false));
}

#[test]
fn a_win_key_the_remote_client_leaves_opens_our_start() {
    // feeds (taken by the client, Win, down, auto-repeat) events and says whether Start opened
    let run = |keys: &[(bool, bool, bool, bool)]| {
        keys.iter().fold((false, false), |(alone, opened), &(taken, win, down, repeat)| {
            let (alone, start) = remote_win(taken, win, down, repeat, alone);
            (alone, opened || start)
        }).1
    };
    let (down, held, up) = ((false, true, true, false), (false, true, true, true), (false, true, false, false));
    assert!(run(&[down, up]));
    assert!(run(&[down, held, held, up]));
    assert!(!run(&[(true, true, true, false), (true, true, false, false)]), "the client took Win");
    assert!(!run(&[(true, true, true, false), up]), "the client took only the press");
    assert!(!run(&[down, (false, false, true, false), (false, false, false, false), up]), "Win+key");
    assert!(!run(&[down, (false, false, true, false), held, up]), "a repeat after Win+key");
    assert!(!run(&[up]), "Win was pressed before the client came to the front");
}

#[test]
fn a_win_release_over_a_remote_client_clears_only_its_swallowed_press() {
    use super::*;
    // Both Win presses and K were swallowed locally. Focus moved to a VM before the Win releases.
    let k = KBDLLHOOKSTRUCT { vkCode: b'K' as u32, ..Default::default() };
    SWALLOWED_KEYS.with_borrow_mut(|keys| keys.push(k.vkCode));
    REMOTE_FG.store(true, Relaxed);
    SWALLOWED_WIN.store(3, Relaxed);
    let remaining = [VK_LWIN, VK_RWIN].map(|vk| {
        let k = KBDLLHOOKSTRUCT { vkCode: vk as u32, flags: LLKHF_UP, ..Default::default() };
        unsafe { kb_hook(0, WM_KEYUP as _, &k as *const _ as LPARAM) };
        SWALLOWED_WIN.load(Relaxed)
    });
    REMOTE_FG.store(false, Relaxed);
    SWALLOWED_WIN.store(0, Relaxed);
    assert_eq!(remaining, [2, 0]);

    // Win was released first. Don't pass a repeat to the app and then swallow its key-up.
    let pair = [WM_KEYDOWN, WM_KEYUP].map(|msg| unsafe { kb_hook(0, msg as _, &k as *const _ as LPARAM) });
    assert_eq!(pair, [1, 1]);
    assert!(SWALLOWED_KEYS.with_borrow(|keys| keys.is_empty()));
}

#[test]
fn stock_start_suppress_window_arms_when_blocked_or_fullscreen() {
    assert_eq!(arm_suppress(1000, true, false), 0);
    assert_eq!(arm_suppress(1000, false, false), 2200);
    assert_eq!(arm_suppress(1000, true, true), 2200);
}

#[test]
fn only_a_released_win_key_is_stuck() {
    assert_eq!(stuck_win(0, 1), 1);
    assert_eq!(stuck_win(1, 1), 0); // really held
    assert_eq!(stuck_win(2, 3), 1);
    assert_eq!(stuck_win(1, 0), 0); // Windows cannot say (an elevated app in front)
}

#[test]
fn win_down_clears_on_release_and_win_l() {
    let m = win_down_after(0, VK_LWIN as u32, true);
    assert_eq!(m, 1);
    assert_eq!(win_down_after(m, b'E' as u32, true), 1);
    assert_eq!(win_down_after(m, b'L' as u32, true), 0); // Win+L goes to Secure Desktop
    assert_eq!(win_down_after(0, b'L' as u32, true), 0);
    let both = win_down_after(m, VK_RWIN as u32, true);
    assert_eq!(win_down_after(both, VK_LWIN as u32, false), 2);
}

#[test]
fn generic_vk_menu_left_down_is_recovered_as_generic_alt() {
    // #4387: physical Alt press/release leaves the hook clean; a game/Windows can still leave the generic VK_MENU
    // slot down (GetAsyncKeyState(VK_MENU) < 0 while both L/R report up), which L/R releases and physical Alt never clear.
    let seen = alt_down_after(alt_down_after(0, VK_LMENU as u32, true), VK_LMENU as u32, false);
    assert_eq!(seen, 0);
    let sys = alt_system_bits(false, false, true);
    assert_eq!(sys, 4);
    assert_eq!(stuck_alt(seen, sys), 4);
    assert_eq!(alt_recovery_mask(seen, sys, false, false, false), 4);
    assert_eq!(alt_release_targets(4).collect::<Vec<_>>(), [(VK_MENU, false)]);
    assert_eq!(alt_recovery_mask(seen, sys, true, false, false), 0); // Ctrl guards generic Alt (AltGr race)
    assert_eq!(alt_recovery_mask(seen, sys, false, true, false), 0); // remote desktop guard
    assert_eq!(alt_recovery_mask(seen, sys, false, false, true), 0); // active Alt+Tab guard

    // A real L/R Alt also makes GetAsyncKeyState(VK_MENU) true, but must stay L/R recovery, not generic.
    assert_eq!(alt_system_bits(true, false, true), 1);
    assert_eq!(alt_system_bits(false, true, true), 2);
    assert_eq!(alt_system_bits(false, false, false), 0);
    assert_eq!(stuck_alt(1, 4), 0); // stale hook view waits for reset before releasing generic Alt

    // RecoverRelease skips a re-pressed key and keeps Ctrl+RAlt/generic AltGr safe, while still releasing LAlt.
    assert!(should_release_stuck_alt(VK_LMENU, true, false, true));
    assert!(!should_release_stuck_alt(VK_RMENU, true, false, true));
    assert!(!should_release_stuck_alt(VK_MENU, true, false, true));
    assert!(should_release_stuck_alt(VK_MENU, true, false, false));
    assert!(!should_release_stuck_alt(VK_MENU, false, false, false));
    assert!(!should_release_stuck_alt(VK_MENU, true, true, false));
}

#[test]
fn stale_alt_state_with_generic_vk_menu_recovers_on_first_key_and_foreground_switch() {
    let sys = alt_system_bits(false, false, true);
    assert_eq!(sys, 4);

    // Lost LAlt-up: hook still holds LAlt bit while Windows has both physical keys up and generic VK_MENU stuck.
    let state = AtomicU8::new(1);
    let mut queued = Vec::new();
    let mut swallowed = Vec::new();
    let did_swallow = track_alt_state(
        &state, b'A' as u32, true, false, sys, false, false, false,
        |vk, ext| {
            queued.push((vk, ext));
            true
        },
        |vk| swallowed.push(vk),
    );
    assert!(did_swallow, "first unwanted Alt+key-down is swallowed while recovery runs");
    assert_eq!(state.load(Relaxed), 0, "stale ALT_DOWN bits clear before the recovery decision");
    assert_eq!(queued, vec![(VK_MENU, false)]);
    assert_eq!(swallowed, vec![b'A' as u32]);

    // Key-up of the swallowed key and a later repeat neither queue again nor get swallowed.
    assert!(!track_alt_state(
        &state, b'A' as u32, false, false, 0, false, false, false,
        |_, _| panic!("key-up must not queue recovery"),
        |_| panic!("key-up is paired by SWALLOWED_KEYS in hook.rs"),
    ));
    assert!(!track_alt_state(
        &state, b'A' as u32, true, false, 0, false, false, false,
        |_, _| panic!("repeat after recovery must pass"),
        |_| panic!("repeat after recovery must pass"),
    ));

    // Foreground change with the same stale/generic state clears ALT_DOWN and yields RecoverRelease(VK_MENU,false).
    let fg_state = AtomicU8::new(1);
    let mut cmds = Vec::new();
    recover_alt_modifiers(&fg_state, sys, false, false, false, |vk, ext| {
        cmds.push(SynthKey::RecoverRelease { vk, extended: ext });
    });
    assert_eq!(fg_state.load(Relaxed), 0);
    assert_eq!(cmds, vec![SynthKey::RecoverRelease { vk: VK_MENU, extended: false }]);

    // Genuine LAlt held (generic reports true too): no release on key-down or foreground change.
    let held = AtomicU8::new(1);
    let sys_held = alt_system_bits(true, false, true);
    assert_eq!(sys_held, 1);
    assert!(!track_alt_state(
        &held, b'A' as u32, true, false, sys_held, false, false, false,
        |_, _| panic!("held LAlt must not queue recovery"),
        |_| panic!("held LAlt key must pass"),
    ));
    assert_eq!(held.load(Relaxed), 1);
    recover_alt_modifiers(&held, sys_held, false, false, false, |_, _| panic!("held LAlt must not release"));
    assert_eq!(held.load(Relaxed), 1);
    // Physical LAlt key-up pairing clears tracked state without recovery.
    assert!(!track_alt_state(
        &held, VK_LMENU as u32, false, false, 0, false, false, false,
        |_, _| panic!("normal Alt-up must not queue recovery"),
        |_| panic!("normal Alt-up must pass"),
    ));
    assert_eq!(held.load(Relaxed), 0);
}

#[test]
fn alt_recovery_swallow_rechecks_alt_down_and_respects_switcher_and_ctrl_altgr() {
    let sys = alt_system_bits(false, false, true);
    // Physical Alt re-pressed between queueing recovery and the swallow decision: do not swallow the key, since
    // kb-synth will skip the release when ALT_DOWN is set.
    let state = AtomicU8::new(1);
    let did_swallow = track_alt_state(
        &state, b'B' as u32, true, false, sys, false, false, false,
        |_, _| {
            state.store(1, Relaxed); // simulated Alt-down race before swallow
            true
        },
        |_| panic!("racing physical Alt must not lose the key"),
    );
    assert!(!did_swallow);

    // Active Alt+Tab keeps both tracked state and no recovery.
    let switching_state = AtomicU8::new(1);
    assert!(!track_alt_state(
        &switching_state, b'C' as u32, true, false, sys, false, false, true,
        |_, _| panic!("switching must not queue recovery"),
        |_| panic!("switching must not swallow"),
    ));
    assert_eq!(switching_state.load(Relaxed), 1);
    recover_alt_modifiers(&switching_state, sys, false, false, true, |_, _| panic!("switching must not release"));
    assert_eq!(switching_state.load(Relaxed), 1);

    // Ctrl+RAlt AltGr (generic may also report down): neither recovery nor RecoverRelease touches RAlt/generic.
    assert!(!track_alt_state(
        &AtomicU8::new(2), b'A' as u32, true, false, alt_system_bits(false, true, true), true, false, false,
        |_, _| panic!("AltGr must not queue recovery"),
        |_| panic!("AltGr key must pass"),
    ));
    recover_alt_modifiers(
        &AtomicU8::new(0), alt_system_bits(false, false, true), true, false, false,
        |_, _| panic!("generic VK_MENU under Ctrl must not release"),
    );
}

#[test]
fn finds_desktop_index() {
    let ids = [[1u8; 16], [2; 16], [3; 16]].concat();
    assert_eq!(index_in(&ids, &[2; 16]), Some((1, 3)));
    assert_eq!(index_in(&ids, &[9; 16]), None);
}

#[test]
fn detects_remote_desktop_and_vm_windows_without_catching_dialogs_or_local_apps() {
    // Microsoft RDP (mstsc / msrdc): live session matches, connection dialog does not
    assert!(is_remote_desktop_window("TscShellContainerClass", "mstsc.exe"));
    assert!(is_remote_desktop_window("TscShellContainerClass", "msrdc.exe"));
    assert!(!is_remote_desktop_window("#32770", "mstsc.exe"));

    // Sunlogin and other remote desktop / VM clients (case-insensitive exe names)
    for (cls, exe) in [
        ("SunloginRemoteWnd", "SunloginClient.exe"),
        ("OrayWnd", "OrayRemote.exe"),
        ("ToDeskWnd", "ToDesk.exe"),
        ("AnyDeskWnd", "AnyDesk.exe"),
        ("FLUTTER_RUNNER_WIN32_WINDOW", "rustdesk.exe"),
        ("TV_CClientWindowClass", "TeamViewer.exe"),
        ("ParsecWnd", "parsecd.exe"),
        ("SDL_app", "Moonlight.exe"),
        ("VMUIFrame", "vmware.exe"),
        ("VMPlayerFrame", "vmplayer.exe"),
        ("Session", "Horizon-Protocol.exe"),
        ("Session", "vmware-remotemks.exe"),
        ("Session", "remotemks.exe"),
        ("QWidget", "VirtualBoxVM.exe"),
        ("HwndWrapper[vmconnect.exe]", "vmconnect.exe"),
        ("SDL_app", "qemu-system-x86_64.exe"),
    ] {
        assert!(is_remote_desktop_window(cls, exe), "expected match for {cls} / {exe}");
    }

    // Standard dialogs on remote clients and ordinary local apps stay local
    assert!(!is_remote_desktop_window("#32770", "SunloginClient.exe"));
    assert!(!is_remote_desktop_window("#32768", "ToDesk.exe"));
    assert!(!is_remote_desktop_window("#32770", "horizon-protocol.exe"));
    assert!(!is_remote_desktop_window("Session", "horizon-client.exe"));
    assert!(!is_remote_desktop_window("Chrome_WidgetWin_1", "chrome.exe"));
    assert!(!is_remote_desktop_window("CabinetWClass", "explorer.exe"));
    assert!(!is_remote_desktop_window("QWidget", "obs64.exe"));
}

#[test]
fn emoji_and_win_q_fallbacks_respect_remaps_and_disables() {
    use super::{VK_OEM_1, VK_OEM_PERIOD};
    use super::hook_match::{matches_emoji_hook, matches_win_q_fallback};
    use crate::i18n::shortcuts::{self as sc, defaults, Action, Shortcut, MOD_CONTROL, MOD_SHIFT, MOD_WIN, NONE};
    let t = defaults();
    let dot = VK_OEM_PERIOD as u32;
    let semi = VK_OEM_1 as u32;

    // Defaults trigger when Explorer is down, defer to Explorer when up
    assert!(matches_emoji_hook(&t, MOD_WIN, dot, false));
    assert!(matches_emoji_hook(&t, MOD_WIN, semi, false));
    assert!(!matches_emoji_hook(&t, MOD_WIN, dot, true));
    assert!(!matches_emoji_hook(&t, MOD_WIN, semi, true));
    assert!(matches_win_q_fallback(&t, MOD_WIN, 0x51));

    // Remapping BarEmoji takes over even while Explorer runs, and stops Win+; fallback
    let mut custom = t;
    let alt_emoji = Shortcut::new(MOD_CONTROL | MOD_SHIFT, b'E' as u32);
    custom[Action::BarEmoji as usize] = alt_emoji;
    assert!(matches_emoji_hook(&custom, MOD_CONTROL | MOD_SHIFT, b'E' as u32, true));
    assert!(!matches_emoji_hook(&custom, MOD_WIN, dot, false));
    assert!(!matches_emoji_hook(&custom, MOD_WIN, semi, false));

    // Disabling BarEmoji disables both Win+. and Win+;
    let mut off = t;
    off[Action::BarEmoji as usize] = NONE;
    assert!(!matches_emoji_hook(&off, MOD_WIN, dot, false));
    assert!(!matches_emoji_hook(&off, MOD_WIN, semi, false));

    // Binding another global action to Win+; suppresses the Win+; fallback
    let mut semi_taken = t;
    semi_taken[Action::BarClip as usize] = Shortcut::new(MOD_WIN, semi);
    assert!(matches_emoji_hook(&semi_taken, MOD_WIN, dot, false));
    assert!(!matches_emoji_hook(&semi_taken, MOD_WIN, semi, false));

    // Disabling SearchWinS or binding another global action to Win+Q suppresses the fallback
    let mut search_off = t;
    search_off[Action::SearchWinS as usize] = NONE;
    assert!(!matches_win_q_fallback(&search_off, MOD_WIN, 0x51));
    let mut q_taken = t;
    q_taken[Action::BarClip as usize] = Shortcut::new(sc::MOD_WIN, 0x51);
    assert!(!matches_win_q_fallback(&q_taken, MOD_WIN, 0x51));
}

#[test]
fn window_mgmt_hotkeys_follow_config_and_explorer_state() {
    use super::{VK_DOWN, VK_HOME, VK_LEFT, VK_RIGHT, VK_UP, WIN_ARROW, WIN_MIN};
    use super::hook_match::match_window_mgmt_hook;
    use crate::i18n::shortcuts::{defaults, Action, Shortcut, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, NONE};
    let t = defaults();
    let cases = [
        (Action::BarSnapLeft, MOD_WIN, VK_LEFT as u32, (WIN_ARROW, 0, 0)),
        (Action::BarSnapRight, MOD_WIN, VK_RIGHT as u32, (WIN_ARROW, 1, 0)),
        (Action::BarSnapUp, MOD_WIN, VK_UP as u32, (WIN_ARROW, 2, 0)),
        (Action::BarSnapDown, MOD_WIN, VK_DOWN as u32, (WIN_ARROW, 3, 0)),
        (Action::BarMoveLeftMonitor, MOD_WIN | MOD_SHIFT, VK_LEFT as u32, (WIN_ARROW, 0, 1)),
        (Action::BarMoveRightMonitor, MOD_WIN | MOD_SHIFT, VK_RIGHT as u32, (WIN_ARROW, 1, 1)),
        (Action::BarMinimizeAll, MOD_WIN, 0x4D, (WIN_MIN, 0, 0)),
        (Action::BarRestoreAll, MOD_WIN | MOD_SHIFT, 0x4D, (WIN_MIN, 1, 0)),
        (Action::BarMinimizeOthers, MOD_WIN, VK_HOME as u32, (WIN_MIN, 2, 0)),
    ];
    // All 9 defaults fire when Explorer is down and defer when Explorer is up
    for (act, mods, vk, expected) in cases {
        assert_eq!(match_window_mgmt_hook(&t, mods, vk, false), Some(expected), "{}", act.id());
        assert_eq!(match_window_mgmt_hook(&t, mods, vk, true), None, "{}", act.id());
    }
    // Ctrl+Win+Left/Right never match (preserved for Windows virtual desktops)
    assert_eq!(match_window_mgmt_hook(&t, MOD_WIN | MOD_CONTROL, VK_LEFT as u32, false), None);
    assert_eq!(match_window_mgmt_hook(&t, MOD_WIN | MOD_CONTROL, VK_RIGHT as u32, false), None);

    // Custom remap takes effect even when Explorer is up, and old default stops matching
    let mut custom = t;
    custom[Action::BarSnapLeft as usize] = Shortcut::new(MOD_ALT | MOD_WIN, 0x48); // Win+Alt+H
    assert_eq!(match_window_mgmt_hook(&custom, MOD_ALT | MOD_WIN, 0x48, true), Some((WIN_ARROW, 0, 0)));
    assert_eq!(match_window_mgmt_hook(&custom, MOD_WIN, VK_LEFT as u32, false), None);

    // NONE disables the shortcut even when Explorer is down
    let mut off = t;
    off[Action::BarMinimizeAll as usize] = NONE;
    assert_eq!(match_window_mgmt_hook(&off, MOD_WIN, 0x4D, false), None);
}

#[test]
fn shell_hotkeys_follow_config_including_terminal() {
    use super::hook_match::{ShellHook, match_shell_hook};
    use crate::i18n::shortcuts::{defaults, Action, Shortcut, MOD_ALT, MOD_CONTROL, MOD_WIN, NONE};
    let t = defaults();
    assert_eq!(match_shell_hook(&t, MOD_WIN, b'E' as u32), Some(ShellHook::Files));
    assert_eq!(match_shell_hook(&t, MOD_WIN, b'D' as u32), Some(ShellHook::Desktop));
    assert_eq!(match_shell_hook(&t, MOD_WIN, b'I' as u32), Some(ShellHook::Settings));
    assert_eq!(match_shell_hook(&t, MOD_WIN, b'T' as u32), Some(ShellHook::Terminal));
    assert_eq!(match_shell_hook(&t, MOD_WIN | MOD_ALT, b'T' as u32), None);
    assert_eq!(match_shell_hook(&t, MOD_CONTROL | MOD_ALT, b'T' as u32), None);

    let mut custom = t;
    custom[Action::ShellOpenTerminal as usize] = Shortcut::new(MOD_CONTROL | MOD_ALT, b'K' as u32);
    assert_eq!(match_shell_hook(&custom, MOD_CONTROL | MOD_ALT, b'K' as u32), Some(ShellHook::Terminal));
    assert_eq!(match_shell_hook(&custom, MOD_WIN, b'T' as u32), None);

    let mut off = t;
    off[Action::ShellOpenTerminal as usize] = NONE;
    assert_eq!(match_shell_hook(&off, MOD_WIN, b'T' as u32), None);

    use super::hook_match::owns_shell_hook;
    assert!(owns_shell_hook(ShellHook::Files, false, false)); // a remapped shortcut is still ours
    assert!(owns_shell_hook(ShellHook::Files, true, true)); // WinRust's file manager handles it
    assert!(!owns_shell_hook(ShellHook::Files, true, false)); // default Win+E goes to Windows / Arke
    assert!(owns_shell_hook(ShellHook::Desktop, true, false));
    assert!(owns_shell_hook(ShellHook::Terminal, true, false));
}

#[test]
fn show_desktop_shortcut_picks_primary_only_when_opted_in() {
    use super::hook_match::{ShellHook, match_shell_hook, owns_shell_hook};
    use crate::i18n::shortcuts::{defaults, Action, Shortcut, MOD_CONTROL, MOD_SHIFT, MOD_WIN, NONE};
    use winrust_common::desktop::{shortcut_action, toggle, toggle_primary};
    let all: fn() = toggle;
    let primary: fn() = toggle_primary;
    // default Win+D and a user's remap both reach the Desktop hook, which the bar owns
    let t = defaults();
    let mut remap = t;
    remap[Action::ShellShowDesktop as usize] = Shortcut::new(MOD_CONTROL | MOD_SHIFT, b'M' as u32);
    for (table, cur, vk) in [(&t, MOD_WIN, b'D' as u32), (&remap, MOD_CONTROL | MOD_SHIFT, b'M' as u32)] {
        let hook = match_shell_hook(table, cur, vk);
        assert_eq!(hook, Some(ShellHook::Desktop));
        assert!(owns_shell_hook(hook.unwrap(), true, false));
    }
    assert_eq!(match_shell_hook(&remap, MOD_WIN, b'D' as u32), None); // remapped away: Win+D is not ours
    let mut off = t;
    off[Action::ShellShowDesktop as usize] = NONE;
    assert_eq!(match_shell_hook(&off, MOD_WIN, b'D' as u32), None);
    // the hook's worker dispatches through this selector: every monitor by default, the primary one when opted in
    assert!(std::ptr::fn_addr_eq(shortcut_action(false), all));
    assert!(std::ptr::fn_addr_eq(shortcut_action(true), primary));
    assert!(!std::ptr::fn_addr_eq(shortcut_action(false), primary));
    assert!(!std::ptr::fn_addr_eq(shortcut_action(true), all));
}

#[test]
fn lock_key_repeat_and_release_do_not_retrigger() {
    let num = AtomicBool::new(false);
    let caps = AtomicBool::new(false);
    assert!(lock_pressed(&num, true));
    assert!(!lock_pressed(&num, true));
    assert!(lock_pressed(&caps, true));
    let scroll = AtomicBool::new(false);
    assert!(lock_pressed(&scroll, true));
    assert!(!lock_pressed(&scroll, true));
    assert!(!lock_pressed(&num, false));
    assert!(lock_pressed(&num, true));
}

#[test]
fn stuck_win_and_alt_recovery_never_freezes_when_blocked_or_swallows_modifiers() {
    use super::hook_match::{
        chord_needs_masked_release, drop_streak_blocks, should_swallow_on_recovery, should_swallow_win_down,
        uipi_blocks_send_input, win_recovery_mask,
    };

    // Win recovery mirrors Alt recovery: detects stuck bits, skips genuinely held, stale, and remote desktop.
    assert_eq!(win_recovery_mask(0, 1, false), 1);
    assert_eq!(win_recovery_mask(0, 2, false), 2);
    assert_eq!(win_recovery_mask(0, 3, false), 3);
    assert_eq!(win_recovery_mask(1, 1, false), 0);
    assert_eq!(win_recovery_mask(2, 3, false), 1);
    assert_eq!(win_recovery_mask(1, 0, false), 0);
    assert_eq!(win_recovery_mask(0, 1, true), 0);

    // #3152: never swallow a key when SendInput is blocked (queued == false) or when the key is a modifier;
    // #2936: a lock key is exempt the same way (eaten, it never toggles).
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_CAPITAL, VK_NUMLOCK, VK_SCROLL, VK_SHIFT};
    assert!(should_swallow_on_recovery(true, b'A' as u32));
    assert!(!should_swallow_on_recovery(false, b'A' as u32));
    assert!(!should_swallow_on_recovery(true, VK_SHIFT as u32));
    assert!(!should_swallow_on_recovery(false, VK_SHIFT as u32));
    for vk in [VK_CAPITAL, VK_NUMLOCK, VK_SCROLL] {
        assert!(!should_swallow_on_recovery(true, vk as u32), "lock vk {vk:#x} is exempt from recovery");
        assert!(!should_swallow_on_recovery(false, vk as u32), "lock vk {vk:#x} is exempt from recovery");
    }

    // #3152: if SendInput is blocked AND Windows already holds Win stuck down, let hardware Win pass through to clear it.
    assert!(should_swallow_win_down(true, false, true));
    assert!(!should_swallow_win_down(true, true, true));
    assert!(!should_swallow_win_down(false, false, true));
    assert!(!should_swallow_win_down(false, true, true));

    // Fast Win+R / Win+Tab chord release before kb-synth finishes 0xE8 needs atomic masked release; once confirmed it passes through.
    assert!(chord_needs_masked_release(true, 1, 0));
    assert!(!chord_needs_masked_release(true, 1, 1));
    assert!(chord_needs_masked_release(true, 2, 1));
    assert!(!chord_needs_masked_release(false, 2, 1));
    assert!(!chord_needs_masked_release(true, 0, 0));

    // Silent-drop circuit breaker (anti-cheat/UIPI returning success from SendInput while dropping key-up).
    assert_eq!(drop_streak_blocks(false, 1), (0, false));
    assert_eq!(drop_streak_blocks(true, 0), (1, false));
    assert_eq!(drop_streak_blocks(true, 1), (2, true));
    assert_eq!(drop_streak_blocks(true, 2), (3, true));

    // UIPI SendInput rules: higher IL or same-IL UIAccess blocks non-UIAccess caller.
    const MED: u32 = 0x2000;
    const MED_PLUS: u32 = 0x2100;
    const HIGH: u32 = 0x3000;
    assert!(!uipi_blocks_send_input(MED, false, MED, false));
    assert!(!uipi_blocks_send_input(HIGH, false, MED, false));
    assert!(!uipi_blocks_send_input(HIGH, false, MED, true));
    assert!(uipi_blocks_send_input(MED, false, MED_PLUS, false));
    assert!(uipi_blocks_send_input(MED, false, HIGH, false));
    assert!(uipi_blocks_send_input(MED, false, MED, true));
    assert!(!uipi_blocks_send_input(MED, true, MED, true));
}

#[test]
fn win_ctrl_t_and_third_party_win_chords_pass_through_without_explorer() {
    use super::hook_match::{
        is_win_mask_vk, match_shell_hook, match_window_mgmt_hook, matches_emoji_hook, should_open_start_on_win_up, should_swallow_win_down,
    };
    use crate::i18n::shortcuts::{defaults, MOD_CONTROL, MOD_WIN};

    // Default Win+Ctrl+T (PowerToys Always On Top) is never claimed by topbar's matchers, with or without Explorer (#3941).
    let t = defaults();
    let mods = MOD_WIN | MOD_CONTROL;
    let vk_t = b'T' as u32;
    assert_eq!(match_shell_hook(&t, mods, vk_t), None);
    for explorer_up in [false, true] {
        assert_eq!(match_window_mgmt_hook(&t, mods, vk_t, explorer_up), None);
        assert!(!matches_emoji_hook(&t, mods, vk_t, explorer_up));
    }

    // Without Explorer, Win down is never swallowed even when SendInput is blocked, so third-party hooks still see Win+Ctrl+T.
    assert!(!should_swallow_win_down(true, false, false));
    assert!(!should_swallow_win_down(true, true, false));
    assert!(!should_swallow_win_down(false, false, false));
    assert!(!should_probe_win(true, true, false, false));

    // Lone Win release still opens our Start without Explorer even if SendInput is blocked (no stock Start can double-open).
    assert!(should_open_start_on_win_up(true, true));
    assert!(!should_open_start_on_win_up(false, true));
    assert!(should_open_start_on_win_up(true, false));
    assert!(should_open_start_on_win_up(false, false));

    // Both Windows/WinRust's 0xE8 key-down and PowerToys/AHK's injected 0xFF key-up/down mark Win as used by a chord.
    assert!(is_win_mask_vk(0xE8, true));
    assert!(!is_win_mask_vk(0xE8, false));
    assert!(is_win_mask_vk(0xFF, false));
    assert!(is_win_mask_vk(0xFF, true));
    assert!(!is_win_mask_vk(vk_t, true));
    assert!(!is_win_mask_vk(vk_t, false));
    assert!(!is_win_mask_vk(VK_LWIN as u32, true));
    assert!(!is_win_mask_vk(VK_LWIN as u32, false));
}

#[test]
fn lock_keys_pass_the_hook_even_with_a_swallowed_win_bit() {
    use super::*;
    use std::sync::atomic::Ordering::Relaxed;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_CAPITAL, VK_NUMLOCK, VK_SCROLL};
    REMOTE_FG.store(false, Relaxed);
    let pair = |vk: u32| [WM_KEYDOWN, WM_KEYUP].map(|msg| {
        let k = KBDLLHOOKSTRUCT { vkCode: vk, ..Default::default() };
        unsafe { kb_hook(0, msg as _, &k as *const _ as LPARAM) }
    });
    // #2936: a lock key the hook eats never toggles in the system, LED included. They pass in the
    // ordinary state, and must keep passing when a swallowed Win bit is still set (the generic
    // anti-leak swallow below), while an ordinary key is still swallowed with that bit set.
    for vk in [VK_SCROLL as u32, VK_CAPITAL as u32, VK_NUMLOCK as u32] {
        assert_eq!(pair(vk), [0, 0], "vk {vk:#x} passes normally");
    }
    SWALLOWED_WIN.store(1, Relaxed);
    for vk in [VK_SCROLL as u32, VK_CAPITAL as u32, VK_NUMLOCK as u32] {
        assert_eq!(pair(vk), [0, 0], "vk {vk:#x} passes with a swallowed Win bit");
    }
    assert_eq!(pair(b'A' as u32)[0], 1, "an ordinary key is still swallowed with that bit set");
    SWALLOWED_WIN.store(0, Relaxed);
    SWALLOWED_KEYS.with_borrow_mut(|keys| keys.retain(|&vk| vk != b'A' as u32));
}
