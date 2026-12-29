//! Settings > Bareshell: starts one part again whether it hangs, crashed or lost its program, and shows the normal
//! Windows desktop until the next sign-in.
use crate::*;
use std::time::Duration;
use winrust_common::{install::{component_exe_paths, matches_exe_or_old}, proc};

/// (plugin, the programs that must run, their task; `rs-search-` stands for one task per drive).
const PARTS: [(&str, &[&str], &[&str]); 3] = [
    ("topbar", &["topbar.exe"], &["topbar", "reshell"]),
    ("rust-explorer", &["rs-shell.exe"], &["rs-overlay"]),
    ("rust-search", &["rs-launcher.exe", "rs.exe"], &["rs-launcher", "rs-search-"]),
];

/// The running programs of a plugin, a copy an update has renamed included. Never this process.
fn running(id: &str) -> Vec<u32> {
    let ours: Vec<String> = component_exe_paths(id).iter().map(|p| p.to_string_lossy().to_lowercase()).collect();
    proc::list().into_iter().map(|(pid, _)| pid)
        .filter(|&pid| pid != std::process::id() && proc::exe_path(pid).is_some_and(|e| ours.iter().any(|o| matches_exe_or_old(&e.to_lowercase(), o))))
        .collect()
}

fn wait(tenths: u32, done: impl Fn() -> bool) -> bool {
    (0..tenths).any(|_| done() || { thread::sleep(Duration::from_millis(100)); false }) || done()
}

pub(crate) fn restart_part(id: &str) -> Result<String, String> {
    let Some((_, exes, tasks)) = PARTS.iter().find(|p| p.0 == id) else { return Err(format!("no such part: {id}")) };
    let Some(i) = PLUGINS.iter().position(|p| p.name == id) else { return Err(format!("no such part: {id}")) };
    // an index runs as SYSTEM: no path is told of it, not even to an administrator (over SSH it is, so a test there proves nothing)
    let up = || exes.iter().all(|n| {
        let path = component_exe_paths(id).into_iter().find(|p| p.ends_with(n)).unwrap_or_default().to_string_lossy().to_lowercase();
        proc::pids(n).into_iter().any(|p| proc::exe_path(p).map_or(*n == "rs.exe", |e| e.to_lowercase() == path))
    });
    let there = component_exe_paths(id).iter().filter(|p| exes.iter().any(|n| p.ends_with(n))).all(|p| p.is_file());
    if there {
        running(id).into_iter().for_each(proc::kill);
        wait(30, || running(id).is_empty());
        for t in *tasks {
            if *t == "reshell" { // the desktop hotkeys; without a task they start from the Run key
                let exe = bar_dir().join("reshell.exe");
                if crate::task::run(t).is_err() && exe.is_file() { winrust_common::launch::program(&exe.to_string_lossy()); }
            } else if t.ends_with('-') { crate::task::restart_prefix(t); } else { let _ = crate::task::run(t); }
        }
        // still there a moment later: one that dies at once does not count
        if wait(80, up) && { thread::sleep(Duration::from_millis(1500)); up() } {
            log(&format!("{id}: restarted from Settings"));
            return Ok(format!("restarted {id}"));
        }
    }
    // its program or its task is gone (an antivirus takes both): put them back
    log(&format!("{id}: did not start again, installing it anew"));
    install_plugin(i)?;
    if wait(100, up) { Ok(format!("repaired {id}")) } else { Err(format!("{id} did not start")) }
}

/// The bar and our desktop end and Windows shows its own. The tasks stay, so the next sign-in, or a restart of the parts,
/// brings Bareshell back.
pub(crate) fn windows_desktop() -> Result<String, String> {
    // the desktop's keeper first: it would start the bar again
    let keeper = component_exe_paths("rust-explorer").into_iter().find(|p| p.ends_with("rs-shell.exe"));
    keeper.iter().for_each(|p| { proc::kill_exe(p); });
    running("topbar").into_iter().for_each(proc::kill);
    wait(30, || running("topbar").is_empty());
    winrust_common::settings::end_desktop(); // with it up Explorer opens as a folder window and brings no taskbar
    let bar = bar_dir().join("topbar.exe");
    let restored = if bar.is_file() { run(&bar.to_string_lossy(), &["--restore"]) } else { taskbar_back(); Ok(()) };
    winrust_common::settings::ensure_explorer_shell();
    winrust_common::settings::ensure_taskbar_drawn();
    log(&format!("the Windows desktop until the next sign-in: {restored:?}"));
    restored?;
    if winrust_common::settings::explorer_ready() { Ok("the Windows desktop is up".into()) } else { Err("Explorer did not start".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_is_a_plugin_with_known_programs() {
        for (id, exes, _) in PARTS {
            assert!(PLUGINS.iter().any(|p| p.name == id), "{id}");
            assert!(exes.iter().all(|n| component_exe_paths(id).iter().any(|p| p.ends_with(n))), "{id}");
        }
        assert!(restart_part("debloat").is_err());
    }
}
