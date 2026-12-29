//! topbar: run (keyboard hook, virtual desktops, Run dialog, and Win-key suppression).
use super::*;

use i18n::shortcuts::{self as sc, Action};
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, AtomicUsize};

mod desktops;
mod hook;
mod hook_match;
mod hook_shortcuts;
mod synth;
#[cfg(test)]
mod run_tests;

pub(super) static WIN_ALONE: AtomicBool = AtomicBool::new(false);
pub(super) static REMOTE_FG: AtomicBool = AtomicBool::new(false);

const PROBE_TAG: usize = 0x5752_5442;
static TILE_KEY_DOWN: AtomicBool = AtomicBool::new(false);
static TILE_VK: AtomicU32 = AtomicU32::new(0);
static WIN_DOWN: AtomicU8 = AtomicU8::new(0); // LWin 1, RWin 2, from every event the hook sees
static SWALLOWED_WIN: AtomicU8 = AtomicU8::new(0); // LWin 1, RWin 2 swallowed at key-down when SendInput was blocked
static SWALLOWED_L: AtomicBool = AtomicBool::new(false);
static CHORD_NEEDS_E8: AtomicBool = AtomicBool::new(false);
static ALT_DOWN: AtomicU8 = AtomicU8::new(0); // LAlt 1, RAlt 2, from every event the hook sees
static WIN_SESSION: AtomicU64 = AtomicU64::new(0); // counts the presses of Win
static WIN_MASKED_SESSION: AtomicU64 = AtomicU64::new(0); // the press whose 0xE8 has landed
static STUCK_DROP_STREAK: AtomicU8 = AtomicU8::new(0);
static SENDINPUT_BLOCKED: AtomicBool = AtomicBool::new(false);
static SUPPRESS_STOCK_START_UNTIL: AtomicU64 = AtomicU64::new(0);
static WIN_HELD: AtomicU32 = AtomicU32::new(0); // Win+key still down: auto-repeat must not re-fire the action
static VOLUME_PASSED: AtomicU64 = AtomicU64::new(0); // when a volume key was last let through
static PREV_DESKTOP: AtomicUsize = AtomicUsize::new(usize::MAX);

thread_local! {
    static SWALLOWED_KEYS: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    static VOLUME_KEYS: RefCell<[Option<bool>; 3]> = const { RefCell::new([None; 3]) }; // up, down, mute: see `volume_press`
}

pub(crate) use desktops::{run_box, show_run_dialog};
pub(crate) use synth::{allow_fg, is_stock_start, keys_released_while_locked, launcher_hwnd, suppressing_stock_start, update_remote_fg};
pub(crate) use desktops::{desktops_menu, step_desktops};
pub(crate) use hook::kb_hook;

/// A volume key let through that nobody took comes back as a shell APPCOMMAND: it must not change the volume then either.
pub(crate) fn volume_key_passed() -> bool {
    unsafe { now_ms() }.saturating_sub(VOLUME_PASSED.load(Relaxed)) < 500
}
