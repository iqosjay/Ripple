//! Keep the same eight ordered sections as Android, including the optional skin-tone choices.
use super::*;
use crate::emoji::CATALOG;
use Action::*;

const COLS: usize = 8;
const ROWS: usize = 5;
const PAGE: usize = ROWS * COLS;

#[derive(Default)]
pub(super) struct Picker {
    first: usize,
    pub(super) variants: Option<usize>,
    pub(super) bounds: Rect,
}

impl Picker {
    pub(super) fn jump(&mut self, category: usize) {
        self.variants = None;
        self.first = CATALOG.starts[category];
    }
    pub(super) fn scroll(&mut self, rows: i32) {
        self.variants = None;
        self.first = self
            .first
            .saturating_add_signed(rows as isize * COLS as isize)
            .min(CATALOG.groups.len().saturating_sub(PAGE));
    }
    pub(super) fn expand(&mut self, group: usize) {
        if CATALOG.groups[group].choices.len() > 1 {
            self.variants = Some(group);
        }
    }
}

impl App {
    pub fn dismiss_picker(&mut self) {
        if !self.emoji || self.ringing().is_some() {
            return;
        }
        self.emoji = false;
        self.picker.variants = None;
        // A second click can arrive before WM_PAINT replaces the covered hit targets.
        self.hits.clear();
        self.hover = None;
        invalidate(self.hwnd);
    }

    pub(super) fn draw_picker(&mut self, c: &Canvas, x: f32, w: f32, foot: f32) {
        let p = self.p;
        let cell = ((w - 56.) / COLS as f32)
            .clamp(31., 41.)
            .min(((foot - 165.) / ROWS as f32).clamp(31., 41.))
            .floor();
        let width = cell * COLS as f32 + 20.;
        let height = cell * ROWS as f32 + 90.;
        let panel = Rect(x + 18., foot - 10. - height, width, height);
        self.picker.bounds = panel;
        self.hitbox(panel, EmojiBackground);
        c.fill(panel.shift(0., 3.), 14., p.shadow);
        c.fill(panel, 14., p.pane);
        let start = self.picker.first;
        let selected = CATALOG.groups[start].category;
        let variants = self.picker.variants;
        for (i, &first) in CATALOG.starts.iter().enumerate() {
            let tab = Rect(panel.0 + 10. + cell * i as f32, panel.1 + 6., cell, 36.);
            let hover = self.hitbox(tab, Category(i));
            if selected == i || hover {
                c.fill(
                    tab.inset(1.),
                    10.,
                    if selected == i { p.selected } else { p.hot },
                );
            }
            c.emoji(
                CATALOG.groups[first].choices[0].1,
                Rect(tab.0 + (cell - 22.) / 2., tab.1 + 7., 22., 22.),
            );
        }
        c.fill(
            Rect(panel.0 + 12., panel.1 + 46., width - 24., 1.),
            0.,
            p.line,
        );
        for slot in 0..PAGE {
            let (group, choice) = variants.map_or((start + slot, 0), |g| (g, slot));
            let Some(entry) = CATALOG.groups.get(group) else {
                break;
            };
            let Some(&(_, id)) = entry.choices.get(choice) else {
                break;
            };
            let b = Rect(
                panel.0 + 10. + (slot % COLS) as f32 * cell,
                panel.1 + 51. + (slot / COLS) as f32 * cell,
                cell,
                cell,
            );
            if self.hitbox(b, Emote(group, choice)) {
                c.fill(b.inset(1.), 9., p.hot);
            }
            c.emoji(id, b.inset((cell - 27.) / 2.));
            if variants.is_none() && entry.choices.len() > 1 {
                let corner = Rect(b.0 + cell - 12., b.1 + cell - 12., 12., 12.);
                let hover = self.hitbox(corner, Variants(group));
                c.fill(corner.inset(if hover { 2. } else { 4. }), 4., p.accent);
            }
        }
        let y = panel.1 + height - 35.;
        if variants.is_some() {
            self.tool(
                c,
                Rect(panel.0 + 9., y, 32., 32.),
                "\u{E72B}",
                EmojiBackground,
            );
            c.text(
                Rect(panel.0 + 49., y, width - 60., 32.),
                "选择表情样式",
                12,
                p.dim,
            );
        } else {
            c.text(
                Rect(panel.0 + 15., y, width - 97., 32.),
                "右键查看带点表情的更多样式",
                12,
                p.dim,
            );
            self.tool(
                c,
                Rect(panel.0 + width - 74., y, 32., 32.),
                "\u{E70E}",
                EmojiPage(-(ROWS as i32)),
            );
            self.tool(
                c,
                Rect(panel.0 + width - 40., y, 32., 32.),
                "\u{E70D}",
                EmojiPage(ROWS as i32),
            );
        }
    }
}
