use std::{ffi::OsStr, os::windows::{ffi::OsStrExt, fs::MetadataExt}, path::{Path, PathBuf}};
use winrust_common::files::name_key;

pub(super) fn sorted(files: impl Iterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut keyed: Vec<_> = files.map(|p| (p.file_name().map(|n| name_key(&n.to_string_lossy())), p)).collect();
    // Compare exact filename UTF-16 only when the Windows keys tie.
    keyed.sort_unstable_by(|(ka, a), (kb, b)| ka.cmp(kb).then_with(|| a.file_name().unwrap_or_default().encode_wide().cmp(b.file_name().unwrap_or_default().encode_wide())));
    keyed.into_iter().map(|(_, p)| p).collect()
}

pub(super) fn index_of(files: &[PathBuf], path: &OsStr) -> Option<usize> {
    // Case-sensitive folders can contain two names Windows sorts as equal.
    files.iter().position(|p| p.as_os_str() == path)
        .or_else(|| files.iter().position(|p| p.as_os_str().eq_ignore_ascii_case(path)))
}

/// Created, written, size: tells the file that was shown from another one saved under its name.
pub(super) type Stamp = (u64, u64, u64);

pub(super) fn stamp(path: &Path) -> Option<Stamp> {
    std::fs::metadata(path).ok().map(|m| (m.creation_time(), m.last_write_time(), m.file_size()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_replaced_under_the_same_name_has_another_stamp() {
        let f = std::env::temp_dir().join(format!("photoview-stamp-{}.png", std::process::id()));
        std::fs::write(&f, "one").unwrap();
        let shown = stamp(&f);
        assert!(shown.is_some());
        assert_eq!(stamp(&f), shown, "looking at it changes nothing");
        std::fs::remove_file(&f).unwrap();
        assert_eq!(stamp(&f), None);
        std::fs::write(&f, "another").unwrap();
        assert_ne!(stamp(&f), shown);
        std::fs::remove_file(&f).unwrap();
    }

    #[test]
    fn navigation_uses_the_folders_natural_name_order() {
        for expected in [["1.png", "2.png", "10.png"], ["été 02.jpg", "été 2.jpg", "été 10.jpg"]] {
            let files = sorted([expected[2], expected[0], expected[1]].into_iter().map(PathBuf::from));
            assert_eq!(files, expected.map(PathBuf::from));
        }

        let equal_keys = sorted(["photo2.JPG", "Photo2.jpg"].into_iter().map(PathBuf::from));
        assert_eq!(equal_keys, ["Photo2.jpg", "photo2.JPG"].map(PathBuf::from));
        assert_eq!(index_of(&equal_keys, OsStr::new("photo2.JPG")), Some(1));
        assert_eq!(index_of(&equal_keys, OsStr::new("PHOTO2.jpg")), Some(0));
    }
}
