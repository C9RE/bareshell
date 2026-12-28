//! The big buttons on top of the Bareshell page: updates, the other windows of Bareshell, and a restart of one part. A line
//! of them is two rows tall and drawn by both (`Row::Tiles`), like the style gallery.

use super::*;

pub(crate) struct Tile {
    pub(crate) label: String,
    pub(crate) glyph: &'static str,
    pub(crate) cmd: Cmd,
    pub(crate) on: bool,      // dim and dead while something runs
    pub(crate) accent: bool, // the one thing worth doing now
}

fn tile(label: &str, glyph: &'static str, cmd: Cmd, on: bool) -> Tile {
    Tile { label: label.into(), glyph, cmd, on, accent: false }
}

/// The two rows of a line of tiles.
fn line(tiles: Vec<Tile>) -> impl Iterator<Item = Row> {
    let tiles: std::rc::Rc<[Tile]> = tiles.into();
    (0..2).map(move |k| Row::Tiles(tiles.clone(), k))
}

/// Everything above the "Updates" section. `latest`: a newer version that was found; `busy`: a check, an update or a restart runs.
pub(crate) fn rows(latest: Option<&str>, busy: bool, there: impl Fn(&str) -> bool) -> Vec<Row> {
    let update = match latest {
        Some(v) => Tile { accent: true, ..tile(t!("Обновить сейчас", "Update now", ja: "今すぐ更新", pt: "Atualizar agora", zh: "立即更新", es: "Actualizar ahora", de: "Jetzt aktualisieren", fr: "Mettre à jour", tr: "Şimdi güncelle", tw: "立即更新", ko: "지금 업데이트", uk: "Оновити зараз"), "\u{E896}", Cmd::WinRustApply(v.into()), !busy) },
        None => tile(t!("Проверить обновления", "Check for updates", ja: "更新を確認", pt: "Procurar atualizações", zh: "检查更新", es: "Buscar actualizaciones", de: "Nach Updates suchen", fr: "Rechercher des mises à jour", tr: "Güncellemeleri denetle", tw: "檢查更新", ko: "업데이트 확인", uk: "Перевірити оновлення"), "\u{E895}", Cmd::WinRustUpdate, !busy),
    };
    let mut open = vec![update, tile(t!("Все настройки", "All settings", ja: "すべての設定", pt: "Todas as configurações", zh: "所有设置", es: "Toda la configuración", de: "Alle Einstellungen", fr: "Tous les paramètres", tr: "Tüm ayarlar", tw: "所有設定", ko: "모든 설정", uk: "Усі налаштування"), "\u{E713}", Cmd::Home, true)];
    if there("rust-shortcuts") {
        open.push(tile(t!("Горячие клавиши", "Shortcuts", ja: "ショートカット", pt: "Atalhos", zh: "快捷键", es: "Atajos", de: "Tastenkürzel", fr: "Raccourcis", tr: "Kısayollar", tw: "快速鍵", ko: "단축키", uk: "Гарячі клавіші"), "\u{E765}", Cmd::OpenShortcuts(None), true));
    }
    if there("wiztree") {
        open.push(tile(t!("Место на диске", "Disk space", ja: "ディスク容量", pt: "Espaço em disco", zh: "磁盘空间", es: "Espacio en disco", de: "Speicherplatz", fr: "Espace disque", tr: "Disk alanı", tw: "磁碟空間", ko: "디스크 공간", uk: "Місце на диску"), "\u{EDA2}", Cmd::Disk, true));
    }
    let parts = [
        ("topbar", t!("Панель задач", "Taskbar", ja: "タスクバー", pt: "Barra de tarefas", zh: "任务栏", es: "Barra de tareas", de: "Taskleiste", fr: "Barre des tâches", tr: "Görev çubuğu", tw: "工作列", ko: "작업 표시줄", uk: "Панель завдань"), "\u{E90E}"),
        ("rust-explorer", t!("Рабочий стол", "Desktop", ja: "デスクトップ", pt: "Área de trabalho", zh: "桌面", es: "Escritorio", de: "Desktop", fr: "Bureau", tr: "Masaüstü", tw: "桌面", ko: "바탕 화면", uk: "Робочий стіл"), "\u{E7F4}"),
        ("rust-search", t!("Поиск", "Search", ja: "検索", pt: "Pesquisa", zh: "搜索", es: "Búsqueda", de: "Suche", fr: "Recherche", tr: "Arama", tw: "搜尋", ko: "검색", uk: "Пошук"), "\u{E721}"),
    ];
    let restart: Vec<Tile> = parts.into_iter().filter(|p| there(p.0)).map(|(id, label, glyph)| tile(label, glyph, Cmd::RestartPart(id), !busy)).collect();
    let mut rows: Vec<Row> = line(open).collect();
    if !restart.is_empty() {
        rows.push(Row::Header(t!("Перезапустить", "Restart", ja: "再起動", pt: "Reiniciar", zh: "重启", es: "Reiniciar", de: "Neu starten", fr: "Redémarrer", tr: "Yeniden başlat", tw: "重新啟動", ko: "다시 시작", uk: "Перезапустити").into()));
        rows.extend(line(restart));
    }
    rows
}

/// Tile `c` of `n` in a line that fills `r`.
pub(crate) fn rect(r: RECT, n: usize, c: usize, dpi: i32) -> RECT {
    let gap = 8 * dpi / 96;
    let (n, c) = (n.max(1) as i32, c as i32);
    let step = (r.right - r.left - gap) / n;
    let left = r.left + gap + step * c;
    RECT { left, top: r.top + gap, right: left + step - gap, bottom: r.bottom - gap }
}

/// The line's first row and the tile under x, for row `i` under the pointer. None between two tiles.
pub(crate) fn under(rows: &[Row], i: usize, x: i32, (left, right): (i32, i32), dpi: i32) -> Option<(usize, usize)> {
    let Some(Row::Tiles(tiles, k)) = rows.get(i) else { return None };
    let n = tiles.len();
    let c = (0..n).find(|&c| {
        let r = rect(RECT { left, top: 0, right, bottom: 0 }, n, c, dpi);
        x >= r.left && x < r.right
    })?;
    Some((i - *k as usize, c))
}

/// The tile a click at x in row `i` presses.
pub(crate) fn at(rows: &[Row], i: usize, x: i32, col: (i32, i32), dpi: i32) -> Option<&Tile> {
    let (first, c) = under(rows, i, x, col, dpi)?;
    let Row::Tiles(tiles, _) = &rows[first] else { return None };
    tiles.get(c)
}

/// How many tiles start at row `i`; 0 for any other row.
pub(crate) fn count(rows: &[Row], i: usize) -> usize {
    match rows.get(i) {
        Some(Row::Tiles(tiles, 0)) => tiles.len(),
        _ => 0,
    }
}

/// One step along `n` tiles from `at`; None past an end.
pub(crate) fn along(at: usize, n: usize, back: bool) -> Option<usize> {
    if back { at.checked_sub(1) } else { Some(at + 1) }.filter(|&c| c < n)
}

/// A line of tiles in `r`. `lit`: the one under the pointer, `found`: the name a search opened, `armed`: waits for a second click.
pub(crate) unsafe fn paint(dc: HDC, ink: &mut Ink, r: RECT, tiles: &[Tile], lit: Option<usize>, a: &App, t: &Theme) {
    let p = |v: i32| v * a.dpi / 96;
    let d = if t.square { 0 } else { p(20) };
    for (c, tile) in tiles.iter().enumerate() {
        let b = rect(r, tiles.len(), c, a.dpi);
        let armed = a.armed.as_ref() == Some(&tile.label);
        unsafe {
            glass::with_canvas(dc, |g| {
                glass::field(g, b, t, d, if lit == Some(c) && tile.on { 1.0 } else { 0.0 });
                if tile.accent && tile.on {
                    glass::fill_rounded_on(g, b, t.accent, 0.22, d);
                }
                if tile.accent && tile.on || a.found.as_ref().is_some_and(|f| f.1 == tile.label) {
                    glass::outline(g, b, t.accent, 0.9, 1.5, d);
                }
            });
        }
        let icon = RECT { top: b.top + p(12), bottom: b.top + p(48), ..b };
        let name = RECT { left: b.left + p(6), top: b.top + p(50), right: b.right - p(6), bottom: b.bottom - p(10) };
        if armed {
            let again = t!("Нажмите ещё раз", "Click again", ja: "もう一度クリック", pt: "Clique de novo", zh: "再次点击", es: "Haz clic de nuevo", de: "Erneut klicken", fr: "Cliquez encore", tr: "Yeniden tıkla", tw: "再按一次", ko: "다시 클릭", uk: "Натисніть ще раз");
            ink.bold(13.5, again, RECT { left: name.left, right: name.right, ..icon }, winrust_common::style::BAD, DT_CENTER);
            ink.body(12.0, closes_folders(), name, t.dim, DT_CENTER);
            continue;
        }
        ink.icon(22.0, tile.glyph, icon, if tile.on { t.accent } else { t.dim }, DT_CENTER);
        ink.body(13.5, &tile.label, name, if tile.on { t.fg } else { t.dim }, DT_CENTER);
    }
}

/// Why the desktop's restart, the only tile that does, asks for a second click.
fn closes_folders() -> &'static str {
    t!("Открытые папки закроются", "Closes open folders", ja: "開いているフォルダーは閉じます", pt: "Fecha as pastas abertas", zh: "会关闭打开的文件夹", es: "Cierra las carpetas abiertas", de: "Schließt offene Ordner", fr: "Ferme les dossiers ouverts", tr: "Açık klasörleri kapatır", tw: "會關閉開啟的資料夾", ko: "열린 폴더가 닫힙니다", uk: "Відкриті теки закриються")
}

/// Opens Disk space; it asks for its administrator rights itself.
pub(crate) fn open_disk() -> bool {
    winrust_common::launch::program(&format!(r"{}\winrust-disk\wiztree.exe", winrust_common::launch::program_files_dir()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(rows: &[Row]) -> Vec<Vec<&str>> {
        rows.iter().filter_map(|r| match r {
            Row::Tiles(t, 0) => Some(t.iter().map(|t| t.glyph).collect()),
            _ => None,
        }).collect()
    }

    #[test]
    fn only_what_is_installed_has_a_tile() {
        let all = rows(None, false, |_| true);
        assert_eq!(names(&all).iter().map(Vec::len).collect::<Vec<_>>(), [4, 3]);
        assert_eq!(all.len(), 5, "two rows, a header, two rows");
        let few = rows(None, false, |id| id == "topbar");
        assert_eq!(names(&few).iter().map(Vec::len).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(rows(None, false, |_| false).len(), 2, "no empty Restart section");
    }

    #[test]
    fn an_update_leads_and_nothing_runs_twice() {
        let r = rows(Some("9.9.9"), false, |_| true);
        let first = at(&r, 1, 20, (0, 400), 96).unwrap();
        assert!(first.accent && first.on && matches!(&first.cmd, Cmd::WinRustApply(v) if v == "9.9.9"));
        let r = rows(Some("9.9.9"), true, |_| true);
        assert!(!at(&r, 0, 20, (0, 400), 96).unwrap().on);
        assert!(at(&r, 0, 390, (0, 400), 96).unwrap().on, "opening a window is always fine");
        assert!((0..3).all(|c| !at(&r, 3, 20 + 130 * c, (0, 400), 96).unwrap().on));
    }

    #[test]
    fn both_rows_of_a_line_find_the_same_tile_and_the_gaps_none() {
        let r = rows(None, false, |_| true);
        for dpi in [96, 144, 192] {
            let col = (100 * dpi / 96, 700 * dpi / 96);
            for c in 0..4 {
                let b = rect(RECT { left: col.0, top: 0, right: col.1, bottom: 0 }, 4, c, dpi);
                assert_eq!(under(&r, 0, (b.left + b.right) / 2, col, dpi), Some((0, c)));
                assert_eq!(under(&r, 1, b.left, col, dpi), Some((0, c)));
                assert_eq!(under(&r, 1, b.right, col, dpi), None);
                assert!(b.left > col.0 && b.right < col.1);
            }
        }
        assert_eq!(under(&r, 2, 300, (100, 700), 96), None, "the header");
    }

    #[test]
    fn the_keys_walk_along_a_line() {
        assert_eq!([along(0, 3, false), along(2, 3, false), along(0, 3, true), along(2, 3, true)], [Some(1), None, None, Some(1)]);
        let r = rows(None, false, |_| true);
        assert_eq!([0, 1, 2, 3].map(|i| count(&r, i)), [4, 0, 0, 3]);
    }
}
