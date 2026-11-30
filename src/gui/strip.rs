//! The tabs across the top, for those who like them there: a strip above the page with
//! back, forward and reload at its left, the tabs at a fixed width so the close button
//! never moves under the mouse, and the spaces and the browser's own pages at its right.
//! Tabs give way when there are many: narrower than 80 they show their letter alone,
//! and at 36 they stop shrinking. Ctrl+Shift+S moves the tabs between here and the side.

use super::design::{self, *};
use super::prefs::{self, Side};
use super::*;

/// A tab's widest, and its narrowest.
const TAB_W: f32 = 186.0;
const TAB_MIN: f32 = 36.0;
const TAB_GAP: f32 = 2.0;
/// A pinned tab: a square with its letter.
const PIN_W: f32 = 30.0;
/// Narrower than this a tab shows only its letter.
const TITLED: f32 = 80.0;

impl App {
    pub(super) fn tabs_on_top(&self) -> bool {
        prefs::get().side == Side::Top
    }

    /// Ctrl+Shift+S: the tabs go from the side to the top, or back to the side.
    pub(super) fn turn_tabs(&mut self) {
        let to = if self.tabs_on_top() { "left" } else { "top" };
        prefs::set("side", to);
        self.column_hidden = false;
        self.apply_prefs();
        self.say(if to == "top" { "tabs across the top" } else { "tabs down the side" });
    }

    pub(super) fn draw_strip(&mut self) {
        if self.column_hidden {
            return;
        }
        let (p, s) = (prefs::get(), sk());
        // the window's own buttons take the far right
        let w = self.w as f32 / self.scale - self.buttons_width();
        let hover = self.hover;
        let ty = (STRIP - ROW) / 2.0;
        // back, forward and reload
        let (can_back, can_fwd) = self.can_go();
        let loading = self.tab().loading;
        let doors = [(Hit::Back, can_back, '\u{E72B}'), (Hit::Fwd, can_fwd, '\u{E72A}'), (Hit::Reload, true, if loading { '\u{E711}' } else { '\u{E72C}' })];
        for (n, (hit, on, glyph)) in doors.into_iter().enumerate() {
            self.door_at(Rect::new(PAD + n as f32 * (DOOR + DOOR_GAP), (STRIP - DOOR) / 2.0, DOOR, DOOR), hit, glyph, on);
        }
        // the right end: the spaces, then settings, bookmarks, history and downloads
        let foot = [(Hit::Settings, '\u{E713}'), (Hit::Page("bookmarks"), '\u{E728}'), (Hit::Page("history"), '\u{E81C}'), (Hit::Page("downloads"), '\u{E896}')];
        let feet = foot.len() as f32 * (DOOR + DOOR_GAP);
        for (n, (hit, glyph)) in foot.into_iter().enumerate() {
            self.door_at(Rect::new(w - PAD - feet + n as f32 * (DOOR + DOOR_GAP), (STRIP - DOOR) / 2.0, DOOR, DOOR), hit, glyph, true);
        }
        let dots = (self.spaces.len() + 1) as f32 * (DOOR - 2.0) + 8.0;
        let right = w - PAD - feet - dots;
        self.draw_spaces(right - PAD, dots + PAD, (STRIP - super::spaces::STRIP_H) / 2.0);
        // the tabs
        let x0 = PAD + 3.0 * (DOOR + DOOR_GAP) + 10.0;
        let order = self.visible_tabs();
        let ctrl = self.ctrl_held && p.tab_numbers;
        let paired = self.other_pane();
        let pins: Vec<usize> = order.iter().copied().filter(|&i| self.tabs[i].pinned).collect();
        let rows: Vec<usize> = order.iter().copied().filter(|&i| !self.tabs[i].pinned).collect();
        let room = (right - 12.0 - DOOR - x0 - pins.len() as f32 * (PIN_W + TAB_GAP)).max(0.0);
        let tw = if rows.is_empty() { TAB_W } else { (room / rows.len() as f32 - TAB_GAP).clamp(TAB_MIN, TAB_W) };
        let mut x = x0;
        let num = |i: usize| order.iter().position(|&j| j == i).filter(|n| ctrl && *n < 9).map(|n| n + 1);
        for &i in &pins {
            let mut r = Rect::new(x, ty, PIN_W, ROW);
            self.hits.push((r, Hit::Tab(i)));
            r = design::give(r, self.give_of(Hit::Tab(i)));
            let cur = i == self.cur;
            self.rect(r, if cur { design::tile_live() } else if hover == Hit::Tab(i) { design::hover() } else { design::tile() }, ROW_RADIUS);
            let t = &self.tabs[i];
            let (mark, c) = match num(i) {
                Some(n) => (n.to_string(), s.accent),
                None => (super::shell::letter_of(t), if cur { s.text } else { s.muted }),
            };
            let mw = self.ui_text(&mark, 12.0, 600, UI_FONT, c).1;
            self.label(&mark, r.x + (r.w - mw) / 2.0, r.y + (r.h - 12.0 * 1.33) / 2.0, 12.0, 600, c, r.w, UI_FONT);
            x += PIN_W + TAB_GAP;
        }
        let end = right - 12.0 - DOOR;
        let mut hidden = 0;
        for &i in &rows {
            if x + tw > end + 0.5 {
                hidden += 1;
                continue;
            }
            let full_r = Rect::new(x, ty, tw, ROW);
            x += tw + TAB_GAP;
            self.hits.push((full_r, Hit::Tab(i)));
            let r = design::give(full_r, self.give_of(Hit::Tab(i)));
            let cur = i == self.cur;
            let over = hover == Hit::Tab(i) || hover == Hit::Close(i) || hover == Hit::Mute(i);
            let fa = ((self.motion.grown(self.tabs[i].id) - 0.4) / 0.6).clamp(0.0, 1.0);
            if cur {
                self.rect(r, design::wash(), ROW_RADIUS);
            } else if Some(i) == paired {
                self.rect(r, design::tile_live(), ROW_RADIUS);
            } else if over {
                self.rect(r, design::hover(), ROW_RADIUS);
            }
            let t = &self.tabs[i];
            let (title, letter, full) = (t.label().to_string(), super::shell::letter_of(t), t.full.is_some());
            let titled = tw >= TITLED;
            let sq = if titled { Rect::new(r.x + LEAD, r.y + (r.h - MARK) / 2.0, MARK, MARK) } else { Rect::new(r.x + (r.w - MARK) / 2.0, r.y + (r.h - MARK) / 2.0, MARK, MARK) };
            self.rect(sq, motion::fade(if cur { s.field } else { design::tile_live() }, fa), 4.0);
            let (mark, mark_c) = match num(i) {
                Some(n) => (n.to_string(), s.accent),
                None => (letter, if full { s.accent } else if cur { s.text } else { s.muted }),
            };
            let mw = self.ui_text(&mark, 9.5, 600, UI_FONT, mark_c).1;
            self.label(&mark, sq.x + (MARK - mw) / 2.0, sq.y + (MARK - 9.5 * 1.33) / 2.0, 9.5, 600, motion::fade(mark_c, fa), MARK, UI_FONT);
            if titled {
                let color = if cur || p.contrast { s.text } else if over { design::mix([s.frame[0], s.frame[1], s.frame[2], 255], s.text, 0.7) } else { s.muted };
                let tx = r.x + LEAD + MARK + SPACING;
                self.label(&title, tx, r.y + (r.h - TITLE * 1.33) / 2.0, TITLE, 400, motion::fade(color, fa), r.x + r.w - CLOSE_SLOT - TRAIL - SPACING - tx, UI_FONT);
                if cur || over {
                    let c = Rect::new(r.x + r.w - TRAIL - CLOSE_SLOT - 2.5, r.y + (r.h - 20.0) / 2.0, 20.0, 20.0);
                    if hover == Hit::Close(i) {
                        self.rect(c, design::wash(), 5.0);
                    }
                    self.icon('\u{E711}', c.x + 10.0, c.y + 10.0, 9.0, if hover == Hit::Close(i) { s.text } else { s.muted });
                    self.hits.push((c, Hit::Close(i)));
                }
            }
        }
        // a new tab, and how many did not fit
        let plus = Rect::new(x + 2.0, (STRIP - DOOR) / 2.0, DOOR, DOOR);
        self.door_at(plus, Hit::NewTab, '\u{E710}', true);
        if hidden > 0 {
            let more = format!("+{hidden}");
            self.label(&more, plus.x + DOOR + 4.0, (STRIP - 12.0 * 1.33) / 2.0, 12.0, 500, s.muted, 40.0, UI_FONT);
        }
    }
}
