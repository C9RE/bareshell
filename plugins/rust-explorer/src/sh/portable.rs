use std::{cell::RefCell, ffi::c_void, path::{Path, PathBuf}};
use winrust_common::t;
use windows::{core::*, Win32::{Foundation::*, System::Com::*, UI::{Shell::{Common::ITEMIDLIST, *}, WindowsAndMessaging::SW_SHOWNORMAL}}};

// ---------- phones, cameras and other portable (MTP) devices ----------
// They are not drives: Windows shows them under This PC through the shell. Their folders get readable paths here
// ("Portable devices\Nothing Phone\Internal storage\DCIM"), mapped to the shell's own items. Their parsing names do not survive
// SHCreateItemFromParsingName on some phones: the storage folder then never opened (#319).

pub const PORTABLE: &str = "Portable devices";

thread_local! {
    pub(super) static ITEMS: RefCell<std::collections::HashMap<PathBuf, IShellItem>> = RefCell::new(std::collections::HashMap::new());
    /// The paths of ITEMS that several things of one folder share: a.jpg and a.heic can both be shown as "a".
    static TWICE: RefCell<std::collections::HashSet<PathBuf>> = RefCell::new(std::collections::HashSet::new());
}

/// Notes the things of `dir` as they were listed just now.
fn remember(dir: &Path, found: &[(String, IShellItem)]) {
    let mut seen = std::collections::HashSet::new();
    for (name, it) in found {
        let path = dir.join(name);
        TWICE.with_borrow_mut(|t| if seen.insert(name) { t.remove(&path); } else { t.insert(path.clone()); });
        ITEMS.with_borrow_mut(|m| m.insert(path, it.clone()));
    }
}

fn same_name() -> Error {
    Error::new(ERROR_DUP_NAME.to_hresult(), t!("На устройстве несколько объектов с этим именем в одной папке, и отличить их нельзя. Ничего не сделано. Переименуйте один из них на самом устройстве.", "Several items in this folder of the device have the same name, and they cannot be told apart. Nothing was done. Rename one of them on the device itself.", ja: "デバイスのこのフォルダーには同じ名前の項目が複数あり、区別できません。何も行われていません。デバイス側でどれかの名前を変更してください。", pt: "Vários itens nesta pasta do dispositivo têm o mesmo nome e não é possível distingui-los. Nada foi feito. Renomeie um deles no próprio dispositivo.", zh: "设备的此文件夹中有多个同名项目，无法区分。未执行任何操作。请在设备上重命名其中一个。", es: "Varios elementos de esta carpeta del dispositivo tienen el mismo nombre y no se pueden distinguir. No se hizo nada. Cambia el nombre de uno de ellos en el propio dispositivo.", de: "Mehrere Elemente in diesem Ordner des Geräts haben denselben Namen und lassen sich nicht unterscheiden. Es wurde nichts getan. Benennen Sie eines davon auf dem Gerät selbst um.", fr: "Plusieurs éléments de ce dossier de l’appareil portent le même nom et ne peuvent pas être distingués. Rien n’a été fait. Renommez l’un d’eux sur l’appareil lui-même.", tr: "Cihazdaki bu klasörde aynı ada sahip birden fazla öğe var ve ayırt edilemiyorlar. Hiçbir şey yapılmadı. Birini cihazın kendisinde yeniden adlandırın.", tw: "裝置的這個資料夾中有多個同名項目，無法區分。未執行任何動作。請在裝置上重新命名其中一個。", ko: "장치의 이 폴더에 이름이 같은 항목이 여러 개 있어 구분할 수 없습니다. 아무 작업도 하지 않았습니다. 장치에서 그중 하나의 이름을 바꾸세요.", uk: "На пристрої кілька об’єктів із цим іменем в одній теці, і розрізнити їх неможливо. Нічого не зроблено. Перейменуйте один із них на самому пристрої."))
}

/// Why `p` cannot be opened or deleted: its name does not say which thing on the device it is.
pub fn portable_unclear(p: &PathBuf) -> Option<String> { TWICE.with_borrow(|t| t.contains(p)).then(|| same_name().message()) }

/// The thing on a device that was listed as `p`, only when the name leaves no doubt.
pub(super) fn find(p: &PathBuf) -> Result<IShellItem> {
    if TWICE.with_borrow(|t| t.contains(p)) { return Err(same_name()); }
    ITEMS.with_borrow(|m| m.get(p).cloned()).ok_or_else(|| ERROR_NOT_FOUND.to_hresult().into())
}

pub fn is_portable(p: &PathBuf) -> bool { p.starts_with(PORTABLE) }

/// Resolve Paste after the menu closes. A portable item is a Shell object, not a directory on disk.
pub fn paste_target<'a>(dir: &'a Path, paths: &'a [PathBuf]) -> Result<&'a Path> {
    use windows::Win32::System::SystemServices::SFGAO_FOLDER;
    let [p] = paths else { return Ok(dir) };
    let folder = if is_portable(p) {
        // The cache is keyed by display path. Two sibling rows can share it; neither can safely be picked by name.
        let name = p.strip_prefix(dir).ok();
        let count = crate::ST.with_borrow(|st| if st.dir != dir { 0 } else {
            st.rows.iter().filter(|r| !r.hdr && Some(Path::new(&r.name)) == name).take(2).count()
        });
        if count != 1 { return Err(if count == 0 { ERROR_NOT_FOUND.to_hresult().into() } else { same_name() }); }
        let it = find(p)?;
        unsafe { it.GetAttributes(SFGAO_FOLDER)? }.0 & SFGAO_FOLDER.0 != 0
    } else { p.is_dir() };
    Ok(if folder { p } else { dir })
}

#[test]
fn portable_paste_uses_the_shell_item_at_selection() {
    use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
    unsafe { OleInitialize(None).unwrap() };
    let dir = PathBuf::from(PORTABLE).join("Synthetic paste target");
    let exe = std::env::current_exe().unwrap();
    crate::ST.with_borrow_mut(|st| {
        st.dir = dir.clone();
        st.rows = ["folder", "file"].map(|name| crate::row(name.into(), None)).into();
    });
    for (name, real, folder) in [("folder", exe.parent().unwrap(), true), ("file", exe.as_path(), false)] {
        let key = dir.join(name);
        let object = super::fileop::item(&real.to_owned()).unwrap();
        ITEMS.with_borrow_mut(|m| assert!(m.insert(key.clone(), object).is_none()));
        let target = paste_target(&dir, std::slice::from_ref(&key));
        if folder {
            crate::ST.with_borrow_mut(|st| st.rows.push(crate::row(name.into(), None)));
            assert_eq!(paste_target(&dir, std::slice::from_ref(&key)).unwrap_err().code(), ERROR_DUP_NAME.to_hresult());
            drop(crate::ST.with_borrow_mut(|st| st.rows.pop()));
        }
        drop(ITEMS.with_borrow_mut(|m| m.remove(&key)));
        assert_eq!(target.unwrap(), if folder { &key } else { &dir });
        assert_eq!(paste_target(&dir, std::slice::from_ref(&key)).unwrap_err().code(), ERROR_NOT_FOUND.to_hresult());
    }
    crate::ST.with_borrow_mut(|st| { st.rows.clear(); st.dir.clear(); });
    unsafe { OleUninitialize() };
}

#[test]
fn a_name_two_things_share_is_refused_until_it_is_clear_again() {
    use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
    unsafe { OleInitialize(None).unwrap() };
    let dir = PathBuf::from(PORTABLE).join("Synthetic twins");
    let object = |p: &Path| super::fileop::item(&p.to_owned()).unwrap();
    let exe = std::env::current_exe().unwrap();
    let (a, b) = (object(&exe), object(exe.parent().unwrap()));
    let (twin, other) = (dir.join("IMG_1"), dir.join("IMG_2"));
    remember(&dir, &[("IMG_1".into(), a.clone()), ("IMG_2".into(), a.clone()), ("IMG_1".into(), b)]);
    assert_eq!(super::fileop::item(&twin).unwrap_err().code(), ERROR_DUP_NAME.to_hresult());
    assert!(marshal_portable(std::slice::from_ref(&twin), &PathBuf::new()).is_err() && portable_unclear(&twin).is_some());
    assert!(super::fileop::item(&other).is_ok() && marshal_portable(std::slice::from_ref(&other), &PathBuf::new()).unwrap().len() == 1);
    remember(&dir, &[("IMG_1".into(), a)]);
    assert!(super::fileop::item(&twin).is_ok() && portable_unclear(&twin).is_none());
    assert_eq!(super::fileop::item(&dir.join("never listed")).unwrap_err().code(), ERROR_NOT_FOUND.to_hresult());
    ITEMS.with_borrow_mut(|m| m.retain(|p, _| !p.starts_with(&dir)));
    unsafe { OleUninitialize() };
}

pub(super) unsafe fn name_of(it: &IShellItem, sigdn: SIGDN) -> Option<String> {
    unsafe {
        let p = it.GetDisplayName(sigdn).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

/// None when the folder cannot be opened (the device is gone).
unsafe fn children(parent: &IShellItem) -> Option<Vec<IShellItem>> { unsafe {
    collect_children(|| parent.BindToHandler(None, &BHID_EnumItems).ok(),
                     |en: &mut IEnumShellItems, buf, n| en.Next(buf, Some(n)).is_ok())
} }

fn collect_children<E, T>(mut open: impl FnMut() -> Option<E>, mut next: impl FnMut(&mut E, &mut [Option<T>], &mut u32) -> bool) -> Option<Vec<T>> {
    let mut en = open()?;
    let mut out = vec![];
    let mut width = 32;
    loop {
        let mut buf = [const { None }; 32];
        let mut n = 0;
        if !next(&mut en, &mut buf[..width], &mut n) {
            if width == 1 { break; }
            let Some(fresh) = open() else { break };
            // A failed batch can advance the cursor: retry single items from the beginning, never splice two listings.
            en = fresh; width = 1; out.clear(); continue;
        }
        if n == 0 { break; }
        out.extend(buf.into_iter().take(n as usize).flatten()); // include the final partial batch (S_FALSE)
    }
    Some(out)
}

#[test]
fn shell_enumeration_keeps_partial_batches_and_restarts_on_failure() {
    for fail_at in [None, Some(1), Some(2)] {
        let mut calls = 0;
        let out = collect_children(|| Some(0..65), |input, buf, n| {
            calls += 1;
            if Some(calls) == fail_at { input.next(); return false; } // the failing batch consumed an item
            for (slot, item) in buf.iter_mut().zip(input) { *slot = Some(item); *n += 1; }
            true
        }).unwrap();
        assert_eq!(out, (0..65).collect::<Vec<_>>());
        assert_eq!(calls, fail_at.map_or(4, |failed| failed + 66));
    }
}

/// The devices under This PC that are not drives (no file-system path): phones, cameras, media players.
pub fn portable_devices() -> Vec<String> {
    unsafe {
        let Ok(pc) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_ComputerFolder, KF_FLAG_DEFAULT, None) else { return vec![] };
        let found: Vec<_> = children(&pc).unwrap_or_default().into_iter().filter_map(|it| {
            use windows::Win32::System::SystemServices::{SFGAO_FILESYSANCESTOR, SFGAO_FILESYSTEM, SFGAO_FOLDER};
            let a = it.GetAttributes(SFGAO_FOLDER | SFGAO_FILESYSTEM | SFGAO_FILESYSANCESTOR).ok()?.0;
            // drives and known folders carry a file-system path or contain one; a device has neither
            if a & SFGAO_FOLDER.0 == 0 || a & (SFGAO_FILESYSTEM.0 | SFGAO_FILESYSANCESTOR.0) != 0 { return None; }
            let parse = name_of(&it, SIGDN_DESKTOPABSOLUTEPARSING)?;
            if !parse.contains(r"\\?\") { return None; } // device paths (\\?\usb#..., \\?\swd#wpdbusenum#...), not shell folders like Network
            Some((name_of(&it, SIGDN_NORMALDISPLAY)?, it))
        }).collect();
        remember(Path::new(PORTABLE), &found);
        found.into_iter().map(|(name, _)| name).collect()
    }
}

/// The rows of a portable-device folder: (name, is folder). None when the device is gone.
pub fn portable_rows(dir: &PathBuf) -> Option<Vec<(String, bool)>> {
    if dir.as_os_str() == PORTABLE {
        return Some(portable_devices().into_iter().map(|n| (n, true)).collect());
    }
    let it = find(dir).or_else(|_| { portable_devices(); find(dir) }).ok()?;
    unsafe {
        let found: Vec<_> = children(&it)?.into_iter().filter_map(|c| Some((name_of(&c, SIGDN_NORMALDISPLAY)?, c))).collect();
        remember(dir, &found);
        Some(found.into_iter().map(|(shown, c)| {
            use windows::Win32::System::SystemServices::SFGAO_FOLDER;
            let folder = c.GetAttributes(SFGAO_FOLDER).is_ok_and(|a| a.0 & SFGAO_FOLDER.0 != 0);
            (shown, folder)
        }).collect())
    }
}

/// Apartment-agnostic shell item identifier for marshaling cached portable (MTP) items to a background STA worker.
pub struct PortablePidl(*mut ITEMIDLIST);
unsafe impl Send for PortablePidl {}
impl Drop for PortablePidl {
    fn drop(&mut self) {
        if !self.0.is_null() { unsafe { CoTaskMemFree(Some(self.0 as *const c_void)) }; }
    }
}

/// Captures PIDLs on the UI thread for any portable paths in `paths` or `dest` so a background STA worker can bind them.
/// An error when a name does not say which item is meant: the worker could not tell any more.
pub fn marshal_portable(paths: &[PathBuf], dest: &PathBuf) -> std::result::Result<Vec<(PathBuf, PortablePidl)>, String> {
    let mut out = Vec::new();
    for p in paths.iter().chain(std::iter::once(dest)) {
        if !is_portable(p) || out.iter().any(|(seen, _)| seen == p) { continue; }
        if let Some(e) = portable_unclear(p) { return Err(e); }
        let Ok(it) = find(p) else { continue };
        if let Ok(pidl) = unsafe { SHGetIDListFromObject(&it) } {
            out.push((p.clone(), PortablePidl(pidl)));
        }
    }
    Ok(out)
}

/// Keeps worker-thread `IShellItem` entries alive for the duration of a background transfer and drops them before `OleUninitialize`.
pub struct PortableScope(Vec<PathBuf>);
impl Drop for PortableScope {
    fn drop(&mut self) {
        ITEMS.with_borrow_mut(|m| {
            for p in &self.0 { m.remove(p); }
        });
    }
}

/// Registers marshaled portable PIDLs in the calling STA thread's `ITEMS` map.
pub fn enter_portable(pidls: Vec<(PathBuf, PortablePidl)>) -> PortableScope {
    let mut keys = Vec::with_capacity(pidls.len());
    for (path, pidl) in pidls {
        if let Ok(item) = unsafe { SHCreateItemFromIDList::<IShellItem>(pidl.0) } {
            ITEMS.with_borrow_mut(|m| { m.insert(path.clone(), item); });
            keys.push(path);
        }
    }
    PortableScope(keys)
}

/// Opens a file on a device with its default app (the shell copies it out first, as Explorer does).
pub fn open_portable(h: *mut c_void, p: &PathBuf) -> Result<()> {
    let it = find(p)?;
    unsafe {
        let pidl = SHGetIDListFromObject(&it)?;
        let mut ei = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_IDLIST, hwnd: HWND(h), lpIDList: pidl as *mut c_void, nShow: SW_SHOWNORMAL.0, ..Default::default() };
        let r = ShellExecuteExW(&mut ei);
        CoTaskMemFree(Some(pidl as *const c_void));
        r
    }
}

