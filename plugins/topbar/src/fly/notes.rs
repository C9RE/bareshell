//! topbar flyouts: the notifications beside the calendar (#126): grouped by app, newest first, a few of each until asked
//! for more. Drawing and hit testing share the rows laid out here; they are laid out again only when something changed.
use super::*;
use crate::notif::Note;

pub(super) const NOTES_W: i32 = 360;
const TOP: i32 = 54; // under the title
const EDGE: i32 = 12; // air on both sides and under the last row
const FEW: usize = 3; // cards of one app before "Show more"
const LINES: i32 = 2; // of a closed card's text

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Row {
    App { first: usize, n: usize }, // the newest notification of the app, and how many it has
    Card(usize),
    More { first: usize, left: usize }, // 0 left: all are shown, "Show fewer"
}

/// The notifications as they are laid out now.
#[derive(Default)]
pub(super) struct Notes {
    pub(super) list: Option<Vec<Note>>, // None: Windows does not let us read them
    pub(super) shown: Vec<(Row, RECT)>, // px, in the panel
    pub(super) total: usize, // rows, and where the shown ones start
    pub(super) first: usize,
    long: Vec<u32>, // cards with more text than a closed card shows
}

type Look = (Option<u32>, usize, i32, i64); // open card, first row, scale, minute

thread_local! {
    static NOTES: RefCell<std::rc::Rc<Notes>> = RefCell::default();
    static LOOK: Cell<Look> = const { Cell::new((None, 0, 0, 0)) };
    static STALE: Cell<bool> = const { Cell::new(true) };
    static WIDE: RefCell<HashSet<String>> = RefCell::default(); // the apps shown whole
    static FIRST: Cell<usize> = const { Cell::new(0) };
    static WHEEL: Cell<i32> = const { Cell::new(0) };
    static REVEAL: Cell<bool> = const { Cell::new(false) }; // a card was just opened: all of it, or as much as fits, must show
    pub(super) static TALL: Cell<i32> = const { Cell::new(0) }; // how far the open card's text can scroll in its place
    static GAUGE: RefCell<crate::surface::Surface> = RefCell::default(); // a dc and fonts to measure text with
}

pub(super) fn notes() -> std::rc::Rc<Notes> { NOTES.with_borrow(std::rc::Rc::clone) }

pub(super) fn reset() {
    FIRST.set(0);
    WHEEL.set(0);
    READING.set(None);
    TALL.set(0);
    WIDE.take();
    STALE.set(true);
}

/// Every app once, in the order of its newest notification, with its cards and the row that shows more or fewer.
fn rows(list: &[Note], wide: &HashSet<String>) -> Vec<Row> {
    let mut apps: Vec<(&str, Vec<usize>)> = Vec::new();
    for (i, n) in list.iter().enumerate() {
        match apps.iter_mut().find(|(k, _)| *k == n.source()) {
            Some((_, v)) => v.push(i),
            None => apps.push((n.source(), vec![i])),
        }
    }
    let mut out = Vec::new();
    for (key, cards) in apps {
        let (first, n) = (cards[0], cards.len());
        // one card over the limit is shown at once: the "Show 1 more" row would take its place
        let all = wide.contains(key) || n <= FEW + 1;
        out.push(Row::App { first, n });
        out.extend(cards.iter().take(if all { n } else { FEW }).map(|&i| Row::Card(i)));
        if n > FEW + 1 { out.push(Row::More { first, left: if all { 0 } else { n - FEW } }); }
    }
    out
}

/// The rows from `first` on that fit whole between `top` and `bottom`: nothing is cut, and no app's name ends the page
/// without a card under it. A row taller than the page takes the page, or what its app's name leaves of it.
fn page(heights: &[i32], rows: &[Row], first: usize, top: i32, bottom: i32) -> Vec<(usize, i32, i32)> {
    let mut out: Vec<(usize, i32, i32)> = Vec::new();
    let mut y = top;
    for (i, &h) in heights.iter().enumerate().skip(first) {
        let alone = matches!(out.as_slice(), [(k, ..)] if matches!(rows[*k], Row::App { .. }));
        let end = if out.is_empty() || alone { (y + h).min(bottom) } else { y + h };
        if end > bottom { break; }
        out.push((i, y, end));
        y = end;
    }
    if out.len() > 1 && matches!(rows[out[out.len() - 1].0], Row::App { .. }) { out.pop(); }
    out
}

/// The furthest a page may start: the last rows then fill it.
fn last_start(heights: &[i32], room: i32) -> usize {
    let mut left = room;
    let fit = heights.iter().rev().take_while(|&&h| { left -= h; left >= 0 }).count();
    heights.len() - fit.max(1).min(heights.len())
}

/// Where the page must start for row `open` to be on it whole; one taller than the page stands at its top.
fn start_showing(heights: &[i32], open: usize, first: usize, room: i32) -> usize {
    let mut start = first.min(open);
    while start < open && heights[start..=open].iter().sum::<i32>() > room { start += 1; }
    start
}

/// Where a card's text goes: right of its left air, clear of the time and the buttons on its first line.
pub(super) fn inner(card: RECT) -> RECT {
    RECT { left: card.left + sc(12), top: card.top + sc(8), right: card.right - sc(12), bottom: card.bottom - sc(14) }
}

/// The buttons of a card: dismiss, and open or close its whole text.
pub(super) fn buttons(card: RECT) -> [RECT; 2] {
    let at = |n: i32| { let right = card.right - sc(6 + 26 * n); RECT { left: right - sc(24), top: card.top + sc(5), right, bottom: card.top + sc(29) } };
    [at(0), at(1)]
}

pub(super) fn is_long(id: u32) -> bool { notes().long.contains(&id) }

/// Lays the notifications out again if they, or what is asked to be seen of them, changed. True: draw them again.
pub(super) fn refresh() -> bool {
    let look = |first| (READING.get(), first, sc(96), crate::notif::now() / 60);
    let new = {
        let list = crate::notif::LIST.lock().unwrap();
        if !STALE.get() && LOOK.get() == look(FIRST.get()) && *list == notes().list { return false; }
        list.clone()
    };
    if !new.iter().flatten().any(|n| Some(n.id) == READING.get()) { READING.set(None); }
    let next = unsafe { lay_out(new) };
    FIRST.set(next.first);
    LOOK.set(look(next.first));
    STALE.set(false);
    NOTES.set(std::rc::Rc::new(next));
    true
}

unsafe fn lay_out(list: Option<Vec<Note>>) -> Notes {
    let v = list.as_deref().unwrap_or_default();
    let rows = WIDE.with_borrow(|w| rows(v, w));
    let (left, right) = (sc(CAL_W + EDGE), sc(CAL_W + NOTES_W - EDGE));
    let (top, bottom) = (sc(TOP), sc(size(Kind::Cal).1 - EDGE));
    let mut long = Vec::new();
    let heights: Vec<i32> = if rows.is_empty() { Vec::new() } else {
        GAUGE.with_borrow_mut(|g| {
            let screen = GetDC(null_mut());
            g.resize(screen, 1, 1, false);
            ReleaseDC(null_mut(), screen);
            let old = SelectObject(g.dc, g.font(ui_face(), sc(12), 400));
            let line = text_height(g.dc, "Ag", 0);
            let h = rows.iter().map(|row| match *row {
                Row::App { .. } => sc(34),
                Row::More { .. } => sc(34),
                Row::Card(i) => {
                    let text = inner(RECT { left, top: 0, right, bottom: 0 });
                    let whole = if v[i].body.is_empty() { 0 } else { text_height(g.dc, &v[i].body, text.right - text.left) };
                    if whole > LINES * line { long.push(v[i].id); }
                    let body = if READING.get() == Some(v[i].id) { whole } else { whole.min(LINES * line) };
                    sc(8 + 20 + 14) + body // air, title, air and the gap to the next card
                }
            }).collect();
            SelectObject(g.dc, old);
            h
        })
    };
    let mut first = FIRST.get().min(last_start(&heights, bottom - top));
    if REVEAL.take() && let Some(open) = rows.iter().position(|r| matches!(r, Row::Card(i) if Some(v[*i].id) == READING.get())) {
        first = start_showing(&heights, open, first, bottom - top);
    }
    let shown = page(&heights, &rows, first, top, bottom).into_iter().map(|(i, t, b)| (rows[i], RECT { left, top: t, right, bottom: b })).collect();
    Notes { shown, total: rows.len(), first, long, list }
}

unsafe fn text_height(dc: HDC, s: &str, w: i32) -> i32 {
    winrust_common::dwrite::measure_text(dc, s, w, if w > 0 { DT_WORDBREAK | DT_NOPREFIX } else { DT_NOPREFIX }).1
}

/// The panel's own buttons over the list: do not disturb, and clear all.
pub(super) fn quiet_rect() -> RECT { r(CAL_W + NOTES_W - 152, 12, CAL_W + NOTES_W - 120, 42) }
pub(super) fn clear_rect() -> RECT { r(CAL_W + NOTES_W - 112, 12, CAL_W + NOTES_W - EDGE, 42) }
/// The cross at the end of an app's name.
pub(super) fn app_clear(row: RECT) -> RECT { RECT { left: row.right - sc(30), top: row.top + sc(6), right: row.right - sc(6), bottom: row.top + sc(30) } }

pub(super) fn hits() -> Vec<(RECT, Act)> {
    let page = notes();
    let mut v = vec![(quiet_rect(), Act::NoteQuiet)];
    let Some(list) = page.list.as_ref().filter(|l| !l.is_empty()) else { return v };
    v.push((clear_rect(), Act::NoteClear));
    for &(row, rc) in &page.shown {
        match row {
            Row::App { first, .. } => v.push((app_clear(rc), Act::NoteApp(list[first].id))),
            Row::More { first, .. } => v.push((rc, Act::NoteMore(list[first].id))),
            Row::Card(i) => {
                let (id, [x, more]) = (list[i].id, buttons(rc));
                v.push((RECT { bottom: rc.bottom - sc(6), ..rc }, Act::NoteOpen(id)));
                v.push((x, Act::Note(id)));
                if page.long.contains(&id) { v.push((more, Act::NoteRead(id))); }
            }
        }
    }
    v
}

pub(super) unsafe fn act(a: Act) {
    match a {
        Act::Note(id) => crate::notif::dismiss(id),
        Act::NoteApp(id) => crate::notif::dismiss_app(id),
        Act::NoteClear => crate::notif::clear(),
        Act::NoteQuiet => crate::quiet::toggle(),
        Act::NoteRead(id) => read(id),
        Act::NoteMore(id) => {
            let key = notes().list.iter().flatten().find(|n| n.id == id).map(|n| n.source().to_string());
            if let Some(key) = key { WIDE.with_borrow_mut(|w| if !w.remove(&key) { w.insert(key); }) }
        }
        Act::NoteOpen(id) => {
            crate::notif::mark_seen(id);
            if READING.get() != Some(id) && crate::notif::activate(id) {
                crate::notif::dismiss(id);
                close();
            } else if is_long(id) {
                read(id);
            }
        }
        _ => {}
    }
    STALE.set(true);
}

/// Opens a card's whole text, or closes it again.
fn read(id: u32) {
    NOTE_SCROLL.set(0);
    TALL.set(0); // until it is painted
    READING.set((READING.get() != Some(id)).then_some(id));
    REVEAL.set(READING.get().is_some());
}

/// The wheel over the notifications, `pt` in the panel: an open card longer than its place scrolls its text up to
/// its end, else the list moves by a row.
pub(super) unsafe fn wheel(hw: HWND, pt: POINT, delta: i32) {
    if pt.x < sc(CAL_W) || pt.x >= sc(CAL_W + NOTES_W) || pt.y < sc(TOP) || pt.y >= sc(size(Kind::Cal).1) { return; }
    let page = notes();
    let (at, end) = (NOTE_SCROLL.get(), TALL.get());
    let more = if delta < 0 { at < end } else { at > 0 };
    if more && end > 0 && page.shown.iter().any(|(row, rc)| pt.y >= rc.top && pt.y < rc.bottom
        && matches!(row, Row::Card(i) if page.list.as_ref().is_some_and(|l| Some(l[*i].id) == READING.get()))) {
        NOTE_SCROLL.set((NOTE_SCROLL.get() - sc(36) * delta / 120).max(0)); // the painter stops it at the end
    } else {
        let ticks = WHEEL.get() - delta;
        WHEEL.set(ticks % 120);
        let to = page.first.saturating_add_signed((ticks / 120) as isize).min(page.total);
        if to == page.first { return; }
        FIRST.set(to);
        refresh_calendar();
        hover_calendar(hw);
    }
    InvalidateRect(hw, null(), 0);
}

/// How long ago, short: it stands at the end of a title.
pub(super) fn age(secs: i64) -> String {
    let (m, h, d) = (secs / 60, secs / 3600, secs / 86400);
    if m < 1 {
        t!("сейчас", "now", ja: "今", pt: "agora", zh: "刚刚", es: "ahora", de: "jetzt", fr: "maintenant", tr: "şimdi", tw: "剛剛", ko: "지금", uk: "щойно").into()
    } else if h < 1 {
        tf!("{m} мин", "{m} min", ja: "{m}分", pt: "{m} min", zh: "{m} 分钟", es: "{m} min", de: "{m} Min.", fr: "{m} min", tr: "{m} dk.", tw: "{m} 分鐘", ko: "{m}분", uk: "{m} хв")
    } else if d < 1 {
        tf!("{h} ч", "{h} h", ja: "{h}時間", pt: "{h} h", zh: "{h} 小时", es: "{h} h", de: "{h} Std.", fr: "{h} h", tr: "{h} sa.", tw: "{h} 小時", ko: "{h}시간", uk: "{h} год")
    } else {
        tf!("{d} д", "{d} d", ja: "{d}日", pt: "{d} d", zh: "{d} 天", es: "{d} d", de: "{d} T.", fr: "{d} j", tr: "{d} g.", tw: "{d} 天", ko: "{d}일", uk: "{d} д")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(apps: &[&str]) -> Vec<Note> {
        apps.iter().enumerate().map(|(i, a)| Note { id: i as u32, aumid: (*a).into(), ..Note::default() }).collect()
    }

    #[test]
    fn apps_are_grouped_newest_first_and_long_ones_folded() {
        let l = list(&["mail", "chat", "mail", "mail", "mail", "mail"]);
        assert_eq!(rows(&l, &HashSet::new()), [
            Row::App { first: 0, n: 5 }, Row::Card(0), Row::Card(2), Row::Card(3), Row::More { first: 0, left: 2 },
            Row::App { first: 1, n: 1 }, Row::Card(1),
        ]);
        let all = rows(&l, &HashSet::from(["mail".to_string()]));
        assert_eq!(all.iter().filter(|r| matches!(r, Row::Card(_))).count(), 6);
        assert!(all.contains(&Row::More { first: 0, left: 0 }));
        // four fit without a fold: the row "Show 1 more" would be no smaller than the card
        assert!(!rows(&list(&["a"; 4]), &HashSet::new()).iter().any(|r| matches!(r, Row::More { .. })));
        assert!(rows(&[], &HashSet::new()).is_empty());
    }

    #[test]
    fn a_page_cuts_nothing_and_leaves_no_name_alone() {
        let rows = [Row::App { first: 0, n: 1 }, Row::Card(0), Row::App { first: 1, n: 1 }, Row::Card(1)];
        let h = [30, 60, 30, 60];
        assert_eq!(page(&h, &rows, 0, 0, 180), [(0, 0, 30), (1, 30, 90), (2, 90, 120), (3, 120, 180)]);
        assert_eq!(page(&h, &rows, 0, 0, 130), [(0, 0, 30), (1, 30, 90)]); // not the second name without its card
        assert_eq!(page(&h, &rows, 1, 0, 40), [(1, 0, 40)]); // taller than the page
        assert_eq!(page(&h, &rows, 0, 0, 70), [(0, 0, 30), (1, 30, 70)]); // taller than what the name leaves
        assert_eq!(last_start(&h, 180), 0);
        assert_eq!(last_start(&h, 100), 2);
        assert_eq!(last_start(&h, 10), 3);
        assert_eq!(last_start(&[], 10), 0);
    }

    #[test]
    fn an_opened_card_is_always_on_the_page() {
        let h = [30, 60, 60, 200, 60];
        assert_eq!(start_showing(&h, 1, 0, 180), 0); // it fits where it is
        assert_eq!(start_showing(&h, 3, 0, 300), 2); // no further than needed
        assert_eq!(start_showing(&h, 3, 0, 180), 3); // taller than the page: at its top
        assert_eq!(start_showing(&h, 1, 2, 180), 1);
    }

    #[test]
    fn an_age_is_one_short_unit() {
        assert_eq!([0, 59, 60, 3599, 3600, 86_400 * 2].map(age), ["сейчас", "сейчас", "1 мин", "59 мин", "1 ч", "2 д"]);
        assert_eq!(age(-5), "сейчас"); // a clock set back
    }
}
