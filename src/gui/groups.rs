//! Tab groups: tabs kept together under a heading in the column, with a name and a
//! colour, that fold away to the heading alone. A tab's menu puts it in a group or a new
//! one; the heading's menu names the group, ungroups it or closes its tabs. A group's
//! tabs always sit next to each other.

use super::design::{self, *};
use super::*;

#[derive(Clone)]
pub(super) struct Group {
    pub id: u32,
    pub name: String,
    /// index into colour::ACCENT_HUES
    pub hue: usize,
    pub open: bool,
}

impl App {
    pub(super) fn group(&self, id: u32) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub(super) fn group_colour(&self, id: u32) -> Rgba {
        colour::accent(self.group(id).map_or(0, |g| g.hue), sk().light)
    }

    /// Puts tab `i` in group `id`, after the group's last tab.
    pub(super) fn join_group(&mut self, i: usize, id: u32) {
        let tab = self.tabs[i].id;
        let last = self.tabs.iter().rposition(|t| t.group == Some(id) && t.id != tab);
        self.tabs[i].group = Some(id);
        // already right after the group's last tab, it stays where it is
        if let Some(l) = last.filter(|&l| self.tabs.get(l + 1).is_none_or(|t| t.id != tab)) {
            let after = self.tabs.get(l + 1).map(|t| t.id);
            self.move_tab(i, after, false);
            if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab) {
                t.group = Some(id);
            }
        }
        self.tidy_groups();
        self.session_changed();
    }

    /// A new group with tab `i` in it, named for its site until you name it.
    pub(super) fn new_group(&mut self, i: usize) {
        let id = self.groups.iter().map(|g| g.id).max().unwrap_or(0) + 1;
        let used: Vec<usize> = self.groups.iter().map(|g| g.hue).collect();
        let hue = (0..colour::ACCENT_HUES.len()).rev().find(|h| !used.contains(h)).unwrap_or(id as usize % colour::ACCENT_HUES.len());
        let host = self.tabs[i].host();
        let name = if host.is_empty() || host == "kamaitachi.local" { "Group".to_string() } else { host.trim_start_matches("www.").split('.').next().unwrap_or("Group").to_string() };
        self.groups.push(Group { id, name, hue, open: true });
        self.tabs[i].group = Some(id);
        self.session_changed();
    }

    pub(super) fn leave_group(&mut self, i: usize) {
        let Some(id) = self.tabs[i].group.take() else { return };
        // out past the group's end, so the rest stay together
        if let Some(l) = self.tabs.iter().rposition(|t| t.group == Some(id)) {
            let after = self.tabs.get(l + 1).map(|t| t.id);
            self.move_tab(i, after, false);
        }
        self.tidy_groups();
        self.session_changed();
    }

    pub(super) fn ungroup(&mut self, id: u32) {
        for t in self.tabs.iter_mut().filter(|t| t.group == Some(id)) {
            t.group = None;
        }
        self.tidy_groups();
        self.session_changed();
    }

    pub(super) fn close_group(&mut self, id: u32) {
        let ids: Vec<u64> = self.tabs.iter().filter(|t| t.group == Some(id)).map(|t| t.id).collect();
        for t in ids {
            if let Some(i) = self.tabs.iter().position(|x| x.id == t) {
                self.close_tab(i);
            }
        }
        self.tidy_groups();
    }

    pub(super) fn fold_group(&mut self, id: u32) {
        if let Some(g) = self.groups.iter_mut().find(|g| g.id == id) {
            g.open = !g.open;
        }
        self.session_changed();
    }

    pub(super) fn rename_group(&mut self, id: u32) {
        let Some(name) = self.group(id).map(|g| g.name.clone()) else { return };
        self.focus_addr();
        self.edit = Edit::new(&name);
        self.edit.select_all();
        self.renaming_group = Some(id);
    }

    pub(super) fn finish_group_name(&mut self) {
        let Some(id) = self.renaming_group.take() else { return };
        let name = self.edit.text().trim().to_string();
        if let Some(g) = self.groups.iter_mut().find(|g| g.id == id)
            && !name.is_empty()
        {
            g.name = name;
        }
        self.addr_focused = false;
        self.session_changed();
    }

    /// Groups with no tabs left go.
    pub(super) fn tidy_groups(&mut self) {
        let tabs = &self.tabs;
        self.groups.retain(|g| tabs.iter().any(|t| t.group == Some(g.id)));
    }

    /// Whether the column leaves tab `i` out: it is in a folded group, and not in front.
    pub(super) fn folded(&self, i: usize) -> bool {
        i != self.cur && self.tabs[i].group.and_then(|g| self.group(g)).is_some_and(|g| !g.open)
    }

    /// A group's heading row in the column: its fold, its colour, its name, and how many
    /// tabs it holds while folded.
    pub(super) fn draw_group_heading(&mut self, id: u32, r: Rect) {
        let s = sk();
        let Some(g) = self.group(id).cloned() else { return };
        self.hits.push((r, Hit::Group(id)));
        if self.hover == Hit::Group(id) {
            self.rect(r, design::hover(), ROW_RADIUS);
        }
        let c = self.group_colour(id);
        self.icon(if g.open { '\u{E70D}' } else { '\u{E76C}' }, r.x + LEAD + 4.0, r.y + r.h / 2.0, 8.0, s.muted);
        let dot = Rect::new(r.x + LEAD + MARK + 1.0, r.y + (r.h - 8.0) / 2.0, 8.0, 8.0);
        self.rect(dot, c, 4.0);
        let tx = dot.x + 8.0 + SPACING;
        let nw = self.label(&g.name, tx, r.y + (r.h - 12.0 * 1.33) / 2.0, 12.0, 600, s.muted, r.x + r.w - tx - 30.0, UI_FONT);
        if !g.open {
            let n = self.tabs.iter().filter(|t| t.group == Some(id)).count();
            self.label(&n.to_string(), tx + nw + 6.0, r.y + (r.h - 11.0 * 1.33) / 2.0, 11.0, 500, s.faint, 30.0, UI_FONT);
        }
    }

    /// For the session file: each group as `group<tab>id<tab>name<tab>hue<tab>open`.
    pub(super) fn group_lines(&self) -> String {
        self.groups.iter().map(|g| format!("group\t{}\t{}\t{}\t{}\n", g.id, g.name.replace(['\t', '\n'], " "), g.hue, if g.open { 1 } else { 0 })).collect()
    }

    pub(super) fn restore_group(&mut self, line: &str) {
        let f: Vec<&str> = line.split('\t').collect();
        if let [_, id, name, hue, open] = f[..]
            && let Ok(id) = id.parse()
        {
            self.groups.push(Group { id, name: name.to_string(), hue: hue.parse().unwrap_or(0) % colour::ACCENT_HUES.len(), open: open != "0" });
        }
    }
}
