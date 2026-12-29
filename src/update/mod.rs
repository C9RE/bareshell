//! Automatic updates without a UAC prompt: a scheduled task runs `WinRust.exe autoupdate watch` as SYSTEM every hour.
//! It reads the latest release's signed manifest (manifest.rs), downloads only the exes whose hash differs from the
//! installed copy, checks each against the manifest and swaps it in. Nothing new is installed and no setting is changed:
//! only files that are already in Program Files get replaced.
//!
//! A running exe cannot be overwritten but can be renamed: the old one becomes `<name>.exe.old` (deleted on the next run)
//! and the new one is used from the program's next start (sign-in, reboot, or when rs-shell restarts it).
use crate::*;
mod crashes;
mod engine;
mod guard;
mod kept_files;
mod manifest;
mod schedule;
mod swap;
use engine::{ReleaseConfig, ReleaseTransport, apply_targets, check_release, combine_outcomes, available_version, needs_update};
use i18n::install::{ARP_KEY as ARP, autoupdate_enabled, home, self_exe, version_file};
use manifest::{marker_outdated, sha256_hex, ver};

/// Our own ed25519 public key. The private half never enters the repository. `update-key.pub` stays the WinRust authors':
/// scripts/release-c9re.sh compares ours with it, so that nothing is signed for the wrong key.
const KEY: &str = include_str!("../../release-key.pub");
pub(crate) const BASE: &str = i18n::install::RELEASE_BASE;
const TASK: &str = "WinRust-update";
const UPDATER_LNK: &str = "Bareshell Updater";

mod apply;
mod locks;
mod previous;
mod previous_files;
mod settings;
mod release_targets;
mod probation;
mod watch;

use apply::*;
use locks::*;
use settings::*;
use release_targets::*;
use watch::*;

pub(crate) use guard::{forget as forget_kept, guard};
pub(crate) use locks::changing_components;
pub(crate) use apply::{autoupdate, autoupdate_apply, finish_by_hand};
pub(crate) use settings::{
    manual_check, probe_latest, set_autoupdate, set_notify_only, sync_updater_presence,
    tracked_version, updater_sync,
};
pub(crate) use previous::{based_on, go_back, keeps_installed, newer_official, outdated_by_us, previous_version};
pub(crate) use probation::probation;
pub(crate) use release_targets::{StaleCheck, missing_file};
pub(crate) use watch::{
    autoupdate_watch, current, internet_online, look_for_update, metered, NOTIFY_SUPPRESSED,
};
