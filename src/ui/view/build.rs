//! The pieces a page is put together from: headings, rows, buttons and links.
use super::*;

pub(super) struct Build<'a> { pub v: View, pub w: &'a dyn Fn(&str, Font) -> f32 }
impl Build<'_> {
    pub(super) fn text(&mut self, s: &str, b: Box4, font: Font, tone: Tone, center: bool, wrap: bool) {
        self.v.texts.push(Text { s: s.into(), b, font, tone, center, wrap });
    }
    pub(super) fn head(&mut self, title: &str, sub: &str) {
        self.text(title, [PAD, 32.0, WIN_W - 60.0, 78.0], Font::Title, Tone::White, false, false);
        if !sub.is_empty() {
            self.text(sub, [PAD, 80.0, WIN_W - PAD, 104.0], Font::Body, Tone::Grey, false, false);
        }
    }
    pub(super) fn para(&mut self, s: &str, top: f32, bottom: f32) {
        self.text(s, [PAD, top, WIN_W - PAD - 100.0, bottom], Font::Body, Tone::Grey, false, true);
    }
    /// A page that says one thing: title, a few lines and its buttons in the middle.
    pub(super) fn say(&mut self, title: &str, s: &str, main: (Id, &str, Look), other: Option<(Id, &str)>) {
        self.text(title, [40.0, 84.0, WIN_W - 40.0, 138.0], Font::Mid, Tone::White, true, false);
        const WIDE: f32 = 520.0;
        // a line may break early: count with less than the real width
        let lines: f32 = s.split('\n').map(|l| ((self.w)(l, Font::Lead) / (WIDE - 60.0)).ceil().max(1.0)).sum();
        let bottom = 152.0 + lines * 24.0;
        self.text(s, [(WIN_W - WIDE) / 2.0, 152.0, (WIN_W + WIDE) / 2.0, bottom], Font::Lead, Tone::Grey, true, true);
        self.middle(main, bottom + 44.0);
        if let Some((id, label)) = other {
            self.links(&[(id, label)], bottom + 92.0);
        }
    }
    /// The main button in the middle of the page.
    pub(super) fn middle(&mut self, (id, label, look): (Id, &str, Look), mid: f32) {
        let half = (self.w)(label, Font::Row).ceil() / 2.0 + 34.0;
        self.v.items.push(Item { id, b: [WIN_W / 2.0 - half, mid - 23.0, WIN_W / 2.0 + half, mid + 23.0], label: label.into(), look });
    }
    /// Links next to each other in the middle of the page.
    pub(super) fn links(&mut self, all: &[(Id, &str)], mid: f32) {
        const GAP: f32 = 36.0;
        let w: f32 = all.iter().map(|(_, s)| (self.w)(s, Font::Row).ceil() + 2.0).sum::<f32>() + GAP * (all.len() - 1) as f32;
        let mut x = (WIN_W - w) / 2.0;
        for (id, s) in all {
            x = self.link(*id, s, Look::Link, x, mid) + GAP;
        }
    }
    /// A pill as wide as its label, its right end at `right`.
    pub(super) fn pill(&mut self, id: Id, label: &str, look: Look, right: f32, mid: f32, small: bool) -> f32 {
        let (h, side) = if small { (32.0, 17.0) } else { (44.0, 26.0) };
        let l = right - (self.w)(label, Font::Row).ceil() - 2.0 * side;
        self.v.items.push(Item { id, b: [l, mid - h / 2.0, right, mid + h / 2.0], label: label.into(), look });
        l
    }
    pub(super) fn link(&mut self, id: Id, label: &str, look: Look, left: f32, mid: f32) -> f32 {
        let r = left + (self.w)(label, Font::Row).ceil() + 2.0;
        self.v.items.push(Item { id, b: [left, mid - 15.0, r, mid + 15.0], label: label.into(), look });
        r
    }
    pub(super) fn foot(&mut self, left: Option<(Id, &str, Look)>, right: (Id, &str, Look)) {
        if let Some((id, s, look)) = left {
            self.link(id, s, look, PAD, WIN_H - 50.0);
        }
        self.pill(right.0, right.1, right.2, WIN_W - PAD, WIN_H - 50.0, false);
    }
    /// A group of rows; returns its top.
    pub(super) fn group(&mut self, top: f32, rows: &[(&str, &str)]) -> f32 {
        self.v.groups.push(([PAD, top, WIN_W - PAD, top + ROW_H * rows.len() as f32], rows.len()));
        for (k, (title, sub)) in rows.iter().enumerate() {
            let t = top + ROW_H * k as f32;
            self.text(title, [PAD + 16.0, t + 7.0, WIN_W - PAD - 260.0, t + 28.0], Font::Row, Tone::White, false, false);
            self.text(sub, [PAD + 16.0, t + 28.0, WIN_W - PAD - 80.0, t + 48.0], Font::Small, Tone::Grey, false, false);
        }
        top
    }
    pub(super) fn toggle(&mut self, id: Id, on: bool, top: f32, row: usize, label: &str) {
        let (r, mid) = (WIN_W - PAD - 16.0, top + ROW_H * (row as f32 + 0.5));
        self.v.items.push(Item { id, b: [r - 42.0, mid - 12.5, r, mid + 12.5], label: label.into(), look: Look::Toggle(on) });
    }
}
