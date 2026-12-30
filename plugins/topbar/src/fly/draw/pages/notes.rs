#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use crate::fly::notes::{self, NOTES_W, Row, age, app_clear, buttons, clear_rect, inner, is_long, notes, quiet_rect};

/// The notifications beside the calendar.
pub(in crate::fly::draw) unsafe fn paint_notes(dc: HDC, h: i32, f_small: HFONT, f_glyph: HFONT, f_title: HFONT, f_gs: HFONT, f_label: HFONT, f_tiny: HFONT) {
    let (card, over, page) = (card(), OVER.get(), notes());
    let g = |a: Act, rc: RECT, from: u32, to: u32, rad: i32| glow(dc, rc.top * 4096 + rc.left + 1_000_000, over == Some(a), rc, from, to, rad);
    let small = |a: Act, rc: RECT, glyph: &str, from: u32| {
        g(a, rc, from, mix(from, pal().text, 0.12), sc(12));
        SelectObject(dc, f_gs);
        text(dc, glyph, rc, if over == Some(a) { pal().text } else { pal().dim }, DT_CENTER);
    };
    fill(dc, r(CAL_W, 16, CAL_W + 1, h - 16), pal().line, 0);
    SelectObject(dc, f_title);
    let head = RECT { left: sc(CAL_W + 24), top: sc(10), right: quiet_rect().left - sc(4), bottom: sc(42) };
    text(dc, t!("Уведомления", "Notifications", ja: "通知", pt: "Notificações", zh: "通知", es: "Notificaciones", de: "Benachrichtigungen", tr: "Bildirimler", tw: "通知", ko: "알림", uk: "Сповіщення"), head, pal().text, DT_LEFT);
    let (q, quiet) = (quiet_rect(), crate::quiet::on());
    if quiet { fill(dc, q, pal().accent, sc(10)); }
    g(Act::NoteQuiet, q, if quiet { pal().accent } else { pal().bg }, if quiet { mix(pal().accent, pal().text, 0.2) } else { pal().hover }, sc(10));
    SelectObject(dc, f_glyph);
    text(dc, "\u{E7ED}", q, if quiet { pal().bg } else { pal().dim }, DT_CENTER);

    let Some(list) = page.list.as_ref().filter(|l| !l.is_empty()) else {
        let mid = h / 2;
        SelectObject(dc, f_glyph);
        text(dc, "\u{EA8F}", r(CAL_W, mid - 44, CAL_W + NOTES_W, mid - 12), pal().dim, DT_CENTER);
        SelectObject(dc, f_small);
        let msg = if page.list.is_some() { t!("Новых уведомлений нет", "No new notifications", ja: "新しい通知はありません", pt: "Nenhuma notificação nova", zh: "没有新通知", es: "No hay notificaciones nuevas", de: "Keine neuen Benachrichtigungen", fr: "Aucune nouvelle notification", tr: "Yeni bildirim yok", tw: "沒有新通知", uk: "Нових сповіщень немає") } else { t!("Windows не отдаёт уведомления", "Windows does not share notifications", ja: "Windows が通知を共有していません", pt: "O Windows não compartilha as notificações", zh: "Windows 未提供通知", es: "Windows no comparte las notificaciones", de: "Windows gibt keine Benachrichtigungen weiter", fr: "Windows ne partage pas les notifications", tr: "Windows bildirimleri paylaşmıyor", tw: "Windows 未提供通知", uk: "Windows не передає сповіщення") };
        text(dc, msg, r(CAL_W + 12, mid - 8, CAL_W + NOTES_W - 12, mid + 20), pal().dim, DT_CENTER);
        return;
    };
    g(Act::NoteClear, clear_rect(), pal().bg, pal().hover, sc(8));
    SelectObject(dc, f_small);
    text(dc, t!("Очистить", "Clear all", ja: "すべて消去", pt: "Limpar tudo", zh: "全部清除", es: "Borrar todo", de: "Alle löschen", fr: "Tout effacer", tr: "Hepsini temizle", tw: "全部清除", uk: "Очистити"), clear_rect(), pal().accent, DT_CENTER);

    let now = crate::notif::now();
    for &(row, rc) in &page.shown {
        match row {
            Row::App { first, n } => {
                let (it, x) = (&list[first], app_clear(rc));
                let s = sc(18);
                let (ix, iy) = (rc.left + sc(4), rc.top + sc(9));
                let ic = if it.aumid.is_empty() { null_mut() } else { cached_icon(&wide(&format!(r"shell:AppsFolder\{}", it.aumid)), icon_px().max(sc(48))) };
                SelectObject(dc, f_label);
                if !ic.is_null() {
                    crate::icon_contrast::draw(dc, ix, iy, ic, s);
                } else if let Some(c) = it.app.chars().next() { // no icon (yet): its first letter stands there
                    let tile = RECT { left: ix, top: iy, right: ix + s, bottom: iy + s };
                    fill(dc, tile, mix(pal().bg, pal().accent, 0.25), sc(5));
                    text(dc, &c.to_uppercase().to_string(), tile, pal().text, DT_CENTER);
                }
                let name = RECT { left: ix + s + sc(8), top: rc.top + sc(6), right: x.left - sc(4), bottom: rc.top + sc(30) };
                text(dc, &if n > 1 { format!("{}  {n}", it.app) } else { it.app.clone() }, name, pal().dim, DT_LEFT);
                small(Act::NoteApp(it.id), x, "\u{E711}", pal().bg);
            }
            Row::More { first, left } => {
                let (id, rc) = (list[first].id, RECT { bottom: rc.bottom - sc(6), ..rc });
                g(Act::NoteMore(id), rc, pal().bg, pal().hover, sc(8));
                SelectObject(dc, f_small);
                let label = if left == 0 {
                    t!("Свернуть", "Show fewer", ja: "表示を減らす", pt: "Mostrar menos", zh: "收起", es: "Mostrar menos", de: "Weniger anzeigen", fr: "Afficher moins", tr: "Daha az göster", tw: "收合", ko: "간단히 보기", uk: "Згорнути").to_string()
                } else {
                    tf!("Показать ещё: {left}", "Show {left} more", ja: "さらに {left} 件", pt: "Mostrar mais {left}", zh: "再显示 {left} 条", es: "Mostrar {left} más", de: "{left} weitere anzeigen", fr: "Afficher {left} de plus", tr: "{left} tane daha göster", tw: "再顯示 {left} 則", ko: "{left}개 더 보기", uk: "Показати ще: {left}")
                };
                text(dc, &label, rc, pal().accent, DT_CENTER);
            }
            Row::Card(i) => {
                let n = &list[i];
                let (body_card, area, [x, more]) = (RECT { bottom: rc.bottom - sc(6), ..rc }, inner(rc), buttons(rc));
                fill(dc, body_card, card, sc(12));
                g(Act::NoteOpen(n.id), body_card, card, mix(card, pal().text, 0.06), sc(12));
                let long = is_long(n.id);
                let ends = if long { more.left } else { x.left };
                SelectObject(dc, f_tiny);
                let when = age(now - n.at);
                let tw = winrust_common::dwrite::measure_text(dc, &when, 0, DT_SINGLELINE | DT_NOPREFIX).0;
                let line = RECT { bottom: area.top + sc(18), right: ends - sc(4), ..area };
                text(dc, &when, line, pal().dim, DT_RIGHT);
                SelectObject(dc, f_label);
                text(dc, &n.title, RECT { right: line.right - tw - sc(8), ..line }, pal().text, DT_LEFT);
                SelectObject(dc, f_small);
                paint_body(dc, n, RECT { top: area.top + sc(20), ..area });
                small(Act::Note(n.id), x, "\u{E711}", card);
                if long { small(Act::NoteRead(n.id), more, if READING.get() == Some(n.id) { "\u{E70E}" } else { "\u{E70D}" }, card); }
            }
        }
    }
    let fit = page.shown.len();
    if fit < page.total {
        let (top, bottom) = (sc(56), sc(h - 16));
        let thumb = ((bottom - top) * fit as i32 / page.total as i32).max(sc(16));
        let y = top + (bottom - top - thumb) * page.first.min(page.total - fit) as i32 / (page.total - fit) as i32;
        fill(dc, RECT { left: sc(CAL_W + NOTES_W - 8), top: y, right: sc(CAL_W + NOTES_W - 5), bottom: y + thumb }, pal().dim, sc(2));
    }
}

/// A card's text: the first lines of it, or all of it with its own scroll when it is opened.
unsafe fn paint_body(dc: HDC, n: &crate::notif::Note, area: RECT) {
    let flags = DT_WORDBREAK | DT_NOPREFIX;
    let room = area.bottom - area.top;
    if n.body.is_empty() || room <= 0 { return; }
    if READING.get() != Some(n.id) {
        // half a line more than there is room for: rounding must not cost the last line, and "…" ends it
        let spare = winrust_common::dwrite::measure_text(dc, "Ag", 0, DT_NOPREFIX).1 / 2;
        winrust_common::dwrite::draw_text_clipped(dc, &n.body, RECT { bottom: area.bottom + spare, ..area }, area, pal().dim, flags | DT_END_ELLIPSIS);
        return;
    }
    let whole = winrust_common::dwrite::measure_text(dc, &n.body, area.right - area.left, flags).1;
    let offset = NOTE_SCROLL.get().min((whole - room).max(0));
    NOTE_SCROLL.set(offset);
    notes::TALL.set((whole - room).max(0));
    let body = RECT { top: area.top - offset, bottom: area.top - offset + whole, ..area };
    winrust_common::dwrite::draw_text_clipped(dc, &n.body, body, area, pal().dim, flags);
}
