//! A button released over the previews: drop a dragged card, a media or thumbnail button, close, or bring forward.

use super::*;
use super::preview_state::{DRAG_CARD, PV, PV_AWAY, PV_BAR, PV_HOLD, PreviewCard, PreviewHold, move_card};
use super::preview_wnd::layout_cards;
use super::thumbbar;

/// The pointer is on the screen: clear of the previews, by the width of a gap, and of our bars.
unsafe fn off_previews(hwnd: HWND) -> bool {
    let (mut p, mut r): (POINT, RECT) = (zeroed(), zeroed());
    GetCursorPos(&mut p);
    GetWindowRect(hwnd, &mut r);
    let w = GetAncestor(WindowFromPoint(p), GA_ROOT);
    PtInRect(&inflate_rect(r, sc(GAP)), p) == 0 && w != BAR.load(Relaxed) as HWND && !crate::second::is_bar(w)
}

/// A held card with the pointer off the previews: the window's see-through copy follows it.
pub(super) unsafe fn drag_out(hwnd: HWND) {
    let Some((source, ..)) = DRAG_CARD.get() else { return };
    if off_previews(hwnd) { snapview::carry(source, hwnd) } else { snapview::carry_pause() }
}

pub(super) unsafe fn release(hwnd: HWND, msg: u32, x: i32, y: i32) {
    if msg == WM_LBUTTONUP && let Some((source, sx, sy)) = DRAG_CARD.take() {
        let out = off_previews(hwnd);
        let to = snapview::carry_end();
        if GetCapture() == hwnd { ReleaseCapture(); }
        SetTimer(hwnd, 1, 150, None);
        if out {
            if let Some(to) = to {
                hide_preview();
                if GetAsyncKeyState(VK_ESCAPE as i32) == 0 {
                    snapview::land(source, to); // the card was dropped on the screen: the window goes there
                }
            }
            return;
        }
        if to.is_some() && !drag_previews() {
            return; // taken out and brought back: nothing was meant
        }
        if drag_previews() && ((sx - x).abs() >= sc(4) || (sy - y).abs() >= sc(4)) {
            let (mut cards, cx, to) = PV.with_borrow(|p| (p.cards.clone(), p.cx, card_at(&p.rects, x, y)));
            if to.is_some_and(|k| move_card(&mut cards, source, k)) {
                crate::buttons::order_previews(&cards.iter().filter_map(PreviewCard::window_hwnd).collect::<Vec<_>>());
                layout_cards(hwnd, cards, cx);
            }
            return;
        }
    }
    if msg == WM_LBUTTONUP && PV_HOLD.get() == PreviewHold::WaitingRelease {
        // a header click released over a card (e.g. top bar or multi-row grid) must not pick or close that window
        PV_HOLD.set(PreviewHold::Hover);
        PV_AWAY.set(0);
        SetTimer(hwnd, 1, 150, None);
        return;
    }
    let Some((k, card, r, media)) = PV.with_borrow(|p| card_at(&p.rects, x, y).map(|k| (k, p.cards[k].clone(), p.rects[k], p.media.get(k).copied().unwrap_or(false)))) else { return };
    if msg == WM_LBUTTONUP && media {
        let tb = PV.with_borrow(|p| p.tb.get(k).cloned().unwrap_or_default());
        if tb.is_empty() {
            if let Some(j) = media_hit(&r, x, y) {
                crate::quick::media(j);
                InvalidateRect(hwnd, null(), 0);
                return;
            }
        } else if let Some(j) = tb_hit(&r, tb.len(), x, y) {
            if !tb[j as usize].enabled() {
                return;
            }
            if let Some(w) = card.window_hwnd() {
                thumbbar::click(w, tb[j as usize].id);
            }
            hide_preview();
            return;
        }
    }
    let c = close_rect(&r);
    let is_close = msg == WM_MBUTTONUP || (x >= c.left && x < c.right && y >= c.top && y < c.bottom);
    match card {
        PreviewCard::Group { members, focus, .. } => {
            let member_hwnds: Vec<HWND> = members.iter().map(|&(w, _)| w).collect();
            if is_close {
                for &w in &member_hwnds {
                    close_window(w);
                }
                let mut rest = PV.with_borrow(|p| p.cards.clone());
                if k < rest.len() && rest[k].is_group() {
                    rest.remove(k);
                }
                rest.retain(|card| match card {
                    PreviewCard::Window(w) => !member_hwnds.contains(w),
                    PreviewCard::Group { .. } => true,
                });
                if rest.is_empty() {
                    hide_preview();
                } else {
                    let mut wr: RECT = zeroed();
                    GetWindowRect(hwnd, &mut wr);
                    layout_cards(hwnd, rest, if vert() && PV_BAR.get().is_null() { (wr.top + wr.bottom) / 2 } else { (wr.left + wr.right) / 2 });
                }
            } else {
                hide_preview();
                bring_group(&member_hwnds, Some(focus));
            }
        }
        PreviewCard::Window(w) => {
            if is_close {
                close_window(w);
                let mut rest = PV.with_borrow(|p| p.cards.clone());
                if rest.is_empty() {
                    return;
                }
                if k < rest.len() && rest[k].window_hwnd() == Some(w) {
                    rest.remove(k);
                } else {
                    rest.retain(|card| card.window_hwnd() != Some(w));
                }
                let mut pruned = Vec::with_capacity(rest.len());
                for card in rest {
                    match card {
                        PreviewCard::Group { mut members, work, focus } => {
                            members.retain(|&(mw, _)| mw != w);
                            if members.len() >= 2 {
                                let next_focus = if members.iter().any(|&(mw, _)| mw == focus) { focus } else { members[0].0 };
                                pruned.push(PreviewCard::Group { members, work, focus: next_focus });
                            }
                        }
                        other => pruned.push(other),
                    }
                }
                if pruned.is_empty() {
                    hide_preview();
                } else {
                    let mut wr: RECT = zeroed();
                    GetWindowRect(hwnd, &mut wr);
                    layout_cards(hwnd, pruned, if vert() && PV_BAR.get().is_null() { (wr.top + wr.bottom) / 2 } else { (wr.left + wr.right) / 2 });
                }
            } else {
                hide_preview();
                bring(w);
            }
        }
    }
}

const DRAG_KEY: &str = r"HKCU\Software\WinRust\Enhancements";

/// Whether the previews of a group can be dragged into another order (off by default).
pub(crate) fn drag_previews() -> bool { i18n::reg::get_dword(DRAG_KEY, "DragPreviews") == Some(1) }
pub(crate) fn set_drag_previews(on: bool) { i18n::reg::set_dword(DRAG_KEY, "DragPreviews", u32::from(on)); }
