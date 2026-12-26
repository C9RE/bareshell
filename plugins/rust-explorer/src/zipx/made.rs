//! What an extraction created, so that cancelling it takes back only that (#2651): another program may have saved a
//! file of its own into the new folder meanwhile.
use std::{fs, path::{Path, PathBuf}};

#[derive(Default)]
pub struct Made(Vec<PathBuf>);

impl Made {
    /// Call before creating `path`: notes it and every missing folder above it.
    pub fn add(&mut self, path: &Path) {
        let mut missing: Vec<PathBuf> = path.ancestors().take_while(|p| !p.as_os_str().is_empty() && !p.exists()).map(Into::into).collect();
        missing.reverse(); // parents first
        self.0.extend(missing);
    }

    /// Deepest first; a folder that holds anything else stays.
    pub fn remove(self) {
        for p in self.0.into_iter().rev() {
            let _ = if p.is_dir() { fs::remove_dir(p) } else { fs::remove_file(p) };
        }
    }
}

/// Unpacks what `pick` names; a cancelled one takes back what it made.
pub(super) fn extract_where(archive: &Path, out: &Path, pick: impl Fn(&str) -> Option<String>, total: impl FnOnce(u64), step: impl FnMut(u64) -> bool) -> Result<(), String> {
    let mut made = Made::default();
    let r = super::read::unpack(archive, out, pick, total, step, &mut made);
    if r.as_ref().is_err_and(|e| e == "cancelled") { made.remove(); }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn someone_elses_file_and_its_folder_stay() {
        let root = std::env::temp_dir().join(format!("rx-made-{}", std::process::id()));
        let out = root.join("batch");
        let mut made = Made::default();
        for p in [out.join("a.bin"), out.join(r"sub\b.bin")] {
            made.add(&p);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, "x").unwrap();
        }
        fs::write(out.join("notes.txt"), "mine").unwrap();
        made.remove();
        assert_eq!(fs::read(out.join("notes.txt")).unwrap(), b"mine");
        assert!(!out.join("a.bin").exists() && !out.join("sub").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
