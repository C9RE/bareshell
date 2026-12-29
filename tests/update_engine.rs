#[allow(dead_code)]
#[path = "../src/update/manifest.rs"]
mod manifest;
#[allow(dead_code)]
#[path = "../src/update/previous_files.rs"]
mod previous_files;
#[allow(dead_code)]
#[path = "../src/update/swap.rs"]
mod swap;
#[allow(dead_code)]
#[path = "../src/update/engine.rs"]
mod engine;

use ed25519_dalek::{Signer, SigningKey};
use engine::{ReleaseConfig, ReleaseTransport, check_release, combine_outcomes, available_version, needs_update};
use manifest::{hex, sha256_hex};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

struct FakeTransport {
    files: HashMap<String, Vec<u8>>,
}

impl ReleaseTransport for FakeTransport {
    fn fetch(&self, url: &str, dst: &Path) -> Result<(), String> {
        let bytes = self.files.get(url).ok_or_else(|| format!("missing mock url: {url}"))?;
        fs::write(dst, bytes).map_err(|e| e.to_string())
    }
}

fn temp_root(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("winrust-engine-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn build_release(base: &str, version: &str, assets: &[(&str, &[u8])]) -> (FakeTransport, String) {
    let key = SigningKey::from_bytes(&[11; 32]);
    let mut manifest_text = format!("winrust-manifest 1\nversion {version}\n");
    let mut files = HashMap::new();
    for &(name, body) in assets {
        manifest_text.push_str(&format!("{} {name}\n", sha256_hex(body)));
        files.insert(format!("{base}/download/{version}/{}", name.replace(' ', ".")), body.to_vec());
    }
    let sig = hex(&key.sign(manifest_text.as_bytes()).to_bytes());
    files.insert(format!("{base}/latest/download/manifest.txt"), manifest_text.into_bytes());
    files.insert(format!("{base}/latest/download/manifest.sig"), sig.into_bytes());
    (FakeTransport { files }, hex(key.verifying_key().as_bytes()))
}

fn copy_place(src: &Path, dst: &Path) -> Result<(), String> {
    fs::copy(src, dst).map(|_| ()).map_err(|e| e.to_string())
}

#[test]
fn swaps_outdated_exe_installs_companion_and_records_version() {
    let root = temp_root("ok");
    let (work, home, bar) = (root.join("work"), root.join("home"), root.join("topbar"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&bar).unwrap();
    fs::write(home.join("version.txt"), "v0.8.6").unwrap();
    fs::write(bar.join("topbar.exe"), b"old-topbar").unwrap();

    let base = "https://example.test/releases";
    let (transport, pubkey) = build_release(base, "v0.8.7", &[
        ("topbar.exe", b"new-topbar"),
        ("oxid-settings.exe", b"new-oxid"),
        ("purge.exe", b"not-installed"),
    ]);
    let resolve = |name: &str| match name {
        "topbar.exe" | "oxid-settings.exe" => vec![bar.join(name)],
        "purge.exe" => vec![root.join("purge").join(name)],
        _ => vec![],
    };

    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &pubkey, left: None, approved: None };
    let msg = check_release(&cfg, &transport, &resolve, &copy_place).unwrap();
    assert!(msg.contains("topbar.exe") && msg.contains("oxid-settings.exe"));
    assert!(!msg.contains("purge.exe"));
    assert_eq!(fs::read(bar.join("topbar.exe")).unwrap(), b"new-topbar");
    assert_eq!(fs::read(bar.join("oxid-settings.exe")).unwrap(), b"new-oxid");
    assert!(!root.join("purge").join("purge.exe").exists());
    assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.8.7");
    assert!(previous_files::ours(&home, "v0.8.7"), "the next check must not take it for an official release");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_silent_update_copies_the_version_it_replaces_and_a_check_without_news_does_not() {
    let root = temp_root("copy");
    let (work, home) = (root.join("work"), root.join("home"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("WinRust.exe"), b"old").unwrap();
    fs::write(home.join("version.txt"), "v1.4.3").unwrap();
    previous_files::mark_ours(&home, "v1.4.3");
    let base = "https://example.test/releases";
    let resolve = |name: &str| vec![home.join(name)];
    let run = |version: &str, body: &[u8]| {
        let (transport, pubkey) = build_release(base, version, &[("WinRust.exe", body)]);
        let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &pubkey, left: None, approved: None };
        let aside = previous_files::set_aside(&home);
        check_release(&cfg, &transport, &resolve, &copy_place).unwrap();
        let copied = home.join("previous.new").exists();
        aside.keep_if_replaced();
        copied
    };
    assert!(!run("v1.4.3", b"old"));
    assert!(previous_files::kept(&home).is_none());
    assert!(run("v1.5.0", b"new"));
    let (version, exe) = previous_files::kept(&home).unwrap();
    assert_eq!((version.as_str(), fs::read(exe).unwrap()), ("v1.4.3", b"old".to_vec()));
    // cut off after the exe was swapped and before version.txt was written: the new exe must not be kept as the old version
    fs::write(home.join("WinRust.exe"), b"newer").unwrap();
    assert!(!run("v1.5.1", b"newer"));
    assert!(previous_files::kept(&home).is_none());
    // the same, and by the next check there is yet another version
    fs::write(home.join("WinRust.exe"), b"1.5.2").unwrap();
    previous_files::replacing(&home, true);
    assert!(!run("v1.5.3", b"1.5.3"));
    assert!(previous_files::kept(&home).is_none() && !previous_files::cut_off(&home));
    assert!(run("v1.5.4", b"1.5.4"), "and from then on it is as before");
    assert_eq!(previous_files::kept(&home).unwrap().0, "v1.5.3");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn refuses_rollback_and_hash_mismatch_without_advancing_version_marker() {
    let root = temp_root("guards");
    let (work, home, bar) = (root.join("work"), root.join("home"), root.join("topbar"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&bar).unwrap();
    fs::write(home.join("version.txt"), "v0.8.7").unwrap();
    fs::write(bar.join("topbar.exe"), b"current").unwrap();

    let base = "https://example.test/releases";
    let (old_transport, pubkey) = build_release(base, "v0.8.6", &[("topbar.exe", b"downgrade")]);
    let resolve = |name: &str| if name == "topbar.exe" { vec![bar.join(name)] } else { vec![] };
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &pubkey, left: None, approved: None };
    assert!(check_release(&cfg, &old_transport, &resolve, &copy_place).is_err());
    assert_eq!(fs::read(bar.join("topbar.exe")).unwrap(), b"current");

    // Tampered asset fails SHA-256 check and must not advance version.txt
    let (mut bad_transport, pubkey) = build_release(base, "v0.8.8", &[("topbar.exe", b"good")]);
    bad_transport.files.insert(format!("{base}/download/v0.8.8/topbar.exe"), b"tampered".to_vec());
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &pubkey, left: None, approved: None };
    assert!(check_release(&cfg, &bad_transport, &resolve, &copy_place).is_err());
    assert_eq!(fs::read(bar.join("topbar.exe")).unwrap(), b"current");
    assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.8.7");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn available_version_only_reports_strictly_newer_releases() {
    let root = temp_root("vercheck");
    let base = "https://example.test/releases";
    let (transport, pubkey) = build_release(base, "v0.8.8", &[]);
    assert_eq!(available_version(base, &root, &pubkey, "v0.8.7", &transport).unwrap().as_deref(), Some("v0.8.8"));
    assert_eq!(available_version(base, &root, &pubkey, "v0.8.8", &transport).unwrap(), None);
    assert_eq!(available_version(base, &root, &pubkey, "v0.8.9", &transport).unwrap(), None);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn unreadable_target_returns_error_and_does_not_advance_version_marker() {
    let root = temp_root("readerr");
    let (work, home, bar) = (root.join("work"), root.join("home"), root.join("topbar"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    // A directory at the target path triggers a non-NotFound read error in fs::read
    fs::create_dir_all(bar.join("topbar.exe")).unwrap();
    fs::write(home.join("version.txt"), "v0.8.7").unwrap();

    assert!(needs_update("topbar.exe", &bar.join("topbar.exe"), &sha256_hex(b"new")).is_err());

    let base = "https://example.test/releases";
    let (transport, pubkey) = build_release(base, "v0.8.8", &[("topbar.exe", b"new")]);
    let resolve = |name: &str| if name == "topbar.exe" { vec![bar.join(name)] } else { vec![] };
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &pubkey, left: None, approved: None };
    assert!(check_release(&cfg, &transport, &resolve, &copy_place).is_err());
    assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.8.7");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn combine_outcomes_preserves_stage1_message_and_surfaces_stage2_errors() {
    assert_eq!(combine_outcomes(Ok("v0.8.8: updated WinRust.exe".into()), Ok(String::new())), Ok("v0.8.8: updated WinRust.exe".into()));
    assert_eq!(combine_outcomes(Ok("v0.8.8: updated WinRust.exe".into()), Ok("v0.8.8: updated topbar.exe".into())), Ok("v0.8.8: updated WinRust.exe; v0.8.8: updated topbar.exe".into()));
    assert_eq!(combine_outcomes(Ok(String::new()), Ok("v0.8.8: updated topbar.exe".into())), Ok("v0.8.8: updated topbar.exe".into()));
    assert_eq!(combine_outcomes(Ok("v0.8.8: updated WinRust.exe".into()), Err("topbar.exe: busy".into())), Err("v0.8.8: updated WinRust.exe; topbar.exe: busy".into()));
    assert_eq!(combine_outcomes(Err("curl failed".into()), Ok(String::new())), Err("curl failed".into()));
}

#[test]
fn manual_check_requires_consent_and_pins_the_version() {
    let work = temp_root("manual");
    let base = "https://example.test/releases";
    let (transport, key) = build_release(base, "v0.8.8", &[]);
    let check = |current| engine::available_version(base, &work, &key, current, &transport);
    let never = |_: &str| -> Result<String, String> { panic!("unexpected installation") };
    assert!(engine::manual_update(check("v0.8.7"), |_| false, never).unwrap().is_none());
    assert!(engine::manual_update(check("v0.8.8"), |_| panic!(), never).unwrap().is_none());
    assert!(engine::manual_update(Err("offline".into()), |_| panic!(), never).is_err());
    assert_eq!(engine::manual_update(check("v0.8.7"), |_| true, |v| Ok(v.into())).unwrap().as_deref(), Some("v0.8.8"));
    let cfg = ReleaseConfig { base, work: &work, home: &work, running_own: None, key: &key, left: None, approved: Some("v0.8.9") };
    assert!(check_release(&cfg, &transport, &|_| panic!(), &copy_place).is_err());
    assert!(!work.join("version.txt").exists());
    fs::remove_dir_all(work).unwrap();
}

#[test]
fn plugin_staleness_compares_installed_files_with_the_installer_payload() {
    let root = temp_root("plugin-stale");
    let (installed, gone) = (root.join("topbar.exe"), root.join("oxid-settings.exe"));
    let mut expected = |n: &str| match n {
        "topbar.exe" | "oxid-settings.exe" => Some(sha256_hex(b"new")),
        _ => None,
    };
    let mut on_disk = |p: &Path| fs::read(p).ok().map(|b| sha256_hex(&b));
    // same bytes as the payload: nothing to update, so a finished update is not offered again (#1411)
    fs::write(&installed, b"new").unwrap();
    assert!(!engine::plugin_stale(&[("topbar.exe", installed.clone())], &mut expected, &mut on_disk));
    // a missing companion next to its host is stale
    assert!(engine::plugin_stale(&[("topbar.exe", installed.clone()), ("oxid-settings.exe", gone.clone())], &mut expected, &mut on_disk));
    // an older installed copy is stale
    fs::write(&installed, b"old").unwrap();
    assert!(engine::plugin_stale(&[("topbar.exe", installed.clone())], &mut expected, &mut on_disk));
    // missing primary binary for an installed plugin (e.g. legacy wiztree or IFEO-only rtaskmgr) is stale so Update repairs/migrates it
    let other = root.join("elsewhere");
    fs::create_dir_all(&other).unwrap();
    assert!(engine::plugin_stale(&[("topbar.exe", other.join("topbar.exe"))], &mut expected, &mut on_disk));
    // a file absent from the installer payload is ignored so it cannot loop forever
    assert!(!engine::plugin_stale(&[("absent.exe", other.join("absent.exe"))], &mut expected, &mut on_disk));
    // a file that cannot be read is offered for repair
    fs::create_dir_all(root.join("locked.exe")).unwrap();
    assert!(engine::plugin_stale(&[("topbar.exe", root.join("locked.exe"))], &mut expected, &mut on_disk));
    // an older installer must not offer its payload as an update (#836)
    assert!(manifest::marker_outdated("v0.8.8", "v0.8.9"));
    assert!(!manifest::marker_outdated("v0.8.9", "v0.8.9"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_version_somebody_went_back_from_stays_away_until_they_ask() {
    let root = temp_root("left");
    let (work, home) = (root.join("work"), root.join("home"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("version.txt"), "v1.0.0").unwrap();
    fs::write(home.join("WinRust.exe"), b"old").unwrap();
    let base = "https://example.test/releases";
    let (transport, pubkey) = build_release(base, "v1.0.1", &[("WinRust.exe", b"new")]);
    let resolve = |name: &str| vec![home.join(name)];
    let mut cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &pubkey, left: Some("v1.0.1"), approved: None };
    assert_eq!(check_release(&cfg, &transport, &resolve, &copy_place).unwrap(), "");
    assert_eq!(fs::read(home.join("WinRust.exe")).unwrap(), b"old");
    cfg.left = Some("v1.0.0"); // another one is not held back
    check_release(&cfg, &transport, &resolve, &copy_place).unwrap();
    assert_eq!(fs::read(home.join("WinRust.exe")).unwrap(), b"new");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_winrust_exe_that_an_antivirus_took_is_put_back() {
    let root = temp_root("taken");
    let (work, home) = (root.join("work"), root.join("home"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("version.txt"), "v1.0.0").unwrap();
    let base = "https://example.test/releases";
    let (transport, pubkey) = build_release(base, "v1.0.1", &[("WinRust.exe", b"new")]);
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &pubkey, left: None, approved: None };
    check_release(&cfg, &transport, &|name: &str| vec![home.join(name)], &copy_place).unwrap();
    assert_eq!(fs::read(home.join("WinRust.exe")).unwrap(), b"new");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn first_upgrade_seeds_plugins_marker_before_advancing_version_txt() {
    let root = temp_root("plugins-seed");
    let (work, home, bar) = (root.join("work"), root.join("home"), root.join("topbar"));
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&bar).unwrap();
    fs::write(home.join("version.txt"), "v0.8.9\r\n").unwrap();
    fs::write(bar.join("WinRust.exe"), b"old-self").unwrap();

    let base = "https://example.test/releases";
    let (transport, pubkey) = build_release(base, "v0.9.0", &[("WinRust.exe", b"new-self")]);
    let resolve = |name: &str| if name == "WinRust.exe" { vec![bar.join(name)] } else { vec![] };
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &pubkey, left: None, approved: None };
    check_release(&cfg, &transport, &resolve, &copy_place).unwrap();
    assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.9.0");
    assert_eq!(fs::read_to_string(home.join("plugins.txt")).unwrap(), "v0.8.9");
    // Probe against the seeded plugin marker still offers v0.9.0 for retry.
    assert_eq!(available_version(base, &work, &pubkey, &fs::read_to_string(home.join("plugins.txt")).unwrap(), &transport).unwrap().as_deref(), Some("v0.9.0"));

    // Existing plugins.txt must never be overwritten.
    fs::write(home.join("version.txt"), "v0.8.9").unwrap();
    fs::write(home.join("plugins.txt"), "v0.8.8").unwrap();
    check_release(&cfg, &transport, &resolve, &copy_place).unwrap();
    assert_eq!(fs::read_to_string(home.join("plugins.txt")).unwrap(), "v0.8.8");

    // Failed target copy must not seed plugins.txt when version.txt does not advance.
    let (fail_transport, fail_key) = build_release(base, "v0.9.1", &[("WinRust.exe", b"expected")]);
    let mut bad = FakeTransport { files: fail_transport.files };
    bad.files.insert(format!("{base}/download/v0.9.1/WinRust.exe"), b"tampered".to_vec());
    fs::write(home.join("version.txt"), "v0.9.0").unwrap();
    let _ = fs::remove_file(home.join("plugins.txt"));
    let cfg = ReleaseConfig { base, work: &work, home: &home, running_own: None, key: &fail_key, left: None, approved: None };
    assert!(check_release(&cfg, &bad, &resolve, &copy_place).is_err());
    assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.9.0");
    assert!(!home.join("plugins.txt").exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_taskbar_that_an_antivirus_took_is_put_back_but_an_absent_one_is_not_installed() {
    let root = temp_root("bar-taken");
    let bar = root.join("topbar.exe");
    let sha = sha256_hex(b"new");
    assert!(!needs_update("topbar.exe", &bar, &sha).unwrap());
    fs::write(root.join("reshell.exe"), b"x").unwrap();
    assert!(needs_update("topbar.exe", &bar, &sha).unwrap());
    assert!(!needs_update("photoview.exe", &root.join("photoview.exe"), &sha).unwrap());
    let _ = fs::remove_dir_all(&root);
}
