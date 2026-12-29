use super::*;
use super::volume::{seek_penalty, without_link};
use super::walk::{Entry, JobError, JobProduct, free_name, spawn, walk_sized};
use crate::exact as fs;
use std::{path::{Path, PathBuf}, sync::{Condvar, Mutex, atomic::{AtomicU64, Ordering::Relaxed}}};
use winrust_common::{t, tf};

// ---------- ZIP / 7z / TAR / RAR ----------

/// Files at most this big are compressed on worker threads in memory; bigger ones are streamed by the writer itself.
const PAR_MAX: u64 = 64 << 20;
/// The files being compressed or waiting for the writer are at most this much together (compressing takes about as much again).
/// Every core stays busy with ordinary files; only many big ones wait for each other.
const IN_MEMORY: u64 = 256 << 20;

/// Memory the workers share: `take` waits until there is enough.
struct Room { free: Mutex<u64>, freed: Condvar }

/// Given back when dropped: once written, or when the writer gave up.
struct Held<'a>(&'a Room, u64);

impl Room {
    fn new(size: u64) -> Self { Room { free: Mutex::new(size), freed: Condvar::new() } }
    fn take(&self, n: u64) -> Held<'_> {
        *self.freed.wait_while(self.free.lock().unwrap(), |free| *free < n).unwrap() -= n;
        Held(self, n)
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        *self.0.free.lock().unwrap() += self.1;
        self.0.freed.notify_all();
    }
}

pub fn zip(h: isize, from: Vec<PathBuf>, dest: PathBuf) -> bool {
    let what = tf!("Упаковка {}", "Packing {}", ja: "{} を圧縮中", pt: "Compactando {}", zh: "正在压缩 {}", es: "Comprimiendo {}", de: "{} wird gepackt", fr: "Création de l’archive {}", tr: "{} paketleniyor", tw: "正在壓縮 {}", uk: "Пакування {}", dest.file_name().unwrap_or_default().to_string_lossy());
    spawn(h, what, move |p| {
        let r = zip_now(&from, &dest, p);
        if p.cancelled() { return Ok(JobProduct::None); }
        match r? {
            Some(link) => Err(JobError { message: without_link(&link), invalidate_undo: true }), // the archive is there
            None => Ok(JobProduct::Invalidate),
        }
    })
}

/// Archive name of an entry: forward slashes, as ZIP wants.
pub(super) fn zip_name(rel: &Path) -> String {
    rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

fn cancelled() -> String {
    t!("Отменено", "Cancelled", ja: "キャンセルされました", pt: "Cancelado", zh: "已取消", es: "Cancelado", de: "Abgebrochen", fr: "Annulé", tr: "İptal edildi", tw: "已取消", uk: "Скасовано").to_string()
}

/// Gives the first folder link that was left out, if any.
pub(super) fn zip_now(from: &[PathBuf], dest: &Path, p: &Progress) -> Result<Option<PathBuf>, String> {
    let (mut entries, mut skipped_link) = (vec![], None);
    let mut taken = std::collections::HashSet::new(); // lowercased: Windows unpacks names that differ in case onto one file
    for src in from {
        let name = src.file_name().ok_or_else(|| format!("{}: no name", src.display()))?.to_string_lossy();
        // search results and the desktop can hold same-named items from different folders: "x.txt", "x (2).txt"...
        let is_dir = fs::is_dir(src);
        let name = (1..).map(|n| crate::new_entry_name(&name, is_dir, n)).find(|n| taken.insert(n.to_lowercase())).unwrap();
        walk_sized(src, PathBuf::from(name), &mut entries, &p.cancel, &mut skipped_link).map_err(|e| format!("{}: {e}", src.display()))?;
        if !p.wait() { return Err(cancelled()); }
    }
    entries.retain(|e| e.0 != dest); // packing the folder the archive is written into
    p.total_files.store(entries.iter().filter(|e| e.2.is_some()).count() as u64, Relaxed);
    p.total_bytes.store(entries.iter().filter_map(|e| e.2).sum(), Relaxed);
    // only a file this job made is written and, on failure, removed: the name may have been taken since it was chosen (#2594)
    let file = fs::File::create_new(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    write_zip(file, from, dest, &entries, p).inspect_err(|_| _ = fs::remove_file(dest))?;
    Ok(skipped_link)
}

fn write_zip(file: std::fs::File, from: &[PathBuf], dest: &Path, entries: &[Entry], p: &Progress) -> Result<(), String> {
    use crate::zipx::{self, Writer};
    let mut w = Writer::new(std::io::BufWriter::with_capacity(1 << 20, file));
    let err = |e: &dyn std::fmt::Display, path: &Path| format!("{}: {e}", path.display());
    for (src, rel, size) in entries {
        if size.is_none() {
            w.add_dir(&zip_name(rel), zipx::dos_time(src)).map_err(|e| err(&e, src))?;
        }
    }
    let small: Vec<&Entry> = entries.iter().filter(|e| e.2.is_some_and(|s| s <= PAR_MAX)).collect();
    let hdd = from.iter().any(|p| seek_penalty(p)) || seek_penalty(dest);
    let threads = if hdd { 1 } else { std::thread::available_parallelism().map_or(4, |n| n.get()) };
    let next = AtomicU64::new(0);
    let room = Room::new(IN_MEMORY);
    let mut grew = Vec::new(); // since the walk: streamed like the big ones
    let (tx, rx) = std::sync::mpsc::sync_channel(threads * 2);
    let written: Result<(), String> = std::thread::scope(|s| {
        for _ in 0..threads {
            let tx = tx.clone();
            let (small, next, room) = (&small, &next, &room);
            s.spawn(move || {
                while let Some(e) = small.get(next.fetch_add(1, Relaxed) as usize) {
                    if !p.wait() { break; }
                    let size = e.2.unwrap_or(0);
                    let held = room.take(size);
                    let r = zipx::prepare_upto(zip_name(&e.1), &e.0, size).map_err(|x| format!("{}: {x}", e.0.display()));
                    if tx.send((*e, r, held)).is_err() {
                        break; // the writer gave up
                    }
                }
            });
        }
        drop(tx);
        for (e, r, _held) in rx {
            if !p.wait() { return Err(cancelled()); }
            let Some(f) = r? else { grew.push(e); continue };
            let n = f.uncompressed_size();
            w.add_prepared(f).map_err(|e| e.to_string())?;
            p.bytes.fetch_add(n, Relaxed);
            p.files.fetch_add(1, Relaxed);
        }
        Ok(())
    });
    written?;
    for (src, rel, _) in entries.iter().filter(|e| e.2.is_some_and(|s| s > PAR_MAX)).chain(grew) {
        if !p.wait() { return Err(cancelled()); }
        p.set_current(rel);
        w.add_stream(zip_name(rel), src, |n| { p.bytes.fetch_add(n, Relaxed); p.wait() }).map_err(|e| err(&e, src))?;
        p.files.fetch_add(1, Relaxed);
    }
    if !p.wait() { return Err(cancelled()); } // the workers only stop: without this an empty archive would stay
    w.finish().map_err(|e| err(&e, dest))?;
    Ok(())
}

pub fn is_archive(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip") || e.eq_ignore_ascii_case("7z")) || tar_rar::stem(p).is_some()
}

/// Unpacks each archive into a new folder named after it, in the folder given with it.
pub fn extract(h: isize, archives: Vec<(PathBuf, PathBuf)>) -> bool {
    let what = tf!("Распаковка {}", "Extracting {}", ja: "{} を展開中", pt: "Extraindo {}", zh: "正在解压 {}", es: "Extrayendo {}", de: "{} wird entpackt", fr: "Extraction de {}", tr: "{} çıkarılıyor", tw: "正在解壓縮 {}", uk: "Розпакування {}", archives.iter().map(|(a, _)| a.file_name().unwrap_or_default().to_string_lossy()).collect::<Vec<_>>().join(", "));
    spawn(h, what, move |p| {
        p.total_files.store(archives.len() as u64, Relaxed);
        let mut failed = Vec::new(); // one bad archive does not keep the others packed
        for (a, dir) in &archives {
            if !p.wait() { return Ok(JobProduct::None); }
            p.set_current(a);
            let stem = tar_rar::stem(a).unwrap_or_else(|| a.file_stem().unwrap_or_default().to_string_lossy().into_owned());
            let out = free_name(dir, &stem, true);
            let r = extract_with(a, &out, p);
            if r.is_err() && p.cancelled() {
                return Ok(JobProduct::None);
            }
            if let Err(e) = r { failed.push(format!("{}: {e}", a.display())); }
            p.files.fetch_add(1, Relaxed);
        }
        if failed.is_empty() { return Ok(JobProduct::Invalidate); }
        Err(JobError { message: failed.join("\n"), invalidate_undo: failed.len() < archives.len() })
    })
}

/// Takes the chosen things of a browsed archive out into `out`, a folder that does not exist yet.
pub fn extract_names(h: isize, archive: PathBuf, names: Vec<String>, out: PathBuf) -> bool {
    let what = tf!("Распаковка {}", "Extracting {}", ja: "{} を展開中", pt: "Extraindo {}", zh: "正在解压 {}", es: "Extrayendo {}", de: "{} wird entpackt", fr: "Extraction de {}", tr: "{} çıkarılıyor", tw: "正在解壓縮 {}", uk: "Розпакування {}", archive.file_name().unwrap_or_default().to_string_lossy());
    spawn(h, what, move |p| {
        p.set_current(&archive);
        let r = crate::zipx::extract_some_with(&archive, &names, &out, |t| _ = p.total_bytes.fetch_add(t, Relaxed), |n| { p.bytes.fetch_add(n, Relaxed); p.wait() });
        if r.is_err() && p.cancelled() { return Ok(JobProduct::None); }
        r.map_err(|e| format!("{}: {e}", archive.display()))?;
        Ok(JobProduct::Invalidate)
    })
}

/// Takes `names` out of a .zip into the new temp folder `out`, to open the file or for the clipboard.
pub fn take_out(h: isize, archive: PathBuf, names: Vec<String>, out: PathBuf, open: bool) -> bool {
    let what = tf!("Распаковка {}", "Extracting {}", ja: "{} を展開中", pt: "Extraindo {}", zh: "正在解压 {}", es: "Extrayendo {}", de: "{} wird entpackt", fr: "Extraction de {}", tr: "{} çıkarılıyor", tw: "正在解壓縮 {}", uk: "Розпакування {}", archive.file_name().unwrap_or_default().to_string_lossy());
    spawn(h, what, move |p| {
        p.set_current(&archive);
        let r = crate::zipx::extract_some_with(&archive, &names, &out, |t| _ = p.total_bytes.fetch_add(t, Relaxed), |n| { p.bytes.fetch_add(n, Relaxed); p.wait() });
        if r.is_err() { let _ = fs::remove_dir_all(&out); } // made just now, for this
        if p.cancelled() { return Ok(JobProduct::None); }
        r.map_err(|e| format!("{}: {e}", archive.display()))?;
        Ok(JobProduct::Taken(crate::taken_out(&out, &names), open))
    })
}

/// A 7z entry's data that stops when the job is cancelled (and waits while it is paused).
struct Stoppable<'a>(&'a mut dyn std::io::Read, &'a Progress);

impl std::io::Read for Stoppable<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        // not `Interrupted`: io::copy would just try again
        if !self.1.wait() { return Err(std::io::Error::other("cancelled")); }
        self.0.read(buf)
    }
}

/// Writes a file of a 7z as the library would, but with the mark of the web on it before any of its data: what an error or a
/// closed program leaves behind has it too.
fn write_7z(entry: &sevenz_rust2::ArchiveEntry, data: &mut dyn std::io::Read, path: &Path, zone: Option<&str>) -> std::io::Result<()> {
    use std::{os::windows::fs::FileTimesExt, time::{Duration, UNIX_EPOCH}};
    if let Some(d) = path.parent() { fs::create_dir_all(d)?; }
    let f = fs::File::create_new(path)?;
    if let Some(m) = zone { crate::zipx::mark::put(path, m); } // before the times: it changes them
    let mut w = std::io::BufWriter::with_capacity(1 << 18, &f);
    std::io::copy(data, &mut w)?;
    std::io::Write::flush(&mut w)?;
    // 0: the archive does not say
    let time = |t: sevenz_rust2::NtTime| Some(u64::from(t)).filter(|&t| t > 0).and_then(|t|
        UNIX_EPOCH.checked_sub(Duration::from_secs(11_644_473_600))?.checked_add(Duration::new(t / 10_000_000, (t % 10_000_000) as u32 * 100)));
    let mut times = std::fs::FileTimes::new();
    if let Some(t) = time(entry.access_date()) { times = times.set_accessed(t); }
    if let Some(t) = time(entry.last_modified_date()) { times = times.set_modified(t); }
    if let Some(t) = time(entry.creation_date()) { times = times.set_created(t); }
    let _ = f.set_times(times);
    Ok(())
}

/// Entry names that would land outside `out` are refused (zip-slip).
#[cfg(test)]
pub(super) fn extract_one(archive: &Path, out: &Path) -> Result<(), String> {
    extract_with(archive, out, &Progress::new(String::new()))
}

fn extract_with(archive: &Path, out: &Path, p: &Progress) -> Result<(), String> {
    if !p.wait() { return Err(cancelled()); }
    if tar_rar::stem(archive).is_some() { return tar_rar::extract(archive, out, p); }
    let is7z = archive.extension().is_some_and(|e| e.eq_ignore_ascii_case("7z"));
    if is7z {
        // the library's own path lets a drive letter inside a name ("a/D:/x") leave the folder: take ours, as for ZIP
        let mut made = crate::zipx::Made::default();
        made.add(out);
        let zone = crate::zipx::mark::of(archive);
        let r = sevenz_rust2::decompress_file_with_extract_fn(archive, out, |entry, data, _| {
            if !p.wait() { return Ok(false); }
            let Some(path) = crate::zipx::safe_path(out, entry.name()).map_err(|e| sevenz_rust2::Error::Other(e.into()))? else { return Ok(true) };
            let path = if entry.is_directory() { path } else { crate::zipx::unused(path) };
            made.add(&path);
            if entry.is_directory() { return sevenz_rust2::default_entry_extract_fn(entry, data, &path); }
            write_7z(entry, &mut Stoppable(data, p), &path, zone.as_deref())?;
            Ok(true)
        });
        if p.cancelled() { made.remove(); return Err("cancelled".into()); }
        return r.map_err(|e| e.to_string());
    }
    crate::zipx::extract(archive, out, |t| _ = p.total_bytes.fetch_add(t, Relaxed), |n| { p.bytes.fetch_add(n, Relaxed); p.wait() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(tag: &str, files: &[(&str, Vec<u8>, u64)]) -> (Result<(), String>, Vec<(String, Vec<u8>)>) {
        use std::io::Read;
        let d = std::env::temp_dir().join(format!("rx-pack-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let entries: Vec<Entry> = files.iter().map(|(name, data, listed)| {
            if *name != "missing" { std::fs::write(d.join(name), data).unwrap(); }
            (d.join(name), PathBuf::from(name), Some(*listed))
        }).collect();
        let (dest, p) = (d.join("packed.zip"), Progress::new(String::new()));
        let r = write_zip(fs::File::create_new(&dest).unwrap(), std::slice::from_ref(&d), &dest, &entries, &p);
        let mut got = vec![];
        if r.is_ok() {
            assert_eq!(p.files.load(Relaxed), files.len() as u64);
            assert_eq!(p.bytes.load(Relaxed), files.iter().map(|f| f.1.len() as u64).sum::<u64>());
            let mut z = zip::ZipArchive::new(std::fs::File::open(&dest).unwrap()).unwrap();
            for i in 0..z.len() {
                let mut f = z.by_index(i).unwrap();
                let mut data = vec![];
                f.read_to_end(&mut data).unwrap();
                got.push((f.name().unwrap().into_owned(), data));
            }
        }
        fs::remove_dir_all(&d).unwrap();
        got.sort();
        (r, got)
    }

    /// The size the walk saw is not the size on disk: nothing is cut off and nothing is missing.
    #[test]
    fn files_that_grew_or_shrank_are_packed_whole() {
        let data = |n: usize| (0..n).map(|i| (i / 7) as u8).collect::<Vec<u8>>();
        let files = [("big", data(3_000_000), PAR_MAX + 1), ("empty", vec![], 0), ("grew", data(3_000_001), 1), ("same", data(70_000), 70_000), ("shrank", data(10), 5_000)];
        let (r, got) = pack("sizes", &files);
        r.unwrap();
        assert!(got.iter().map(|(n, d)| (n.as_str(), d)).eq(files.iter().map(|(n, d, _)| (*n, d))));
    }

    /// Far more than fits in memory at once: the workers wait for each other and never for ever, after an error too.
    #[test]
    fn many_big_files_wait_for_memory() {
        let names: Vec<String> = (0..40).map(|i| format!("f{i:02}")).collect();
        let mut files: Vec<(&str, Vec<u8>, u64)> = names.iter().map(|n| (n.as_str(), n.as_bytes().to_vec(), PAR_MAX)).collect();
        let (r, got) = pack("many", &files);
        r.unwrap();
        assert_eq!(got.len(), 40);
        files.insert(3, ("missing", vec![], PAR_MAX));
        assert!(pack("error", &files).0.unwrap_err().contains("missing"));
    }

    #[test]
    fn files_from_a_downloaded_7z_are_marked_and_keep_their_time() {
        let d = std::env::temp_dir().join(format!("rx-7z-mark-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/setup.exe"), "data").unwrap();
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
        crate::zipx::set_mtime(&d.join("src/setup.exe"), time);
        let a = d.join("a.7z");
        sevenz_rust2::compress_to_path(d.join("src"), &a).unwrap();
        extract_one(&a, &d.join("local")).unwrap();
        assert!(std::fs::read_to_string(d.join("local/setup.exe:Zone.Identifier")).is_err());
        std::fs::write(d.join("a.7z:Zone.Identifier"), "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
        extract_one(&a, &d.join("web")).unwrap();
        let file = d.join("web/setup.exe");
        assert!(std::fs::read_to_string(d.join("web/setup.exe:Zone.Identifier")).unwrap().contains("ZoneId=3"));
        assert_eq!((std::fs::read_to_string(&file).unwrap(), fs::metadata(&file).unwrap().modified().unwrap()), ("data".into(), time));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn room_is_never_overbooked() {
        let (room, used) = (Room::new(100), AtomicU64::new(0));
        std::thread::scope(|s| for n in 1..=16 {
            let (room, used) = (&room, &used);
            s.spawn(move || for _ in 0..200 {
                let _held = room.take(n * 6);
                assert!(used.fetch_add(n * 6, Relaxed) + n * 6 <= 100);
                used.fetch_sub(n * 6, Relaxed);
            });
        });
        assert_eq!(*room.free.lock().unwrap(), 100);
    }
}
