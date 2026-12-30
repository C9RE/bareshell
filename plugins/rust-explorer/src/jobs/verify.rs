//! The check at the end of a move to another drive: before a file is deleted, its copy is read back and compared with it.
//! That takes as long as reading everything again, so the dialog says so and counts it from zero.
use super::*;
use crate::exact as fs;

impl Progress {
    pub(super) fn begin_verify(&self) {
        self.verifying.store(true, Relaxed);
        self.bytes.store(0, Relaxed);
        self.files.store(0, Relaxed);
    }

    /// What the job is doing now.
    pub(super) fn title(&self) -> String {
        if !self.verifying.load(Relaxed) { return self.what.clone(); }
        t!("Проверка копии перед удалением оригинала", "Checking the copy before removing the original", ja: "元のファイルを削除する前にコピーを検証中", pt: "Verificando a cópia antes de remover o original", zh: "删除原文件前正在校验副本", es: "Verificando la copia antes de eliminar el original", de: "Kopie wird geprüft, bevor das Original entfernt wird", fr: "Vérification de la copie avant suppression de l’original", tr: "Orijinal silinmeden önce kopya doğrulanıyor", tw: "刪除原始檔前正在驗證複本", ko: "원본을 삭제하기 전에 복사본 확인 중", uk: "Перевірка копії перед видаленням оригіналу").to_string()
    }
}

/// A size or time mismatch can rule out a copy (allow 2 s for FAT rounding, #2571).
pub(super) fn looks_changed(src: &Path, copy: &Path) -> bool {
    let (Ok(a), Ok(b)) = (fs::metadata(src), fs::metadata(copy)) else { return true };
    if a.len() != b.len() { return true; }
    let (Ok(x), Ok(y)) = (a.modified(), b.modified()) else { return false };
    x.duration_since(y).unwrap_or_else(|e| e.duration()) > std::time::Duration::from_secs(2)
}

/// Even identical timestamps can survive an edit, so compare bytes before deleting either file.
pub(super) fn changed_since_copy(src: &Path, copy: &Path) -> bool { changed_since_copy_counting(src, copy, |_| {}) }

/// The same; `seen` is told of the bytes as they are compared.
pub(super) fn changed_since_copy_counting(src: &Path, copy: &Path, seen: impl FnMut(u64)) -> bool {
    let len = match fs::metadata(src) {
        Ok(a) => a.len(),
        Err(e) => return e.kind() != std::io::ErrorKind::NotFound,
    };
    looks_changed(src, copy) || !same_bytes(src, copy, len, seen).unwrap_or(false) // unreadable: keep it
}

fn same_bytes(a: &Path, b: &Path, len: u64, mut seen: impl FnMut(u64)) -> std::io::Result<bool> {
    use std::io::Read;
    let (mut a, mut b) = (fs::File::open(a)?, fs::File::open(b)?);
    let chunk = len.clamp(1, 1 << 20) as usize; // a share answers many small reads slowly
    let (mut x, mut y) = (vec![0; chunk], vec![0; chunk]);
    loop {
        let n = a.read(&mut x)?;
        if n == 0 { return Ok(b.read(&mut y)? == 0); }
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] { return Ok(false); }
        seen(n as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_counts_from_zero_and_has_its_own_title() {
        let p = Progress::new("Moving".into());
        p.bytes.store(500, Relaxed);
        p.files.store(3, Relaxed);
        assert_eq!(p.title(), "Moving");
        p.begin_verify();
        assert_eq!((p.bytes.load(Relaxed), p.files.load(Relaxed)), (0, 0));
        assert_ne!(p.title(), "Moving");
    }

    #[test]
    fn every_byte_is_counted_once_and_a_late_difference_is_found() {
        let d = std::env::temp_dir().join(format!("rx-verify-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a"), d.join("b"));
        let mut data = vec![7u8; (3 << 20) + 11];
        std::fs::write(&a, &data).unwrap();
        std::fs::write(&b, &data).unwrap();
        let mut seen = 0;
        assert!(!changed_since_copy_counting(&a, &b, |n| seen += n));
        assert_eq!(seen, data.len() as u64);
        *data.last_mut().unwrap() = 8;
        std::fs::write(&b, &data).unwrap();
        assert!(changed_since_copy(&a, &b));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
