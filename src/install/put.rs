//! Copies an unpacked plugin exe into place. Also a test target (std and the t!/tf! texts only).
use std::{fs, io, path::{Path, PathBuf}, sync::Mutex, thread, time::Duration};
use winrust_common::tf;

/// Files an antivirus took during the running step, by name: the installer says so instead of showing an error number.
pub(crate) static TAKEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Remembers `p` when `e` is Windows' "the file contains a virus" (225) or "was blocked for that reason" (226).
pub(crate) fn note_taken(p: &Path, e: &std::io::Error) {
    if matches!(e.raw_os_error(), Some(225 | 226)) {
        taken(p);
    }
}

fn taken(p: &Path) {
    TAKEN.lock().unwrap().push(p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()));
}

/// The unpacked exe is still there. An antivirus may delete it between unpacking and copying; the copy would then fail
/// with "cannot find the file" next to the destination's name, as if the installed program were missing.
pub(crate) fn staged(src: &Path) -> Result<(), String> {
    if src.is_file() {
        return Ok(());
    }
    taken(src);
    Err(tf!("{}: распакованного файла нет, возможно, его удалил антивирус", "{}: the unpacked file is gone, an antivirus may have removed it", ja: "{}: 展開したファイルがありません。ウイルス対策ソフトが削除した可能性があります", pt: "{}: o arquivo descompactado sumiu; talvez um antivírus o tenha removido", zh: "{}：解压的文件不见了，可能已被杀毒软件删除", es: "{}: el archivo desempaquetado ya no está; puede que un antivirus lo haya eliminado", de: "{}: Die entpackte Datei fehlt; möglicherweise hat ein Antivirenprogramm sie entfernt", fr: "{} : le fichier décompressé a disparu ; un antivirus l’a peut-être supprimé", tr: "{}: çıkarılan dosya yok; bir antivirüs programı onu silmiş olabilir", tw: "{}：解壓縮的檔案不見了，可能已被防毒軟體刪除", uk: "{}: розпакованого файлу немає, можливо, його видалив антивірус", src.display()))
}

/// taskkill returns before Windows (or an antivirus scan) releases the file, so retry ~6 s.
fn retry(mut op: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for _ in 0..30 {
        match op() {
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32)) => thread::sleep(Duration::from_millis(200)),
            r => return r,
        }
    }
    op()
}

/// Puts `src` over an exe that was just killed. The copy is made next to it as `<name>.new` (an abandoned one goes with
/// update/swap.rs `sweep_target`), is on the disk before the rename, and until then the installed exe stays as it is.
pub(crate) fn put(src: &Path, dst: &Path) -> Result<(), String> {
    staged(src)?;
    let new = PathBuf::from(format!("{}.new", dst.display()));
    let copy = || {
        let mut f = fs::File::create(&new)?;
        io::copy(&mut fs::File::open(src)?, &mut f)?;
        f.sync_all()
    };
    let r = retry(copy).and_then(|_| retry(|| fs::rename(&new, dst)));
    if r.is_err() {
        let _ = fs::remove_file(&new);
    }
    // the source can also go while the copy is retried
    r.inspect_err(|e| note_taken(dst, e)).map_err(|e| staged(src).err().unwrap_or_else(|| format!("{}: {e}", dst.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("winrust-put-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn copies_the_unpacked_exe() {
        let d = dir("copy");
        let (src, dst) = (d.join("tmp.exe"), d.join("installed.exe"));
        fs::write(&src, b"new").unwrap();
        fs::write(&dst, b"old").unwrap();
        put(&src, &dst).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"new");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_first_install_and_an_abandoned_copy() {
        let d = dir("first");
        let (src, dst) = (d.join("tmp.exe"), d.join("installed.exe"));
        fs::write(&src, b"new").unwrap();
        fs::write(d.join("installed.exe.new"), b"half of an older one").unwrap();
        put(&src, &dst).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"new");
        assert_eq!(fs::read_dir(&d).unwrap().count(), 2);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_failed_copy_keeps_the_installed_exe() {
        let d = dir("failed");
        let (src, dst) = (d.join("tmp.exe"), d.join("installed.exe"));
        fs::write(&src, b"new").unwrap();
        fs::write(&dst, b"old").unwrap();
        fs::create_dir(d.join("installed.exe.new")).unwrap(); // nothing can be written there
        assert!(put(&src, &dst).is_err());
        assert_eq!(fs::read(&dst).unwrap(), b"old");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_held_exe_is_kept_and_replaced_once_released() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dir("held");
        let (src, dst) = (d.join("tmp.exe"), d.join("installed.exe"));
        fs::write(&src, b"new").unwrap();
        fs::write(&dst, b"old").unwrap();
        let hold = || fs::OpenOptions::new().read(true).share_mode(1).open(&dst).unwrap();
        let busy = hold();
        assert!(put(&src, &dst).is_err());
        assert_eq!(fs::read(&dst).unwrap(), b"old");
        assert_eq!(fs::read_dir(&d).unwrap().count(), 2, "no copy is left behind");
        drop(busy);
        let busy = hold();
        let ends = thread::spawn(move || {
            thread::sleep(Duration::from_millis(400));
            drop(busy);
        });
        put(&src, &dst).unwrap();
        ends.join().unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"new");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_missing_source_is_named_not_the_installed_copy() {
        let d = dir("gone");
        let (src, dst) = (d.join("plugin-launcher-tmp-1").join("rust-explorer.exe"), d.join("rust-explorer.exe"));
        fs::write(&dst, b"old").unwrap();
        let e = put(&src, &dst).unwrap_err();
        assert!(e.starts_with(&src.display().to_string()), "{e}");
        assert!(!e.contains(&dst.display().to_string()), "{e}");
        assert!(e.contains("антивирус"), "tests run in Russian: {e}");
        assert_eq!(fs::read(&dst).unwrap(), b"old", "the installed copy is left alone");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn staged_accepts_only_a_file() {
        let d = dir("staged");
        assert!(staged(&d).is_err(), "a folder is not an exe");
        fs::write(d.join("a.exe"), b"x").unwrap();
        assert!(staged(&d.join("a.exe")).is_ok());
        let _ = fs::remove_dir_all(&d);
    }
}
