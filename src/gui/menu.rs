//! Right-click menus, pinned tabs and peek.
//!
//! A tab's menu pins it, duplicates it, mutes it, lets it sleep, keeps a bookmark,
//! copies its address and closes it or the others. A link's menu opens it in a new tab
//! or in a peek: a card over the page you are reading, which Esc or a click beside it
//! puts away, and "Keep as tab" turns into a tab of its own. Shift+click peeks too.
//!
//! Pinned tabs are kept at the front of the row of tabs and drawn as squares at the top
//! of the column.

use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Act {
    Pin,
    Unpin,
    Duplicate,
    Mute,
    Sleep,
    Bookmark,
    CopyAddress,
    Close,
    CloseOthers,
    NewTab,
    Peek,
    CopyLink,
    Rename,
    KeepAwake,
    LetSleep,
    AllowAds,
    BlockAds,
    SplitWith,
    Unsplit,
    MoveTo(usize),
    JoinGroup(u32),
    NewGroup,
    LeaveGroup,
    NameGroup,
    Ungroup,
    CloseGroup,
    NewSpace,
    RenameSpace,
    DeleteSpace,
}

#[derive(Clone, PartialEq, Debug)]
pub(super) enum Target {
    Tab(u64),
    Group(u32),
    Space(usize),
    Link(String),
}

pub(super) struct Menu {
    target: Target,
    items: Vec<(String, Act)>,
    /// window css px
    r: Rect,
    hover: Option<usize>,
    /// the first line shown, when there are more than fit in the window
    top: usize,
}

const ROW: f32 = 30.0;

/// Where a menu of `n` lines `w` wide goes in a window `win` large when it is asked for
/// at `at`: below and right of the mouse if it fits, otherwise moved until it does, and
/// with as many whole lines as the window has room for.
fn menu_box(at: (f32, f32), n: usize, w: f32, win: (f32, f32)) -> Rect {
    let w = w.min(win.0 - 8.0).max(1.0);
    let fit = (((win.1 - 8.0 - 10.0) / ROW).floor().max(1.0) as usize).min(n.max(1));
    let h = fit as f32 * ROW + 10.0;
    let x = at.0.min(win.0 - 4.0 - w).max(4.0);
    let y = if at.1 + h <= win.1 - 4.0 { at.1 } else { (at.1 - h).max(4.0).min((win.1 - 4.0 - h).max(4.0)) };
    Rect::new(x, y, w, h)
}

impl Menu {
    /// How many lines are showing.
    fn rows(&self) -> usize {
        ((self.r.h - 10.0) / ROW).round().max(1.0) as usize
    }

    /// The line at a point in the window, if one is there.
    fn line_at(&self, x: f32, y: f32) -> Option<usize> {
        let k = ((y - self.r.y - 5.0) / ROW).floor();
        (self.r.contains(x, y) && k >= 0.0 && (k as usize) < self.rows()).then(|| k as usize + self.top).filter(|k| *k < self.items.len())
    }
}

impl App {
    fn index_of(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    /// The tabs the column shows: not a peek.
    pub(super) fn shown(&self, i: usize) -> bool {
        !self.tabs[i].peek && self.tabs[i].space == self.space()
    }

    /// Ctrl+Tab and the like: the next tab of the space, or the one before.
    pub(super) fn step_tab(&mut self, back: bool) {
        let order = self.visible_tabs();
        let n = order.len();
        if n == 0 {
            return;
        }
        let at = order.iter().position(|&i| i == self.cur).unwrap_or(0);
        let to = if back { (at + n - 1) % n } else { (at + 1) % n };
        self.pick_tab(order[to]);
    }

    // ---- menus ----

    /// Opens the menu for whatever is under the mouse. Returns whether there was one.
    pub(super) fn context(&mut self, x: f32, y: f32) -> bool {
        self.mouse_move(x, y);
        let target = match self.hover {
            Hit::Tab(i) | Hit::Close(i) | Hit::Mute(i) => Target::Tab(self.tabs[i].id),
            Hit::Space(n) => Target::Space(n),
            Hit::Group(g) => Target::Group(g),
            _ => match self.hover_link.clone().filter(|l| !l.starts_with(layout::PRESS)) {
                Some(l) => Target::Link(l),
                None => return false,
            },
        };
        let items = match &target {
            Target::Tab(id) => {
                let Some(i) = self.index_of(*id) else { return false };
                let t = &self.tabs[i];
                let mut v = vec![(if t.pinned { "Unpin" } else { "Pin" }, if t.pinned { Act::Unpin } else { Act::Pin }), ("Duplicate", Act::Duplicate)];
                if t.full.is_some() {
                    v.push((if t.muted { "Unmute" } else { "Mute" }, Act::Mute));
                }
                if i != self.cur && !t.full_mode && t.page.is_some() {
                    v.push(("Let it sleep", Act::Sleep));
                }
                if self.pane_of(i).is_some() {
                    v.push(("Separate the pair", Act::Unsplit));
                } else if i != self.cur && !t.peek {
                    v.push(("Side by side with this tab", Act::SplitWith));
                }
                v.push(("Rename", Act::Rename));
                if t.group.is_some() {
                    v.push(("Take out of the group", Act::LeaveGroup));
                } else if !t.pinned {
                    v.push(("Add to a new group", Act::NewGroup));
                }
                let host = t.host();
                if !host.is_empty() && host != "kamaitachi.local" {
                    if crate::web::sites::has(&host, "awake") {
                        v.push(("Let this site sleep", Act::LetSleep));
                    } else {
                        v.push(("Keep this site awake", Act::KeepAwake));
                    }
                    if crate::web::sites::has(&host, "ads") {
                        v.push(("Block ads on this site", Act::BlockAds));
                    } else {
                        v.push(("Allow ads on this site", Act::AllowAds));
                    }
                }
                v.extend([("Bookmark", Act::Bookmark), ("Copy address", Act::CopyAddress), ("Close", Act::Close), ("Close other tabs", Act::CloseOthers)]);
                let mut v: Vec<(String, Act)> = v.into_iter().map(|(a, b)| (a.to_string(), b)).collect();
                if t.group.is_none() && !t.pinned {
                    let at = v.iter().position(|x| x.1 == Act::NewGroup).map_or(v.len(), |p| p + 1);
                    let joins: Vec<(String, Act)> = self.groups.iter().take(4).map(|g| (format!("Add to {}", g.name), Act::JoinGroup(g.id))).collect();
                    v.splice(at..at, joins);
                }
                // the other spaces, before closing, so the menu reads: what it is, where it goes, its end
                let at = v.len() - 2;
                let sp = t.space;
                let moves: Vec<(String, Act)> = self.spaces.iter().enumerate().filter(|(n, _)| *n != sp).take(6).map(|(n, s)| (format!("Move to {}", s.name), Act::MoveTo(n))).chain(Some(("Move to a new space".to_string(), Act::NewSpace))).collect();
                v.splice(at..at, moves);
                v
            }
            Target::Group(_) => vec![("Name this group".to_string(), Act::NameGroup), ("Ungroup".to_string(), Act::Ungroup), ("Close the group's tabs".to_string(), Act::CloseGroup)],
            Target::Space(_) => {
                let mut v = vec![("Rename this space".to_string(), Act::RenameSpace)];
                if self.spaces.len() > 1 {
                    v.push(("Delete this space, keeping its tabs".to_string(), Act::DeleteSpace));
                }
                v
            }
            Target::Link(_) => vec![("Open in new tab".to_string(), Act::NewTab), ("Peek".to_string(), Act::Peek), ("Copy link address".to_string(), Act::CopyLink)],
        };
        let (w, h) = (self.w as f32 / self.scale, self.h as f32 / self.scale);
        // as wide as its longest line
        let longest = items.iter().map(|(l, _)| self.ui_text(l, 13.0, 400, UI_FONT, [0; 4]).1).fold(0.0, f32::max);
        let r = menu_box((x / self.scale, y / self.scale), items.len(), (longest + 34.0).max(180.0), (w, h));
        unsafe {
            let _ = SetFocus(Some(self.hwnd));
        }
        self.tab_menu = Some(Menu { target, items, r, hover: None, top: 0 });
        self.motion.menu = Some(Instant::now());
        self.render();
        true
    }

    /// A click while a menu is open: on an item does it, anywhere else closes the menu.
    pub(super) fn menu_click(&mut self, x: f32, y: f32) -> bool {
        let Some(m) = self.tab_menu.take() else { return false };
        let (x, y) = (x / self.scale, y / self.scale);
        if let Some(&(_, act)) = m.line_at(x, y).and_then(|k| m.items.get(k)) {
            self.act(&m.target, act);
        }
        self.render();
        true
    }

    /// The wheel while a menu is open: it scrolls the menu when some of it does not fit,
    /// and otherwise puts it away and lets the wheel go on to what is under it. Returns
    /// whether the menu used it.
    pub(super) fn menu_wheel(&mut self, x: f32, y: f32, up: bool) -> bool {
        let Some(m) = self.tab_menu.as_mut() else { return false };
        let (x, y) = (x / self.scale, y / self.scale);
        let most = m.items.len().saturating_sub(m.rows());
        if !m.r.contains(x, y) || most == 0 {
            self.tab_menu = None;
            self.render();
            return false;
        }
        m.top = if up { m.top.saturating_sub(2) } else { (m.top + 2).min(most) };
        m.hover = m.line_at(x, y);
        self.render();
        true
    }

    pub(super) fn menu_hover(&mut self, x: f32, y: f32) -> bool {
        let Some(m) = self.tab_menu.as_mut() else { return false };
        let (x, y) = (x / self.scale, y / self.scale);
        let k = m.line_at(x, y);
        if k != m.hover {
            m.hover = k;
            self.render();
        }
        true
    }

    pub(super) fn menu_escape(&mut self) -> bool {
        self.tab_menu.take().is_some()
    }

    fn act(&mut self, target: &Target, act: Act) {
        match target {
            Target::Link(url) => match act {
                Act::NewTab => self.open_link_behind(url),
                Act::Peek if host_of(url) == OWN && self.front_site() != OWN => {}
                Act::Peek => self.peek(url),
                Act::CopyLink => self.copy(url),
                _ => {}
            },
            Target::Group(g) => match act {
                Act::NameGroup => self.rename_group(*g),
                Act::Ungroup => self.ungroup(*g),
                Act::CloseGroup => self.close_group(*g),
                _ => {}
            },
            Target::Space(n) => match act {
                Act::RenameSpace => self.rename_space(*n),
                Act::DeleteSpace => self.delete_space(*n),
                _ => {}
            },
            Target::Tab(id) => {
                let Some(i) = self.index_of(*id) else { return };
                match act {
                    Act::MoveTo(n) => self.move_to_space(i, n),
                    Act::JoinGroup(g) => self.join_group(i, g),
                    Act::NewGroup => self.new_group(i),
                    Act::LeaveGroup => self.leave_group(i),
                    Act::NewSpace => {
                        let n = self.add_space();
                        self.move_to_space(i, n);
                    }
                    Act::Pin | Act::Unpin => self.set_pinned(i, act == Act::Pin),
                    Act::Duplicate => {
                        let (url, scroll) = (self.tabs[i].url.clone(), self.tabs[i].scroll);
                        let keep = self.cur;
                        self.cur = i;
                        self.open_background(&url);
                        self.cur = keep;
                        if let Some(t) = self.tabs.get_mut(i + 1) {
                            t.restore = Some(scroll);
                        }
                    }
                    Act::Mute => {
                        let keep = self.cur;
                        self.cur = i;
                        self.toggle_mute();
                        self.cur = keep;
                    }
                    Act::Sleep => {
                        self.sleep_tab(i);
                        self.say("sleeping now, it wakes when you come back");
                    }
                    Act::Bookmark => {
                        let on = places::toggle_mark(&self.tabs[i].url, &self.tabs[i].title);
                        self.say(if on { "bookmarked" } else { "bookmark taken away" });
                        self.sync(false);
                    }
                    Act::CopyAddress => {
                        let u = self.tabs[i].url.clone();
                        self.copy(&u);
                    }
                    Act::Close => self.close_tab(i),
                    Act::Rename => self.start_rename(i),
                    Act::SplitWith => self.split_with(i),
                    Act::Unsplit => self.unsplit(),
                    Act::KeepAwake | Act::LetSleep => {
                        let on = act == Act::KeepAwake;
                        crate::web::sites::set(&self.tabs[i].host(), "awake", on);
                        self.say(if on { "this site stays awake, it won't sleep or close by itself" } else { "this site sleeps like the others" });
                    }
                    Act::AllowAds | Act::BlockAds => {
                        let on = act == Act::AllowAds;
                        crate::web::sites::set(&self.tabs[i].host(), "ads", on);
                        self.say(if on { "ads allowed here, reloading" } else { "blocking ads here again, reloading" });
                        let keep = self.cur;
                        self.cur = i;
                        self.reload();
                        self.cur = keep;
                    }
                    Act::CloseOthers => {
                        let ids: Vec<u64> = self.tabs.iter().filter(|t| t.id != *id && !t.pinned && !t.peek).map(|t| t.id).collect();
                        for other in ids {
                            if let Some(j) = self.index_of(other) {
                                self.close_tab(j);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        self.session_changed();
    }

    pub(super) fn draw_tab_menu(&mut self) {
        let Some(mut m) = self.tab_menu.take() else { return };
        let s = sk();
        let t = motion::part(self.motion.menu, motion::PANEL_MS);
        let real = m.r;
        m.r.y -= (1.0 - t) * 6.0;
        self.panel(m.r, 11.0, &design::LIST_SHADOW, t);
        let (rows, top) = (m.rows(), m.top);
        for (n, (label, _)) in m.items.iter().enumerate().skip(top).take(rows) {
            let y = m.r.y + 5.0 + (n - top) as f32 * ROW;
            if m.hover == Some(n) {
                self.rect(Rect::new(m.r.x + 5.0, y, m.r.w - 10.0, ROW), design::panel_wash(), 7.0);
            }
            self.label(label, m.r.x + 14.0, y + (ROW - 13.0 * 1.33) / 2.0, 13.0, 400, motion::fade(s.text, t), m.r.w - 28.0, UI_FONT);
        }
        // how much of it is showing, when it does not all fit
        if rows < m.items.len() {
            let (track, all) = (m.r.h - 12.0, m.items.len() as f32);
            let bar = Rect::new(m.r.x + m.r.w - 7.0, m.r.y + 6.0 + track * top as f32 / all, 3.0, track * rows as f32 / all);
            self.rect(bar, motion::fade(s.faint, t), 1.5);
        }
        m.r = real;
        self.tab_menu = Some(m);
    }

    // ---- pins ----

    /// Pins a tab, which moves it to the end of the pinned ones, or unpins it, which
    /// moves it just after them.
    pub(super) fn set_pinned(&mut self, i: usize, on: bool) {
        let cur_id = self.tabs[self.cur].id;
        let mut t = self.tabs.remove(i);
        t.pinned = on;
        let at = self.tabs.iter().take_while(|t| t.pinned).count();
        self.tabs.insert(at, t);
        self.cur = self.index_of(cur_id).unwrap_or(0);
        self.session_changed();
    }

    // ---- sleep ----

    /// Lets a tab's page go now, as the timer would after a while.
    pub(super) fn sleep_tab(&mut self, i: usize) {
        if i == self.cur {
            return;
        }
        if self.tabs[i].full.is_some() {
            self.park(i);
        } else {
            self.sleep_lite(i);
        }
    }

    // ---- peek ----

    /// Opens `url` in a card over the page you are on.
    pub(super) fn peek(&mut self, url: &str) {
        let from = self.front_site();
        self.close_peek();
        let under = self.tabs[self.cur].id;
        let id = self.next_id;
        self.next_id += 1;
        let mut t = Tab::new(id);
        t.peek = true;
        self.tabs.push(t);
        self.peek_under = Some(under);
        self.motion.peek = Some(Instant::now());
        self.cur = self.tabs.len() - 1;
        self.load_from(self.cur, url.to_string(), false, from);
        self.update_views();
    }

    pub(super) fn peeking(&self) -> bool {
        self.tabs.get(self.cur).is_some_and(|t| t.peek)
    }

    /// Puts the peek away and goes back to the page under it.
    pub(super) fn close_peek(&mut self) -> bool {
        let Some(under) = self.peek_under.take() else { return false };
        if let Some(i) = self.tabs.iter().position(|t| t.peek) {
            if let Some(f) = self.tabs[i].full.take() {
                unsafe {
                    let _ = f.ctl.Close();
                }
            }
            self.tabs.remove(i);
        }
        self.cur = self.index_of(under).unwrap_or(0);
        self.update_title();
        self.update_views();
        true
    }

    /// Makes the peek a tab of its own, right after the page it was opened from.
    pub(super) fn keep_peek(&mut self) {
        let Some(under) = self.peek_under.take() else { return };
        let Some(i) = self.tabs.iter().position(|t| t.peek) else { return };
        let mut t = self.tabs.remove(i);
        t.peek = false;
        let at = self.index_of(under).map_or(self.tabs.len(), |u| u + 1);
        self.tabs.insert(at, t);
        self.cur = at;
        self.update_title();
        self.update_views();
        self.session_changed();
    }

    /// The page under the peek, dimmed, with the peek's own card and buttons over it.
    pub(super) fn draw_peek_under(&mut self) {
        let Some(under) = self.peek_under.and_then(|id| self.index_of(id)) else { return };
        let peek = self.cur;
        self.cur = under;
        let bg = self.tab().dl.as_ref().map_or(sk().field, |d| d.bg);
        self.draw_card(bg);
        self.draw_page();
        self.draw_card_edges(false);
        let b = self.page_box();
        let r = if prefs::get().card { 10.0 } else { 0.0 };
        let t = motion::part(self.motion.peek, motion::PANEL_MS * 1.4);
        self.rect(b, [0, 0, 0, ((if sk().light { 110.0 } else { 150.0 }) * t) as u8], r);
        self.cur = peek;
    }

    pub(super) fn draw_peek_bar(&mut self) {
        if !self.peeking() {
            return;
        }
        let (b, s) = (self.page_box(), sk());
        let (title, url) = (self.tab().title.clone(), self.tab().url.clone());
        // a strip of its own above the card: what is in the peek, and what to do with it
        let bar = Rect::new(b.x, b.y - 42.0, b.w, 34.0);
        self.panel(bar, 11.0, &design::FIELD_SHADOW, 1.0);
        let mut x = bar.x + bar.w - 4.0;
        let mut used = 0.0;
        for (text, hit) in [("Close", Hit::PeekClose), ("Keep as tab", Hit::PeekKeep)] {
            let tw = self.ui_text(text, 13.0, 500, UI_FONT, s.text).1 + 22.0;
            x -= tw;
            let r = Rect::new(x, bar.y + 4.0, tw, 26.0);
            self.rect(r, if self.hover == hit { design::panel_wash() } else { design::panel_hover() }, 7.0);
            self.label(text, r.x + 11.0, r.y + 5.0, 13.0, 500, s.text, tw, UI_FONT);
            self.hits.push((r, hit));
            x -= 6.0;
            used += tw + 6.0;
        }
        let host = url.trim_start_matches("https://").split('/').next().unwrap_or("").trim_start_matches("www.").to_string();
        let label = if title.is_empty() { host.clone() } else { title };
        let room = bar.w - used - 28.0;
        let lw = self.label(&label, bar.x + 14.0, bar.y + 8.0, 13.5, 500, s.text, room, UI_FONT);
        if lw + 20.0 < room {
            self.label(&host, bar.x + 24.0 + lw, bar.y + 9.0, 12.5, 400, s.muted, room - lw - 10.0, UI_FONT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_stays_in_the_window_and_scrolls_when_it_has_to() {
        for win in [(1200.0, 730.0), (500.0, 300.0), (300.0, 90.0)] {
            for at in [(10.0, 10.0), (win.0 - 5.0, win.1 - 5.0), (win.0 / 2.0, win.1 / 2.0)] {
                for n in [2, 9, 24] {
                    let r = menu_box(at, n, 260.0, win);
                    assert!(r.x >= 4.0 && r.x + r.w <= win.0 - 3.9, "{win:?} {at:?} {n}: {r:?}");
                    assert!(r.y >= 4.0 && r.y + r.h <= win.1 - 3.9, "{win:?} {at:?} {n}: {r:?}");
                    let m = Menu { target: Target::Space(0), items: vec![(String::new(), Act::Pin); n], r, hover: None, top: 0 };
                    assert!(m.rows() <= n);
                    // every line can be reached, once scrolled to the end
                    let end = Menu { top: n - m.rows(), ..m };
                    let last = end.line_at(r.x + 5.0, r.y + 5.0 + (end.rows() as f32 - 0.5) * ROW);
                    assert_eq!(last, Some(n - 1));
                    assert_eq!(end.line_at(r.x + 5.0, r.y - 1.0), None);
                }
            }
        }
    }
}
