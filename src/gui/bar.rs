//! The bar above the page, for those who want the address there: back, forward and
//! reload, then the address. It takes their place in the column or the strip.

use super::design::{self, *};
use super::prefs::{self, Side};
use super::*;

/// How tall the bar is, with the room between it and the page.
pub(super) const BAR_H: f32 = 44.0;

impl App {
    /// Where the bar is, in window css px, when there is one.
    pub(super) fn bar_box(&self) -> Option<Rect> {
        let p = prefs::get();
        if !p.bar {
            return None;
        }
        let w = self.w as f32 / self.scale;
        let cw = self.column_w();
        let top = if p.side == Side::Top && !self.column_hidden { STRIP } else { 0.0 };
        let x = if p.side == Side::Left { cw } else { 0.0 };
        Some(Rect::new(x, top, w - cw, BAR_H))
    }

    pub(super) fn draw_bar(&mut self) {
        let Some(b) = self.bar_box() else { return };
        // the window's buttons sit in its right end when they are not in the column
        let beside = self.w as f32 / self.scale - b.x - b.w;
        let taken = if b.y == 0.0 && !self.buttons_in_column() { (self.buttons_width() - beside).max(0.0) } else { 0.0 };
        let left = if b.x > 0.0 { b.x } else { PAD };
        self.draw_doors(left, b.y + (b.h - DOOR) / 2.0);
        let x = left + 3.0 * (DOOR + DOOR_GAP) + 4.0;
        self.draw_address_pill(Rect::new(x, b.y + (b.h - 32.0) / 2.0, (b.x + b.w - taken - CARD_GAP - x).max(40.0), 32.0));
    }

    /// Back, forward and reload, side by side from (x, y).
    pub(super) fn draw_doors(&mut self, x: f32, y: f32) {
        for (n, (hit, on, glyph)) in self.doors().into_iter().enumerate() {
            self.door_at(Rect::new(x + n as f32 * (DOOR + DOOR_GAP), y, DOOR, DOOR), hit, glyph, on);
        }
    }

    pub(super) fn doors(&self) -> [(Hit, bool, char); 3] {
        let (back, fwd) = self.can_go();
        [(Hit::Back, back, '\u{E72B}'), (Hit::Fwd, fwd, '\u{E72A}'), (Hit::Reload, true, if self.tab().loading { '\u{E711}' } else { '\u{E72C}' })]
    }

    /// The column with only each tab's letter. The wheel scrolls it, a middle click
    /// closes a tab, and the name of whatever is under the mouse comes up beside it.
    pub(super) fn draw_icons(&mut self, col: Rect) {
        let (p, s) = (prefs::get(), sk());
        let size = DOOR + 6.0;
        let x = col.x + (col.w - size) / 2.0;
        let hover = self.hover;
        // on the right it starts below the window's buttons
        let mut y = if p.side == Side::Right && self.frameless() { super::window::BAND + 8.0 } else { 10.0 };
        if !p.bar {
            for (hit, on, glyph) in self.doors() {
                self.door_at(Rect::new(col.x + (col.w - DOOR) / 2.0, y, DOOR, DOOR), hit, glyph, on);
                y += DOOR + 2.0;
            }
            self.door_at(Rect::new(col.x + (col.w - DOOR) / 2.0, y, DOOR, DOOR), Hit::Addr, '\u{E721}', true);
            y += DOOR + 10.0;
        }
        let order = self.visible_tabs();
        let bottom = col.h - 44.0;
        let step = size + 4.0;
        // the new tab button goes under the last one
        let fits = (((bottom - y) / step).floor() - 1.0).max(1.0) as usize;
        self.col_scroll = self.col_scroll.min(order.len().saturating_sub(fits));
        let ctrl = self.ctrl_held && p.tab_numbers;
        let paired = self.other_pane();
        let mut name = None;
        for (n, &i) in order.iter().enumerate().skip(self.col_scroll).take(fits) {
            let full_r = Rect::new(x, y, size, size);
            y += step;
            self.hits.push((full_r, Hit::Tab(i)));
            let r = design::give(full_r, self.give_of(Hit::Tab(i)));
            let t = &self.tabs[i];
            let cur = i == self.cur;
            let (letter, label, group, full) = (shell::letter_of(t), t.label().to_string(), t.group, t.full.is_some());
            let fill = if cur { design::tile_live() } else if hover == Hit::Tab(i) || Some(i) == paired { design::wash() } else { design::tile() };
            self.rect(r, fill, ROW_RADIUS);
            if let Some(g) = group {
                let c = self.group_colour(g);
                self.rect(Rect::new(col.x + 3.0, r.y + 8.0, 2.0, r.h - 16.0), c, 1.0);
            }
            let (mark, c) = if ctrl && n < 9 { ((n + 1).to_string(), s.accent) } else { (letter, if full { s.accent } else if cur { s.text } else { s.muted }) };
            let mw = self.ui_text(&mark, 13.0, 600, UI_FONT, c).1;
            self.label(&mark, r.x + (r.w - mw) / 2.0, r.y + (r.h - 13.0 * 1.33) / 2.0, 13.0, 600, c, r.w, UI_FONT);
            if hover == Hit::Tab(i) {
                name = Some((label, full_r));
            }
        }
        self.door_at(Rect::new(col.x + (col.w - DOOR) / 2.0, y + 2.0, DOOR, DOOR), Hit::NewTab, '\u{E710}', true);
        self.door_at(Rect::new(col.x + (col.w - DOOR) / 2.0, col.h - 36.0, DOOR, DOOR), Hit::Settings, '\u{E713}', true);
        if let Some((label, at)) = name.filter(|_| self.tab_menu.is_none() && self.tab_drag.as_ref().is_none_or(|d| !d.moving)) {
            let w = self.ui_text(&label, 12.5, 400, UI_FONT, s.text).1.min(280.0);
            let left = if p.side == Side::Right { col.x - w - 30.0 } else { col.x + col.w + 6.0 };
            self.icon_name = Some((label, Rect::new(left, at.y + (at.h - 30.0) / 2.0, w + 24.0, 30.0)));
        }
    }

    /// The name of the tab under the mouse in the column of letters, over the page.
    pub(super) fn draw_icon_name(&mut self) {
        if let Some((label, r)) = self.icon_name.take() {
            let s = sk();
            self.panel(r, 9.0, &LIST_SHADOW, 1.0);
            self.label(&label, r.x + 12.0, r.y + (r.h - 12.5 * 1.33) / 2.0, 12.5, 400, s.text, r.w - 24.0, UI_FONT);
        }
    }
}
