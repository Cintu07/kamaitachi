//! Two pages side by side. Two tabs make a pair, each in a card of its own with a
//! divider between them that drags. The one with the outline is the one in front: keys,
//! the address field and back and forward go to it, and clicking the other moves the
//! outline there. Going to a tab outside the pair shows that tab alone; going back to
//! either tab of the pair shows both again.
//!
//! Ctrl+Alt+N puts a new tab beside the page you are on, Ctrl+Alt+Left and Right go
//! from one page to the other, and the tab menu pairs any tab with the one in front.
//! Closing either tab gives the other the whole window.

use super::design::{self, CARD_GAP};
use super::*;

pub(super) struct Split {
    pub left: u64,
    pub right: u64,
    /// how much of the room the left page has
    pub part: f32,
}

impl App {
    /// Whether tab `i` is in the pair: Some(false) on the left, Some(true) on the right.
    pub(super) fn pane_of(&self, i: usize) -> Option<bool> {
        let s = self.split.as_ref()?;
        let id = self.tabs.get(i)?.id;
        if id == s.left {
            Some(false)
        } else if id == s.right {
            Some(true)
        } else {
            None
        }
    }

    /// The other tab of the pair, when the tab in front is in one.
    pub(super) fn other_pane(&self) -> Option<usize> {
        let s = self.split.as_ref()?;
        let id = self.tabs.get(self.cur)?.id;
        let o = if id == s.left {
            s.right
        } else if id == s.right {
            s.left
        } else {
            return None;
        };
        self.tabs.iter().position(|t| t.id == o)
    }

    /// Puts tab `i` beside the tab in front.
    pub(super) fn split_with(&mut self, i: usize) {
        if i == self.cur || i >= self.tabs.len() || self.tabs[i].peek {
            return;
        }
        self.split = Some(Split { left: self.tabs[self.cur].id, right: self.tabs[i].id, part: 0.5 });
        self.split_changed();
        self.say("side by side, Ctrl+Alt+Left and Right go between them");
    }

    /// Ctrl+Alt+N: a new tab beside the page in front, with the field open in it.
    pub(super) fn split_new(&mut self) {
        let left = self.tabs[self.cur].id;
        self.open_background(START);
        let id = self.next_id - 1;
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        self.split = Some(Split { left, right: id, part: 0.5 });
        self.cur = i;
        self.split_changed();
        self.focus_addr();
    }

    pub(super) fn unsplit(&mut self) {
        if self.split.take().is_some() {
            self.split_changed();
        }
    }

    fn split_changed(&mut self) {
        self.relayout_due = true;
        self.relayout();
        self.update_title();
        self.update_views();
        self.session_changed();
    }

    /// Moves the outline to the other page.
    pub(super) fn switch_pane(&mut self) -> bool {
        let Some(o) = self.other_pane() else { return false };
        self.pick_tab(o);
        true
    }

    /// The gap between the two pages, where the divider is.
    pub(super) fn divider(&self) -> Option<Rect> {
        let o = self.other_pane()?;
        let (a, b) = (self.page_box(), self.page_box_for(o));
        let (l, r) = if a.x < b.x { (a, b) } else { (b, a) };
        Some(Rect::new(l.x + l.w, l.y, (r.x - l.x - l.w).max(1.0), l.h))
    }

    /// The page beside the one in front, drawn as it would be if it were in front, and
    /// the divider between them. A click there only moves the outline, so whatever
    /// that page asked to be clickable is dropped.
    pub(super) fn draw_other_pane(&mut self) {
        let Some(o) = self.other_pane() else { return };
        let (keep, marks) = (self.cur, self.hits.len());
        let find = self.find.take();
        self.cur = o;
        let due = std::mem::replace(&mut self.relayout_due, true);
        self.relayout();
        self.relayout_due = due;
        let card = self.card_colour();
        self.draw_card(card);
        self.draw_page();
        self.draw_card_edges(false);
        self.cur = keep;
        self.find = find;
        self.hits.truncate(marks);
        if let Some(d) = self.divider() {
            let s = sk();
            let over = self.hover == Hit::Divider || self.dragging_split;
            let grip = Rect::new(d.x + d.w / 2.0 - 2.0, d.y + d.h / 2.0 - 18.0, 4.0, 36.0);
            self.rect(grip, if over { s.muted } else { s.faint }, 2.0);
            self.hits.push((Rect::new(d.x - 3.0, d.y, d.w + 6.0, d.h), Hit::Divider));
        }
    }

    /// The divider follows the mouse while it is held, between a fifth and four fifths.
    pub(super) fn drag_split(&mut self, x: f32) -> bool {
        if !self.dragging_split {
            return false;
        }
        let whole = {
            let (a, b) = (self.page_box(), self.other_pane().map(|o| self.page_box_for(o)).unwrap_or_else(|| self.page_box()));
            let (l, r) = (a.x.min(b.x), (a.x + a.w).max(b.x + b.w));
            Rect::new(l, a.y, r - l, a.h)
        };
        if let Some(s) = self.split.as_mut() {
            s.part = ((x / self.scale - whole.x - CARD_GAP / 2.0) / (whole.w - CARD_GAP)).clamp(0.2, 0.8);
        }
        self.update_views();
        self.render();
        true
    }

    pub(super) fn end_split_drag(&mut self) {
        if std::mem::take(&mut self.dragging_split) {
            unsafe {
                let _ = ReleaseCapture();
            }
            self.split_changed();
            self.render();
        }
    }

    /// The wheel over the page that is not in front scrolls it, without moving the
    /// outline. Returns whether the mouse was there.
    pub(super) fn wheel_other(&mut self, mx: f32, my: f32, d: f32) -> bool {
        let Some(o) = self.other_pane() else { return false };
        if !self.page_box_for(o).contains(mx / self.scale, my / self.scale) || self.tabs[o].full_mode {
            return false;
        }
        let vh = self.view_h();
        let t = &mut self.tabs[o];
        let max = t.dl.as_ref().map_or(0.0, |dl| (dl.height - vh).max(0.0));
        t.target = (t.target - d * 120.0).clamp(0.0, max);
        t.scroll = t.target;
        self.render();
        true
    }

    /// A click on the page that is not in front puts the outline on it first.
    pub(super) fn click_other(&mut self, x: f32, y: f32) {
        if let Some(o) = self.other_pane()
            && self.page_box_for(o).contains(x / self.scale, y / self.scale)
        {
            self.pick_tab(o);
        }
    }

    /// For the session file: the pair as places in the list of tabs, and the left
    /// page's part.
    pub(super) fn split_line(&self) -> Option<String> {
        let s = self.split.as_ref()?;
        let kept: Vec<u64> = self.tabs.iter().filter(|t| !t.peek).map(|t| t.id).collect();
        let l = kept.iter().position(|&id| id == s.left)?;
        let r = kept.iter().position(|&id| id == s.right)?;
        Some(format!("split\t{l}\t{r}\t{:.3}\n", s.part))
    }

    pub(super) fn restore_split(&mut self, line: &str) {
        let f: Vec<&str> = line.split('\t').collect();
        if let [_, l, r, part] = f[..]
            && let (Ok(l), Ok(r)) = (l.parse::<usize>(), r.parse::<usize>())
            && l != r
            && l < self.tabs.len()
            && r < self.tabs.len()
        {
            self.split = Some(Split { left: self.tabs[l].id, right: self.tabs[r].id, part: part.parse().unwrap_or(0.5_f32).clamp(0.2, 0.8) });
        }
    }

    /// The colour of the card under the page in front.
    pub(super) fn card_colour(&self) -> Rgba {
        let t = self.tab();
        let card = if t.url == START || t.full_mode { sk().field } else { t.dl.as_ref().map_or(sk().field, |d| d.bg) };
        if !sk().light && prefs::get().darken && colour::luminance(card) > 0.35 && t.url != START && !t.full_mode { night(card) } else { card }
    }
}

/// The outline of the page in front of a pair: the accent, softened toward the
/// hairline so it reads as a border, not a warning.
pub(super) fn focus_line() -> Rgba {
    let s = sk();
    design::mix(s.hairline, s.accent, 0.7)
}
