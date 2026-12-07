//! The window around the pages, laid out the quiet way: a column of tabs on white
//! marble, the page as a card with rounded corners beside it, and an address field that
//! comes up over the page when you want to go somewhere (Ctrl+L, Ctrl+T or Ctrl+K).
//!
//! Every size here is css px; the painter wants device px, so they are multiplied by
//! the window's scale at the last moment.

use super::brush::Pencil;
use super::design::{self, *};
use super::prefs::{self, Side};
use super::spaces;
use super::*;

/// One line under the address field.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Suggest {
    /// go to what was typed: an address, or a search for the words
    Go(String),
    /// an open tab whose name or address matches
    Tab(usize),
    /// a bookmark (true) or a place from history: its address and title
    Place(String, String, bool),
}

/// How wide the column is, in css px.
fn col_width() -> f32 {
    let p = prefs::get();
    if p.icons { 56.0 } else { p.column }
}

impl App {
    // ---- where things are ----

    /// How much room the column takes from the page: none when it is put away, or when
    /// it only slides out at the edge.
    pub(super) fn column_w(&self) -> f32 {
        if self.column_hidden || prefs::get().autohide || self.tabs_on_top() { 0.0 } else { col_width() }
    }

    /// Whether the column is drawn: always, unless it hides at the edge and the mouse
    /// has not brought it out.
    pub(super) fn column_out(&self) -> bool {
        !self.column_hidden && (!prefs::get().autohide || self.col_peek || self.tabs_on_top())
    }

    /// The column slides out when the mouse reaches its edge of the window, and goes
    /// away when the mouse leaves it. Returns whether that changed.
    pub(super) fn edge_reveal(&mut self, x: f32) -> bool {
        let p = prefs::get();
        if !p.autohide || self.column_hidden || p.side == Side::Top {
            return false;
        }
        let (cx, w) = (x / self.scale, self.w as f32 / self.scale);
        let edge = if p.side == Side::Left { cx < 6.0 } else { cx > w - 6.0 };
        let inside = self.column_box().contains(cx, 10.0);
        let out = if self.col_peek { inside } else { edge };
        let changed = out != self.col_peek;
        self.col_peek = out;
        changed
    }

    /// The tab column, in window css px.
    pub(super) fn column_box(&self) -> Rect {
        let (w, h) = (self.w as f32 / self.scale, self.h as f32 / self.scale);
        let cw = if self.column_hidden { 0.0 } else { col_width() };
        match prefs::get().side {
            Side::Left => Rect::new(0.0, 0.0, cw, h),
            Side::Right => Rect::new(w - cw, 0.0, cw, h),
            Side::Top => Rect::new(0.0, 0.0, w, if self.column_hidden { 0.0 } else { STRIP }),
        }
    }

    /// Where the page in front goes, in window css px.
    pub(super) fn page_box(&self) -> Rect {
        self.page_box_for(self.cur)
    }

    /// Where tab `i`'s page goes when it is shown: the whole card, or its side of a pair.
    pub(super) fn page_box_for(&self, i: usize) -> Rect {
        let p = prefs::get();
        let (w, h) = (self.w as f32 / self.scale, self.h as f32 / self.scale);
        let g = if p.card { CARD_GAP } else { 0.0 };
        let cw = self.column_w();
        let x = if p.side == Side::Left && cw > 0.0 { cw } else { g };
        let right = if p.side == Side::Right && cw > 0.0 { w - cw } else { w - g };
        let top = if p.side == Side::Top && !self.column_hidden { STRIP } else { g.max(self.band()) };
        let top = self.bar_box().map_or(top, |bar| bar.y + bar.h);
        let b = Rect::new(x, top, (right - x).max(1.0), (h - top - g).max(1.0));
        if let (Some(right), Some(s)) = (self.pane_of(i), self.split.as_ref()) {
            let lw = ((b.w - CARD_GAP) * s.part).round();
            return if right { Rect::new(b.x + lw + CARD_GAP, b.y, b.w - CARD_GAP - lw, b.h) } else { Rect::new(b.x, b.y, lw, b.h) };
        }
        if self.tabs.get(i).is_some_and(|t| t.peek) {
            // a peek is a card inside the page's card, with room above it for its buttons
            let rise = (1.0 - motion::part(self.motion.peek, motion::PANEL_MS * 1.4)) * 24.0;
            let (mx, top) = ((b.w * 0.06).max(24.0), 52.0 + rise);
            return Rect::new(b.x + mx, b.y + top, (b.w - 2.0 * mx).max(1.0), (b.h - 52.0 - 24.0).max(1.0));
        }
        b
    }

    /// The page's top-left corner in device px.
    pub(super) fn page_origin(&self) -> (f32, f32) {
        let b = self.page_box();
        (b.x * self.scale, b.y * self.scale)
    }

    pub(super) fn in_page(&self, x: f32, y: f32) -> bool {
        let b = self.page_box();
        b.contains(x / self.scale, y / self.scale)
    }

    /// A point in the window (device px) as a point on the page (css px of the page).
    pub(super) fn to_page(&self, x: f32, y: f32) -> (f32, f32) {
        let (ox, oy) = self.page_origin();
        let k = self.k();
        ((x - ox) / k, (y - oy) / k + self.tab().scroll)
    }

    fn row_h(&self) -> f32 {
        if prefs::get().roomy { ROW_ROOMY } else { ROW }
    }

    // ---- the card ----

    /// The card's face, before the page is drawn on it. Square: the corners are rounded
    /// afterwards, over whatever the page drew there.
    pub(super) fn draw_card(&mut self, bg: Rgba) {
        let b = self.page_box();
        if prefs::get().card {
            self.card_shadow(b);
        }
        self.rect(b, bg, 0.0);
    }

    /// Rounds the card's corners and edges it with a hairline. Only the four corners are
    /// curves, and each is drawn clipped to its own square: a ring as large as the card
    /// would make the painter visit every pixel inside it.
    pub(super) fn draw_card_edges(&mut self, focused: bool) {
        if !prefs::get().card && self.split.is_none() {
            return;
        }
        let (b, k, s) = (self.page_box(), self.scale, sk());
        let edge = if focused { super::split::focus_line() } else { s.hairline };
        let r = CARD_RADIUS;
        let (x0, y0, x1, y1) = (b.x * k, b.y * k, (b.x + b.w) * k, (b.y + b.h) * k);
        let rk = r * k;
        let corners = [[x0, y0, x0 + rk, y0 + rk], [x1 - rk, y0, x1, y0 + rk], [x0, y1 - rk, x0 + rk, y1], [x1 - rk, y1 - rk, x1, y1]];
        self.gpu.round_corners(x0, y0, x1 - x0, y1 - y0, rk, self.frame_colour());
        for clip in corners {
            self.gpu.ring(x0, y0, x1 - x0, y1 - y0, 1.0, edge, rk, clip);
        }
        let line = edge;
        self.gpu.rect(x0 + rk, y0, x1 - x0 - 2.0 * rk, 1.0, line, 0.0, gpu::NO_CLIP);
        self.gpu.rect(x0 + rk, y1 - 1.0, x1 - x0 - 2.0 * rk, 1.0, line, 0.0, gpu::NO_CLIP);
        self.gpu.rect(x0, y0 + rk, 1.0, y1 - y0 - 2.0 * rk, line, 0.0, gpu::NO_CLIP);
        self.gpu.rect(x1 - 1.0, y0 + rk, 1.0, y1 - y0 - 2.0 * rk, line, 0.0, gpu::NO_CLIP);
        if focused {
            // a second line just outside, in the gap: a Chromium page covers its own edge,
            // and the page in front of a pair has to show which it is all the same
            let (o, w) = (2.0 * k, 2.0 * k);
            let (x0, y0, x1, y1, rk) = (x0 - o, y0 - o, x1 + o, y1 + o, rk + o);
            for clip in [[x0, y0, x0 + rk, y0 + rk], [x1 - rk, y0, x1, y0 + rk], [x0, y1 - rk, x0 + rk, y1], [x1 - rk, y1 - rk, x1, y1]] {
                self.gpu.ring(x0, y0, x1 - x0, y1 - y0, w, edge, rk, clip);
            }
            self.gpu.rect(x0 + rk, y0, x1 - x0 - 2.0 * rk, w, edge, 0.0, gpu::NO_CLIP);
            self.gpu.rect(x0 + rk, y1 - w, x1 - x0 - 2.0 * rk, w, edge, 0.0, gpu::NO_CLIP);
            self.gpu.rect(x0, y0 + rk, w, y1 - y0 - 2.0 * rk, edge, 0.0, gpu::NO_CLIP);
            self.gpu.rect(x1 - w, y0 + rk, w, y1 - y0 - 2.0 * rk, edge, 0.0, gpu::NO_CLIP);
        }
    }

    /// A thin line along the card's top while the page loads.
    pub(super) fn draw_loading(&mut self) {
        let t = self.tab();
        if !t.loading || !prefs::get().loading_line {
            return;
        }
        let part = if t.dl.is_some() || t.full.is_some() { 0.72 } else { 0.3 };
        let b = self.page_box();
        let r = if prefs::get().card { CARD_RADIUS } else { 0.0 };
        self.rect(Rect::new(b.x + r, b.y, (b.w - 2.0 * r) * part, 2.0), sk().accent, 1.0);
    }

    // ---- the column ----

    /// How far down its page a tab has been read, 0 to 1, if it is long enough to say.
    fn read_part(&self, i: usize) -> Option<f32> {
        let t = &self.tabs[i];
        let dl = t.dl.as_ref()?;
        let vh = self.view_h();
        (dl.height > vh * 1.5).then(|| ((t.scroll + vh) / dl.height).clamp(0.0, 1.0))
    }

    /// The letter a tab shows in its square: the first of its site's name.
    fn letter(t: &Tab) -> String {
        letter_of(t)
    }
}

/// The letter a tab shows in its square: the first of its site's name.
pub(super) fn letter_of(t: &Tab) -> String {
    if t.url == START || t.url.is_empty() {
        return "·".into();
    }
    // the browser's own pages go by their title: S for Settings, H for History
    if t.url.starts_with("https://kamaitachi.local/") {
        return t.title.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "·".into());
    }
    let host = host_of(&t.url);
    let name = host.trim_start_matches("www.");
    name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "·".into())
}

impl App {
    pub(super) fn draw_column(&mut self) {
        if self.tabs_on_top() {
            return self.draw_strip();
        }
        if !self.column_out() {
            return;
        }
        let (p, s, col) = (prefs::get(), sk(), self.column_box());
        let (x0, w, h) = (col.x, col.w, col.h);
        let hover = self.hover;
        // the frame with no glass in it, for working out ink part of the way to the text
        let f = self.frame_colour();
        let ground = [f[0], f[1], f[2], 255];
        if p.autohide {
            // out over the page: solid, with a shadow on its open side
            let edge = if p.side == Side::Left { col.x + col.w } else { col.x - 8.0 };
            for n in 0..8 {
                let a = 22 - n as u8 * 3;
                self.rect(Rect::new(edge + if p.side == Side::Left { n as f32 } else { 7.0 - n as f32 }, 0.0, 1.0, h), [0, 0, 0, a], 0.0);
            }
            self.over_page(col, 0.0);
            self.rect(col, ground, 0.0);
        }
        if p.veins && s.frame[3] == 255 {
            self.draw_veins(col);
        }
        if p.side == Side::Right || !p.card {
            let edge = if p.side == Side::Left { x0 + w - 1.0 } else { x0 };
            self.rect(Rect::new(edge, 0.0, 1.0, h), s.hairline, 0.0);
        }
        if p.icons {
            return self.draw_icons(col);
        }
        // back, forward and reload, in the band at the top, and the address under them,
        // unless the bar above the page has them
        if !p.bar {
            self.draw_doors(x0 + PAD, (STRIP - DOOR) / 2.0);
        }
        let mut y = STRIP;
        if p.address && !p.bar {
            self.draw_address_pill(Rect::new(x0 + PAD, y, w - 2.0 * PAD, 32.0));
            y += 32.0 + 12.0;
        }
        // the tabs, then a row for a new one
        let rh = self.row_h();
        let stride = rh + ROW_GAP;
        let size = if p.roomy { TITLE_ROOMY } else { TITLE };
        // what plays out of sight gets a line each above the spaces, newest last
        let playing: Vec<usize> = (0..self.tabs.len()).filter(|&i| self.tabs[i].playing && !self.tabs[i].muted && i != self.cur && Some(i) != self.other_pane()).take(3).collect();
        let bottom = h - 46.0 - spaces::STRIP_H - playing.len() as f32 * (ROW + ROW_GAP);
        let ctrl = self.ctrl_held && p.tab_numbers;
        let paired = self.other_pane();
        // Ctrl+1 to 9 count the tabs of this space as the column shows them
        let order = self.visible_tabs();
        let num = |i: usize| order.iter().position(|&j| j == i).filter(|n| ctrl && *n < 9).map(|n| n + 1);
        let pins: Vec<usize> = (0..self.tabs.len()).filter(|&i| self.tabs[i].pinned && self.shown(i)).collect();
        let rows: Vec<usize> = (0..self.tabs.len()).filter(|&i| !self.tabs[i].pinned && self.shown(i)).collect();
        // pinned tabs: tiles across the top, as many to a line as fit at 44 wide, at most four
        let mut top = y;
        if !pins.is_empty() {
            let room = w - 2.0 * PAD;
            let per = (((room + TILE_GAP) / (44.0 + TILE_GAP)).floor() as usize).clamp(1, 4).min(pins.len().max(1));
            let tw = (room - TILE_GAP * (per - 1) as f32) / per as f32;
            for (n, &i) in pins.iter().enumerate() {
                let mut r = Rect::new(x0 + PAD + (n % per) as f32 * (tw + TILE_GAP), top + (n / per) as f32 * (TILE + TILE_GAP), tw, TILE);
                self.hits.push((r, Hit::Tab(i)));
                r = design::give(r, self.give_of(Hit::Tab(i)));
                let cur = i == self.cur;
                self.rect(r, if cur { design::tile_live() } else { design::tile() }, ROW_RADIUS);
                if hover == Hit::Tab(i) && !cur {
                    self.rect(r, design::hover(), ROW_RADIUS);
                }
                let t = &self.tabs[i];
                let full = t.full.is_some();
                let (mark, c) = if let Some(nn) = num(i) { (nn.to_string(), s.accent) } else { (Self::letter(t), if full { s.accent } else if cur { s.text } else { s.muted }) };
                let mw = self.ui_text(&mark, 13.0, 600, UI_FONT, c).1;
                self.label(&mark, r.x + (r.w - mw) / 2.0, r.y + (r.h - 13.0 * 1.33) / 2.0, 13.0, 600, c, r.w, UI_FONT);
            }
            top += pins.len().div_ceil(per) as f32 * (TILE + TILE_GAP) + 4.0;
        }
        let n = rows.len();
        let fits = ((bottom - top) / stride).floor().max(1.0) as usize;
        self.col_scroll = self.col_scroll.min(n.saturating_sub(fits.saturating_sub(1)));
        // rows stack by their height, which springs open for a tab just opened; a tab
        // just closed leaves a ghost that folds away where it was
        let mut ry = top;
        let ghosts: Vec<(String, String, u64, f32)> = self.motion.ghosts.iter().map(|g| (g.title.clone(), g.letter.clone(), g.after, motion::Motion::left(g.at))).collect();
        let draw_ghosts = |app: &mut App, after: u64, ry: &mut f32| {
            for (title, letter, _, left) in ghosts.iter().filter(|g| g.2 == after) {
                let hh = stride * left;
                if *ry + hh > bottom {
                    continue;
                }
                if *left > 0.35 {
                    let a = (*left - 0.35) / 0.65;
                    let r = Rect::new(x0 + PAD, *ry, w - 2.0 * PAD, (hh - ROW_GAP).max(0.0));
                    app.label(letter, r.x + LEAD + 3.5, r.y + (r.h - 9.5 * 1.33) / 2.0, 9.5, 600, motion::fade(s.muted, a), MARK, UI_FONT);
                    let tx = r.x + LEAD + MARK + SPACING;
                    app.label(title, tx, r.y + (r.h - size * 1.33) / 2.0, size, 400, motion::fade(s.muted, a), r.w - (tx - r.x) - CLOSE_SLOT - TRAIL - SPACING, UI_FONT);
                }
                *ry += hh;
            }
        };
        if self.col_scroll == 0 {
            draw_ghosts(self, 0, &mut ry);
        }
        let mut last_group = None;
        for &i in rows.iter().skip(self.col_scroll) {
            let group = self.tabs[i].group;
            if group != last_group {
                last_group = group;
                if let Some(g) = group {
                    if ry + stride > bottom {
                        break;
                    }
                    self.draw_group_heading(g, Rect::new(x0 + PAD, ry, w - 2.0 * PAD, rh));
                    ry += stride;
                }
            }
            if self.folded(i) {
                continue;
            }
            let grown = self.motion.grown(self.tabs[i].id);
            let row_s = stride * grown.min(1.0);
            if ry + row_s > bottom {
                break;
            }
            let id = self.tabs[i].id;
            let full_r = Rect::new(x0 + PAD, ry, w - 2.0 * PAD, (row_s - ROW_GAP).max(0.0));
            ry += row_s;
            self.hits.push((full_r, Hit::Tab(i)));
            let give = self.give_of(Hit::Tab(i));
            let r = design::give(full_r, give);
            if let Some(g) = group {
                // a group's tabs carry its colour down their left edge
                let c = self.group_colour(g);
                self.rect(Rect::new(r.x + 2.0, r.y + 6.0, 2.0, (r.h - 12.0).max(0.0)), c, 1.0);
            }
            // what fades in with the row as it opens
            let fa = ((grown - 0.4) / 0.6).clamp(0.0, 1.0);
            let cur = i == self.cur;
            let over = hover == Hit::Tab(i) || hover == Hit::Close(i) || hover == Hit::Mute(i);
            if cur {
                self.rect(r, motion::fade(design::wash(), grown.min(1.0)), ROW_RADIUS);
            } else if Some(i) == paired {
                self.rect(r, design::tile_live(), ROW_RADIUS);
            } else if over {
                self.rect(r, design::hover(), ROW_RADIUS);
            }
            if p.read_fill
                && cur
                && let Some(part) = self.read_part(i).filter(|f| r.w * f >= 2.0 * ROW_RADIUS)
            {
                // the tab you are on fills as far down its page as you have read; on the
                // others it read as a second tab picked
                self.rect(Rect::new(r.x, r.y, r.w * part, r.h), design::tile(), ROW_RADIUS);
            }
            if fa > 0.0 {
                let t = &self.tabs[i];
                let (asleep, full, muted) = (t.asleep || (t.page.is_none() && t.dl.is_none() && !t.full_mode && t.url != START), t.full.is_some(), t.muted);
                let title = t.label().to_string();
                let letter = Self::letter(t);
                let sq = Rect::new(r.x + LEAD, r.y + (r.h - MARK) / 2.0, MARK, MARK);
                self.rect(sq, motion::fade(if cur { s.field } else { design::tile_live() }, fa), 4.0);
                let (mark, mark_c) = if let Some(nn) = num(i) { (nn.to_string(), s.accent) } else { (letter, if full { s.accent } else if cur { s.text } else { s.muted }) };
                let mw = self.ui_text(&mark, 9.5, 600, UI_FONT, mark_c).1;
                self.label(&mark, sq.x + (MARK - mw) / 2.0, sq.y + (MARK - 9.5 * 1.33) / 2.0, 9.5, 600, motion::fade(mark_c, fa), MARK, UI_FONT);
                // the ink: full on the tab you are on, most of the way under the pointer,
                // grey otherwise, and fainter for a tab whose page is asleep
                let dim = asleep && p.dim_sleeping && !cur;
                let color = if cur || p.contrast {
                    s.text
                } else if over {
                    design::mix(ground, s.text, 0.7)
                } else if dim {
                    s.faint
                } else {
                    s.muted
                };
                let tx = r.x + LEAD + MARK + SPACING;
                let sound = muted || self.tabs[i].playing;
                let end = CLOSE_SLOT + TRAIL + SPACING + if sound { 18.0 } else { 0.0 };
                self.label(&title, tx, r.y + (r.h - size * give * 1.33) / 2.0, size * give, 400, motion::fade(color, fa), r.x + r.w - end - tx, UI_FONT);
                if sound {
                    let m = Rect::new(r.x + r.w - end + SPACING - 2.0, r.y + (r.h - 18.0) / 2.0, 18.0, 18.0);
                    self.icon(if muted { '\u{E74F}' } else { '\u{E767}' }, m.x + 9.0, m.y + 9.0, 10.5, if hover == Hit::Mute(i) { s.text } else { s.muted });
                    self.hits.push((m, Hit::Mute(i)));
                }
            }
            if (cur || over) && fa >= 1.0 {
                let c = Rect::new(r.x + r.w - TRAIL - CLOSE_SLOT - 2.5, r.y + (r.h - 20.0) / 2.0, 20.0, 20.0);
                if hover == Hit::Close(i) {
                    self.rect(c, design::wash(), 5.0);
                }
                self.icon('\u{E711}', c.x + 10.0, c.y + 10.0, 9.0, if hover == Hit::Close(i) { s.text } else { s.muted });
                self.hits.push((c, Hit::Close(i)));
            }
            draw_ghosts(self, id, &mut ry);
        }
        if ry < bottom + stride {
            let full_r = Rect::new(x0 + PAD, ry.min(bottom), w - 2.0 * PAD, rh);
            self.hits.push((full_r, Hit::NewTab));
            let give = self.give_of(Hit::NewTab);
            let r = design::give(full_r, give);
            let over = hover == Hit::NewTab;
            if over {
                self.rect(r, design::hover(), ROW_RADIUS);
            }
            let c = if over { design::mix(ground, s.text, 0.7) } else { s.muted };
            self.icon('\u{E710}', r.x + LEAD + MARK / 2.0, r.y + r.h / 2.0, 10.0, c);
            let tx = r.x + LEAD + MARK + SPACING;
            self.label("New tab", tx, r.y + (r.h - size * give * 1.33) / 2.0, size * give, 400, c, r.w - (tx - r.x), UI_FONT);
        }
        // the foot: the spaces, then settings, bookmarks, history and downloads, and what
        // this all costs
        let fy = h - 39.0;
        self.draw_spaces(x0, w, fy - spaces::STRIP_H - 2.0);
        for (n, &i) in playing.iter().enumerate() {
            let r = Rect::new(x0 + PAD, fy - spaces::STRIP_H - 2.0 - (playing.len() - n) as f32 * (ROW + ROW_GAP), w - 2.0 * PAD, ROW);
            self.hits.push((r, Hit::Playing(i)));
            let over = hover == Hit::Playing(i) || hover == Hit::Mute(i);
            self.rect(r, if over { design::wash() } else { design::tile() }, ROW_RADIUS);
            let a = s.accent;
            self.icon('\u{E767}', r.x + LEAD + MARK / 2.0, r.y + r.h / 2.0, 11.0, a);
            let title = self.tabs[i].label().to_string();
            let tx = r.x + LEAD + MARK + SPACING;
            self.label(&title, tx, r.y + (r.h - 12.0 * 1.33) / 2.0, 12.0, 400, s.text, r.w - (tx - r.x) - 30.0, UI_FONT);
            let m = Rect::new(r.x + r.w - 26.0, r.y + (r.h - 20.0) / 2.0, 20.0, 20.0);
            if hover == Hit::Mute(i) {
                self.rect(m, design::wash(), 5.0);
            }
            self.icon('\u{E74F}', m.x + 10.0, m.y + 10.0, 10.0, if hover == Hit::Mute(i) { s.text } else { s.muted });
            self.hits.push((m, Hit::Mute(i)));
        }
        let foot = [(Hit::Settings, '\u{E713}'), (Hit::Page("bookmarks"), '\u{E728}'), (Hit::Page("history"), '\u{E81C}'), (Hit::Page("downloads"), '\u{E896}')];
        for (n, (hit, glyph)) in foot.into_iter().enumerate() {
            let r = Rect::new(x0 + PAD + n as f32 * (DOOR + DOOR_GAP), fy, DOOR, DOOR);
            self.door(r, hit, glyph, true);
        }
        let mut cost = format!("{:.1} MB", private_mb() + self.full_mb);
        if self.tab().blocked > 0 {
            cost.push_str(&format!("  ·  {} blocked", self.tab().blocked));
        }
        let fx = x0 + PAD + 4.0 * (DOOR + DOOR_GAP) + 4.0;
        self.label(&cost, fx, fy + (DOOR - 12.0 * 1.33) / 2.0, 12.0, 400, s.muted, x0 + w - PAD - fx, UI_FONT);
    }

    /// The address of the page in front: its site, the star, and the engine it runs in.
    pub(super) fn draw_address_pill(&mut self, r: Rect) {
        let (s, hover) = (sk(), self.hover);
        let over = hover == Hit::Addr && !self.addr_focused;
        self.rect(r, if over { design::wash() } else { design::hover() }, ROW_RADIUS);
        if !self.addr_focused {
            self.hits.push((r, Hit::Addr));
        }
        let url = self.tab().url.clone();
        let full = self.tab().full_mode;
        // lite or full: the engine this page runs in, and a click moves it
        let chip = if full { "full" } else { "lite" };
        let cw = self.ui_text(chip, 11.0, 600, UI_FONT, s.muted).1 + 14.0;
        let ours = url.starts_with("https://kamaitachi.local/");
        let on_page = url != START && !url.is_empty();
        let room = r.w - 22.0 - if on_page && !ours { cw + 30.0 } else { 0.0 };
        let ty = r.y + (r.h - 13.0 * 1.33) / 2.0;
        if ours {
            let title = self.tab().title.clone();
            self.label(&title, r.x + 11.0, ty, 13.0, 500, s.text, room, UI_FONT);
        } else if on_page {
            let rest = url.trim_start_matches("https://");
            let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            let host = host.trim_start_matches("www.").to_string();
            let path = if path == "/" { String::new() } else { path.to_string() };
            let hw = self.label(&host, r.x + 11.0, ty, 13.0, 500, s.text, room, UI_FONT);
            self.label(&path, r.x + 11.0 + hw, ty, 13.0, 400, s.muted, (room - hw).max(0.0), UI_FONT);
            let marked = places::marked(&url);
            let star = Rect::new(r.x + r.w - cw - 30.0, r.y + 6.0, 20.0, 20.0);
            if marked || hover == Hit::Addr || hover == Hit::Star {
                let c = if marked { s.gold } else if hover == Hit::Star { s.text } else { s.faint };
                self.icon(if marked { '\u{E735}' } else { '\u{E734}' }, star.x + 10.0, star.y + 10.0, 11.0, c);
            }
            self.hits.push((star, Hit::Star));
            let c = Rect::new(r.x + r.w - cw - 6.0, r.y + 6.0, cw, 20.0);
            self.rect(c, if hover == Hit::Engine { design::wash() } else { design::tile() }, 6.0);
            self.label(chip, c.x + 7.0, c.y + 3.0, 11.0, 600, if full { s.accent } else { s.muted }, cw, UI_FONT);
            self.hits.push((c, Hit::Engine));
        } else {
            self.icon('\u{E721}', r.x + 18.0, r.y + 16.0, 11.0, s.faint);
            self.label("Search or type an address", r.x + 31.0, ty, 13.0, 400, s.faint, room - 20.0, UI_FONT);
        }
    }

    /// One of the small square buttons in the column: its shade under the pointer, a
    /// little give under a press, and its glyph, grey when there is nothing to do.
    pub(super) fn door_at(&mut self, r: Rect, hit: Hit, glyph: char, on: bool) {
        self.door(r, hit, glyph, on);
    }

    fn door(&mut self, r: Rect, hit: Hit, glyph: char, on: bool) {
        let s = sk();
        self.hits.push((r, hit));
        let r = design::give(r, self.give_of(hit));
        let over = self.hover == hit && on;
        if over {
            self.rect(r, design::hover(), DOOR_RADIUS);
        }
        let c = if !on { s.faint } else if over { s.text } else { s.muted };
        self.icon(glyph, r.x + r.w / 2.0, r.y + r.h / 2.0, 12.5, c);
    }

    pub(super) fn can_go(&self) -> (bool, bool) {
        if self.tabs.is_empty() {
            return (false, false);
        }
        let t = self.tab();
        match &t.full {
            Some(f) if t.full_mode => full::can(&f.wv),
            _ => (!t.back.is_empty(), !t.fwd.is_empty()),
        }
    }

    /// Faint veins through the marble of the column, drawn as soft lines.
    fn draw_veins(&mut self, col: Rect) {
        let s = sk();
        let a = if s.light { 0.16 } else { 0.22 };
        let Some(mut c) = self.gpu.canvas(self.scale) else { return };
        c.clip(col.x, col.y, col.w, col.h);
        for v in 0..2u32 {
            let start = col.x - 20.0 + v as f32 * col.w * 0.6;
            let pts: Vec<(f32, f32)> = (0..9)
                .map(|i| {
                    let t = i as f32 / 8.0;
                    let y = col.y + t * col.h;
                    let x = start + t * col.w * 0.55 + (t * 6.3 + v as f32 * 1.7).sin() * 14.0;
                    (x, y)
                })
                .collect();
            c.pencil(&pts, Pencil { width: 0.7 + v as f32 * 0.2, color: s.faint, alpha: a, wobble: 0.9 }, 300 + v);
        }
    }

    // ---- the new tab ----

    pub(super) fn draw_start(&mut self) {
        let (b, s) = (self.page_box(), sk());
        let home = prefs::get().home;
        if home > 0 {
            // a band every two device px: one fill of the card in all, and nothing kept
            let k = self.scale;
            let (top, rows) = ((b.y * k).round(), (b.h * k).ceil());
            let mut y = 0.0;
            while y < rows {
                let c = colour::sky(home - 1, y / rows, s.light);
                self.gpu.rect(b.x * k, top + y, b.w * k, 2.0_f32.min(rows - y), c, 0.0, gpu::NO_CLIP);
                y += 2.0;
            }
        } else if let Some(img) = self.wallpaper() {
            let (iw, ih) = img_size(&img);
            let k = self.scale;
            let fit = (b.w * k / iw as f32).max(b.h * k / ih as f32);
            let (dw, dh) = (iw as f32 * fit, ih as f32 * fit);
            let r = if prefs::get().card { CARD_RADIUS * k } else { 0.0 };
            self.gpu.draw_image(&img, b.x * k + (b.w * k - dw) / 2.0, b.y * k + (b.h * k - dh) / 2.0, dw, dh, 1.0, r, [b.x * k, b.y * k, (b.x + b.w) * k, (b.y + b.h) * k]);
        }
        let mid = b.x + b.w / 2.0;
        // a greeting for the time of day, in the book face
        let r = self.field_box(0);
        let hour = ((crate::sys::now_unix() as i64 + places::local_offset()).rem_euclid(86_400) / 3600) as u32;
        let hello = match hour {
            5..=11 => "Good morning",
            12..=16 => "Good afternoon",
            17..=21 => "Good evening",
            _ => "Up late",
        };
        let size = (b.h * 0.042).clamp(26.0, 36.0);
        let hw = self.ui_text(hello, size, 400, text::SERIF, s.text).1;
        self.label(hello, mid - hw / 2.0, r.y - size * 1.9, size, 400, s.text, hw + 4.0, text::SERIF);
        // the box you type in; the field comes up in exactly its place
        if !self.addr_focused {
            let over = self.hover == Hit::Addr;
            self.panel(r, PANEL_RADIUS, &FIELD_SHADOW, 1.0);
            if over {
                self.outline(r, PANEL_RADIUS, s.faint);
            }
            self.icon('\u{E721}', r.x + FIELD_PAD + 2.0, r.y + FIELD_H / 2.0, 13.0, s.muted);
            self.label("Search or type an address", r.x + FIELD_INSET, r.y + (FIELD_H - FIELD_TEXT * 1.33) / 2.0, FIELD_TEXT, 400, s.faint, r.w - FIELD_INSET - FIELD_PAD, UI_FONT);
            self.hits.push((r, Hit::Addr));
        }
        let profile = crate::profile::name();
        let line = format!("{profile}{}{:.1} MB in use", if profile.is_empty() { "" } else { "  \u{b7}  " }, private_mb() + self.full_mb);
        let lw = self.ui_text(&line, 12.5, 400, UI_FONT, s.muted).1;
        self.label(&line, mid - lw / 2.0, r.y + r.h + 22.0, 12.5, 400, if home > 0 { s.muted } else { s.faint }, lw + 4.0, UI_FONT);
    }

    // ---- the address field ----

    /// What the field offers under what was typed.
    pub(super) fn suggestions(&self) -> Vec<Suggest> {
        if self.naming() {
            return Vec::new();
        }
        let q = self.edit.text();
        let q = q.trim();
        let mut v = Vec::new();
        if q.is_empty() {
            let mut recent: Vec<usize> = (0..self.tabs.len()).filter(|&i| i != self.cur).collect();
            recent.sort_by_key(|&i| self.tabs[i].used.elapsed());
            v.extend(recent.into_iter().take(6).map(Suggest::Tab));
            return v;
        }
        v.push(Suggest::Go(q.to_string()));
        let tabs: Vec<usize> = self.tabs_matching(q).into_iter().filter(|&i| i != self.cur).take(3).collect();
        let open: Vec<String> = tabs.iter().map(|&i| self.tabs[i].url.clone()).collect();
        v.extend(tabs.into_iter().map(Suggest::Tab));
        v.extend(places::matching(q, 8).into_iter().filter(|p| !open.contains(&p.0)).take(5).map(|(u, t, m)| Suggest::Place(u, t, m)));
        v
    }

    /// Where the address field is: over a page high up, and on a new tab just under
    /// the name, where its box always sits.
    fn field_box(&self, rows: usize) -> Rect {
        let b = self.page_box();
        let w = (b.w - 48.0).min(FIELD_W);
        let y = if self.tab().url == START { self.start_top() + 70.0 } else { b.y + (b.h * 0.16).max(40.0) };
        Rect::new(b.x + (b.w - w) / 2.0, y, w, FIELD_H + if rows > 0 { LIST_GAP + rows as f32 * OFFER + 2.0 * LIST_PAD } else { 0.0 })
    }

    /// Where the search box's area starts on a new tab: a little above the middle.
    fn start_top(&self) -> f32 {
        let b = self.page_box();
        b.y + (b.h * 0.34 - 70.0).max(20.0)
    }

    pub(super) fn draw_address(&mut self) {
        if !self.addr_focused {
            return;
        }
        let s = sk();
        let b = self.page_box();
        let t = motion::part(self.motion.panel, motion::PANEL_MS);
        // the page fades back while you choose where to go; a new tab has nothing to fade
        if self.tab().url != START {
            let f = s.frame;
            self.rect(b, [f[0], f[1], f[2], (120.0 * t) as u8], 0.0);
        }
        let list = self.suggestions();
        let whole = self.field_box(list.len());
        let mut r = Rect::new(whole.x, whole.y, whole.w, FIELD_H);
        // it rises the last few pixels into place
        if self.tab().url != START {
            r.y += (1.0 - t) * 10.0;
        }
        self.panel(r, PANEL_RADIUS, &FIELD_SHADOW, 1.0);
        self.hits.push((whole, Hit::Panel));
        self.hits.push((r, Hit::Addr));
        self.icon('\u{E721}', r.x + FIELD_PAD + 2.0, r.y + FIELD_H / 2.0, 13.0, s.muted);
        let (shown, caret, marked) = self.addr_view(r.w - FIELD_INSET - FIELD_PAD);
        let tx = r.x + FIELD_INSET;
        let (ty, th) = (r.y + (FIELD_H - 22.0) / 2.0, 22.0);
        if let Some((a, z)) = marked {
            let ac = s.accent;
            self.rect(Rect::new(tx + a, ty, z - a, th), [ac[0], ac[1], ac[2], 60], 3.0);
        }
        let text_y = r.y + (FIELD_H - FIELD_TEXT * 1.33) / 2.0;
        let hint = if self.renaming_group.is_some() {
            "Name this group"
        } else if self.renaming_space.is_some() {
            "Name this space"
        } else if self.renaming.is_some() { "Name this tab, or leave it empty for the page's title" } else { "Search or type an address" };
        if shown.is_empty() {
            self.label(hint, tx, text_y, FIELD_TEXT, 400, s.faint, r.w - FIELD_INSET - FIELD_PAD, UI_FONT);
        } else {
            self.label(&shown, tx, text_y, FIELD_TEXT, 400, s.text, r.w - FIELD_INSET - FIELD_PAD, UI_FONT);
        }
        if marked.is_none() {
            self.rect(Rect::new(tx + caret, ty + 1.0, 1.5, th - 2.0), s.ink, 0.75);
        }
        if list.is_empty() {
            return;
        }
        // the list fades up a moment after the field
        let lt = motion::part(self.motion.panel.map(|a| a + std::time::Duration::from_millis(30)), QUICK_MS);
        let lr = Rect::new(r.x, r.y + FIELD_H + LIST_GAP + (1.0 - lt) * 6.0, r.w, list.len() as f32 * OFFER + 2.0 * LIST_PAD);
        self.panel(lr, PANEL_RADIUS, &LIST_SHADOW, lt);
        let engine = prefs::SEARCH[prefs::get().search].0;
        for (i, sug) in list.iter().enumerate() {
            let rr = Rect::new(lr.x + LIST_PAD, lr.y + LIST_PAD + i as f32 * OFFER, lr.w - 2.0 * LIST_PAD, OFFER);
            if i == self.addr_pick {
                self.rect(rr, design::panel_wash(), ROW_RADIUS);
            } else if self.hover == Hit::Suggest(i) {
                self.rect(rr, design::panel_hover(), ROW_RADIUS);
            }
            self.hits.push((rr, Hit::Suggest(i)));
            let (glyph, text, side) = match sug {
                Suggest::Go(q) if crate::url::looks_like_address(q) => ('\u{E774}', q.clone(), "Go".to_string()),
                Suggest::Go(q) => match crate::url::shortcut(q) {
                    Some((site, _)) => ('\u{E721}', q.split_once(' ').map_or(q.clone(), |x| x.1.to_string()), format!("Search {site}")),
                    None => ('\u{E721}', q.clone(), format!("Search {engine}")),
                },
                Suggest::Tab(t) => ('\u{E8A5}', self.tabs[*t].label().to_string(), "Switch to tab".to_string()),
                Suggest::Place(u, t, m) => (if *m { '\u{E735}' } else { '\u{E81C}' }, if t.is_empty() { u.trim_start_matches("https://").to_string() } else { t.clone() }, u.trim_start_matches("https://").split('/').next().unwrap_or("").trim_start_matches("www.").to_string()),
            };
            let ink = motion::fade(s.text, lt);
            self.icon(glyph, rr.x + 12.0 + 7.0, rr.y + rr.h / 2.0, 12.0, motion::fade(s.muted, lt));
            let sw = self.ui_text(&side, 11.5, 400, UI_FONT, s.faint).1;
            self.label(&text, rr.x + 38.0, rr.y + (OFFER - OFFER_TEXT * 1.33) / 2.0, OFFER_TEXT, 400, ink, rr.w - 50.0 - sw - 12.0, UI_FONT);
            self.label(&side, rr.x + rr.w - 12.0 - sw, rr.y + (OFFER - 11.5 * 1.33) / 2.0, 11.5, 400, motion::fade(s.muted, lt), sw + 2.0, UI_FONT);
        }
    }

    /// Up, down and Enter while the address field is up. Returns whether it used the key.
    pub(super) fn address_key(&mut self, vk: VIRTUAL_KEY) -> bool {
        let n = self.suggestions().len();
        match vk {
            VK_DOWN if n > 0 => self.addr_pick = (self.addr_pick + 1).min(n - 1),
            VK_UP => self.addr_pick = self.addr_pick.saturating_sub(1),
            VK_RETURN if self.naming() => self.finish_rename(),
            VK_RETURN => self.take_suggestion(self.addr_pick),
            VK_ESCAPE => self.addr_focused = false,
            _ => return false,
        }
        true
    }

    pub(super) fn take_suggestion(&mut self, i: usize) {
        match self.suggestions().get(i).cloned() {
            Some(Suggest::Tab(t)) => {
                self.addr_focused = false;
                self.pick_tab(t);
            }
            Some(Suggest::Go(q)) => self.navigate(&q, false),
            Some(Suggest::Place(u, _, _)) => self.navigate(&u, false),
            None => {}
        }
    }

    // ---- notes at the foot of the page ----

    pub(super) fn draw_notes(&mut self) {
        let (b, s) = (self.page_box(), sk());
        if let Some((msg, at)) = self.toast.clone() {
            let mw = self.ui_text(&msg, 13.0, 400, UI_FONT, s.text).1;
            let up = SETTLE.part(Some(at));
            let fade = motion::part(Some(at), motion::NOTE_MS);
            let r = Rect::new(b.x + (b.w - mw - 32.0) / 2.0, b.y + b.h - 54.0 + (1.0 - up) * 14.0, mw + 32.0, 34.0);
            self.panel(r, 11.0, &LIST_SHADOW, fade);
            self.label(&msg, r.x + 16.0, r.y + (34.0 - 13.0 * 1.33) / 2.0, 13.0, 400, motion::fade(s.text, fade), mw + 4.0, UI_FONT);
        }
        if let Some(l) = self.hover_link.clone().filter(|l| !l.starts_with(layout::PRESS)) {
            let t = l.trim_start_matches("https://").to_string();
            let lw = self.ui_text(&t, 12.0, 400, UI_FONT, s.muted).1;
            let bw = (lw + 20.0).min(b.w * 0.6);
            let r = Rect::new(b.x + 6.0, b.y + b.h - 30.0, bw, 24.0);
            self.rect(r, s.field, 7.0);
            self.outline(r, 7.0, s.hairline);
            self.label(&t, r.x + 10.0, r.y + (24.0 - 12.0 * 1.33) / 2.0, 12.0, 400, s.muted, bw - 20.0, UI_FONT);
        }
    }
}
