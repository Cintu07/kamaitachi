//! Carrying a tab with the mouse. Along the column it goes where the line shows; onto a
//! pinned square it pins there; onto a space's dot it moves to that space; and onto the
//! page it goes side by side with the page that was in front.

use super::design;
use super::*;

pub(super) struct TabDrag {
    pub id: u64,
    /// the tab in front before the press, which a drop onto the page pairs with
    pub was: u64,
    pub from: (f32, f32),
    pub moving: bool,
}

/// Where a carried tab would land.
#[derive(PartialEq, Debug)]
enum Drop {
    /// in the column: before this tab (or at the end of its group), pinned or not
    Column { before: Option<usize>, pinned: bool, line: Rect },
    Space(usize),
    Page,
    Nowhere,
}

impl App {
    /// A press on a tab may become a carry once the mouse moves.
    pub(super) fn press_tab(&mut self, i: usize, x: f32, y: f32) {
        let was = self.tabs.get(self.cur).map_or(0, |t| t.id);
        self.tab_drag = Some(TabDrag { id: self.tabs[i].id, was, from: (x, y), moving: false });
        // the release reaches the window even if the mouse has left it by then
        unsafe {
            windows::Win32::UI::Input::KeyboardAndMouse::SetCapture(self.hwnd);
        }
    }

    /// The mouse moved with a tab held. Returns whether that is a carry, so the move is
    /// not taken as hovering too.
    pub(super) fn carry_tab(&mut self, x: f32, y: f32) -> bool {
        let Some(d) = self.tab_drag.as_mut() else { return false };
        if !d.moving {
            if (x - d.from.0).abs() + (y - d.from.1).abs() < 6.0 * self.scale {
                return false;
            }
            d.moving = true;
        }
        self.render();
        true
    }

    fn drop_at(&self, x: f32, y: f32) -> Drop {
        let Some(d) = &self.tab_drag else { return Drop::Nowhere };
        let (cx, cy) = (x / self.scale, y / self.scale);
        if let Some(Hit::Space(n)) = self.hits.iter().rev().find(|(r, _)| r.contains(cx, cy)).map(|h| h.1) {
            return Drop::Space(n);
        }
        let col = self.column_box();
        if !self.column_out() || !col.contains(cx, cy) {
            return if self.page_box().contains(cx, cy) || self.other_pane().is_some_and(|o| self.page_box_for(o).contains(cx, cy)) { Drop::Page } else { Drop::Nowhere };
        }
        let tabs: Vec<(usize, Rect)> = self.hits.iter().filter_map(|(r, h)| if let Hit::Tab(j) = h { Some((*j, *r)) } else { None }).filter(|(j, _)| self.tabs[*j].id != d.id).collect();
        if self.tabs_on_top() {
            // along the strip: before the first tab whose middle is right of the mouse
            return match tabs.iter().find(|(_, r)| cx < r.x + r.w / 2.0) {
                Some(&(j, r)) => Drop::Column { before: Some(j), pinned: self.tabs[j].pinned, line: Rect::new(r.x - 2.0, r.y, 2.0, r.h) },
                None => {
                    let r = tabs.last().map_or(col, |t| t.1);
                    Drop::Column { before: None, pinned: false, line: Rect::new(r.x + r.w + 1.0, r.y, 2.0, r.h) }
                }
            };
        }
        // onto a pinned square: pinned, before it
        if let Some(&(j, r)) = tabs.iter().find(|(j, r)| self.tabs[*j].pinned && r.contains(cx, cy)) {
            return Drop::Column { before: Some(j), pinned: true, line: Rect::new(r.x - 3.0, r.y, 2.0, r.h) };
        }
        let rows: Vec<&(usize, Rect)> = tabs.iter().filter(|(j, _)| !self.tabs[*j].pinned).collect();
        let first_row = rows.first().map_or(col.y + col.h, |(_, r)| r.y);
        let pins_end = tabs.iter().filter(|(j, _)| self.tabs[*j].pinned).map(|(_, r)| r.y + r.h).fold(0.0, f32::max);
        if pins_end > 0.0 && cy < first_row.min(pins_end + 4.0) {
            // past the last square: pinned, at the end
            let last = tabs.iter().filter(|(j, _)| self.tabs[*j].pinned).map(|(_, r)| *r).next_back().unwrap_or(col);
            return Drop::Column { before: None, pinned: true, line: Rect::new(last.x + last.w + 1.0, last.y, 2.0, last.h) };
        }
        match rows.iter().find(|(_, r)| cy < r.y + r.h / 2.0) {
            Some(&&(j, r)) => Drop::Column { before: Some(j), pinned: false, line: Rect::new(r.x, r.y - 2.0, r.w, 2.0) },
            None => {
                let r = rows.last().map_or(Rect::new(col.x + design::PAD, first_row, col.w - 2.0 * design::PAD, 0.0), |(_, r)| *r);
                Drop::Column { before: None, pinned: false, line: Rect::new(r.x, r.y + r.h + 1.0, r.w, 2.0) }
            }
        }
    }

    /// While a tab is carried: where it would land, and its name beside the mouse.
    pub(super) fn draw_tab_drag(&mut self) {
        let Some(d) = &self.tab_drag else { return };
        if !d.moving {
            return;
        }
        let id = d.id;
        let s = sk();
        let (mx, my) = self.mouse;
        match self.drop_at(mx, my) {
            Drop::Column { line, .. } => self.rect(line, s.accent, 1.0),
            Drop::Page => {
                // the side the tab would take, tinted
                let b = self.page_box();
                let half = Rect::new(b.x + b.w / 2.0 + 4.0, b.y + 8.0, b.w / 2.0 - 12.0, b.h - 16.0);
                let a = s.accent;
                self.over_page(half, 9.0);
                self.rect(half, [a[0], a[1], a[2], 34], 9.0);
                self.outline(half, 9.0, [a[0], a[1], a[2], 140]);
                let words = "Side by side";
                let w = self.ui_text(words, 13.0, 500, UI_FONT, s.text).1;
                self.label(words, half.x + (half.w - w) / 2.0, half.y + half.h / 2.0 - 9.0, 13.0, 500, s.ink, w + 4.0, UI_FONT);
            }
            Drop::Space(_) | Drop::Nowhere => {}
        }
        let Some(t) = self.tabs.iter().find(|t| t.id == id) else { return };
        let title = t.label().to_string();
        let (x, y) = (mx / self.scale + 12.0, my / self.scale + 10.0);
        let tw = self.ui_text(&title, 12.5, 400, UI_FONT, s.text).1.min(220.0);
        let r = Rect::new(x, y, tw + 22.0, 28.0);
        self.panel(r, 9.0, &design::LIST_SHADOW, 1.0);
        self.label(&title, r.x + 11.0, r.y + (28.0 - 12.5 * 1.33) / 2.0, 12.5, 400, s.text, tw, UI_FONT);
    }

    /// The mouse went up. Returns whether a carried tab landed somewhere.
    pub(super) fn drop_tab(&mut self, x: f32, y: f32) -> bool {
        let at = self.drop_at(x, y);
        let Some(d) = self.tab_drag.take() else { return false };
        unsafe {
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
        }
        if !d.moving {
            return false;
        }
        let Some(i) = self.tabs.iter().position(|t| t.id == d.id) else { return true };
        match at {
            Drop::Column { before, pinned, .. } => {
                // dropped among a group's tabs, it joins the group; elsewhere it leaves
                let group = before.and_then(|j| self.tabs[j].group).filter(|_| !pinned);
                let before = before.map(|j| self.tabs[j].id);
                self.move_tab(i, before, pinned);
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == d.id) {
                    t.group = group;
                }
                self.tidy_groups();
            }
            Drop::Space(n) => self.move_to_space(i, n),
            Drop::Page => {
                if let Some(w) = self.tabs.iter().position(|t| t.id == d.was).filter(|&w| w != i) {
                    self.pick_tab(w);
                    let i = self.tabs.iter().position(|t| t.id == d.id).unwrap_or(i);
                    self.split_with(i);
                }
            }
            Drop::Nowhere => {}
        }
        self.render();
        true
    }

    /// Puts tab `i` before the tab with id `before`, or at the end of its group, pinned or
    /// not. Pinned tabs stay at the front of the list.
    pub(super) fn move_tab(&mut self, i: usize, before: Option<u64>, pinned: bool) {
        let cur_id = self.tabs[self.cur].id;
        let mut t = self.tabs.remove(i);
        t.pinned = pinned;
        let pins = self.tabs.iter().take_while(|t| t.pinned).count();
        let at = match before.and_then(|b| self.tabs.iter().position(|t| t.id == b)) {
            Some(j) => j,
            None if pinned => pins,
            None => self.tabs.len(),
        };
        let at = if pinned { at.min(pins) } else { at.max(pins) };
        self.tabs.insert(at, t);
        self.cur = self.tabs.iter().position(|t| t.id == cur_id).unwrap_or(0);
        self.session_changed();
    }
}
