//! Spaces: sets of tabs kept apart, say one for work and one for home. Each has a name
//! and a colour that tints the frame a little, so you can tell where you are without
//! reading. The column shows only the tabs of the space you are in; Alt+1 to Alt+9 or
//! the dots at its foot go to another, and a tab's menu moves it.
//!
//! The space you are in is always the space of the tab in front, so going to any tab,
//! from the address field's "Switch to tab" too, takes you to its space. A space whose
//! last tab closes keeps a new tab, so it is never left empty under you.
//!
//! %APPDATA%\hayate\spaces.txt has a space a line: its name and its colour.

use super::design::{self, DOOR, PAD};
use super::*;

#[derive(Clone)]
pub(super) struct Space {
    pub name: String,
    /// index into colour::ACCENT_HUES
    pub hue: usize,
}

fn file() -> std::path::PathBuf {
    wall_dir().join("spaces.txt")
}

pub(super) fn load() -> Vec<Space> {
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    let v: Vec<Space> = text
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(n, h)| Space { name: n.to_string(), hue: h.trim().parse().unwrap_or(0) % colour::ACCENT_HUES.len() })
        .collect();
    if v.is_empty() { vec![Space { name: "Home".into(), hue: prefs::get().accent }] } else { v }
}

/// Room the dots take at the foot of the column.
pub(super) const STRIP_H: f32 = 30.0;
const DOT: f32 = 16.0;

impl App {
    fn save_spaces(&self) {
        if self.shot.is_some() {
            return;
        }
        let text: String = self.spaces.iter().map(|s| format!("{}\t{}\n", s.name.replace(['\t', '\n'], " "), s.hue)).collect();
        let _ = std::fs::write(file(), text);
    }

    /// The space you are in.
    pub(super) fn space(&self) -> usize {
        self.tabs.get(self.cur).map_or(0, |t| t.space).min(self.spaces.len().saturating_sub(1))
    }

    /// The tabs of the space you are in, in the column's order: pinned first.
    pub(super) fn visible_tabs(&self) -> Vec<usize> {
        let sp = self.space();
        let ok = |i: &usize| !self.tabs[*i].peek && self.tabs[*i].space == sp;
        let pins = (0..self.tabs.len()).filter(|&i| self.tabs[i].pinned).filter(ok);
        pins.chain((0..self.tabs.len()).filter(|&i| !self.tabs[i].pinned).filter(ok)).collect()
    }

    /// Goes to space `n`: to the tab you used last there, or a new one.
    pub(super) fn go_space(&mut self, n: usize) {
        if n >= self.spaces.len() || n == self.space() {
            return;
        }
        let last = (0..self.tabs.len()).filter(|&i| self.tabs[i].space == n && !self.tabs[i].peek).min_by_key(|&i| self.tabs[i].used.elapsed());
        match last {
            Some(i) => self.pick_tab(i),
            None => {
                self.new_tab_in(START, n);
                self.focus_addr();
            }
        }
        let name = self.spaces[n].name.clone();
        self.say(&name);
    }

    /// A new space, named for its place, with a new tab in it.
    pub(super) fn add_space(&mut self) -> usize {
        let used: Vec<usize> = self.spaces.iter().map(|s| s.hue).collect();
        let hue = (0..colour::ACCENT_HUES.len()).find(|h| !used.contains(h)).unwrap_or(self.spaces.len() % colour::ACCENT_HUES.len());
        let names = ["Home", "Work", "Reading", "Projects", "Play", "Errands", "Travel", "Study", "Later"];
        let name = names.iter().find(|n| !self.spaces.iter().any(|s| s.name == **n)).map_or(format!("Space {}", self.spaces.len() + 1), |n| n.to_string());
        self.spaces.push(Space { name, hue });
        self.save_spaces();
        self.spaces.len() - 1
    }

    pub(super) fn new_space(&mut self) {
        let n = self.add_space();
        self.new_tab_in(START, n);
        self.focus_addr();
        self.say(&format!("a new space, {}. Right-click its dot to name it", self.spaces[n].name));
    }

    pub(super) fn move_to_space(&mut self, i: usize, n: usize) {
        if n >= self.spaces.len() || i >= self.tabs.len() {
            return;
        }
        let was = self.tabs[i].space;
        self.tabs[i].space = n;
        if self.pane_of(i).is_some() {
            self.unsplit();
        }
        // the space it left keeps a tab in front
        if i == self.cur {
            match (0..self.tabs.len()).filter(|&j| self.tabs[j].space == was && !self.tabs[j].peek).min_by_key(|&j| self.tabs[j].used.elapsed()) {
                Some(j) => self.pick_tab(j),
                None => self.new_tab_in(START, was),
            }
        }
        self.say(&format!("moved to {}", self.spaces[n].name));
        self.session_changed();
    }

    /// Takes a space away; its tabs go to the first space that is left.
    pub(super) fn delete_space(&mut self, n: usize) {
        if self.spaces.len() < 2 || n >= self.spaces.len() {
            return;
        }
        let to = if n == 0 { 0 } else { n - 1 };
        self.spaces.remove(n);
        for t in &mut self.tabs {
            if t.space == n {
                t.space = to;
            } else if t.space > n {
                t.space -= 1;
            }
        }
        self.save_spaces();
        self.session_changed();
        self.update_views();
    }

    pub(super) fn rename_space(&mut self, n: usize) {
        self.focus_addr();
        self.edit = Edit::new(&self.spaces[n].name);
        self.edit.select_all();
        self.renaming_space = Some(n);
    }

    /// Enter while naming a space.
    pub(super) fn finish_space_name(&mut self) {
        let Some(n) = self.renaming_space.take() else { return };
        let name = self.edit.text().trim().to_string();
        if !name.is_empty()
            && let Some(s) = self.spaces.get_mut(n)
        {
            s.name = name;
        }
        self.save_spaces();
        self.addr_focused = false;
    }

    /// The space's colour, for its dot and the tint on the frame.
    pub(super) fn space_colour(&self, n: usize) -> Rgba {
        colour::accent(self.spaces.get(n).map_or(0, |s| s.hue), sk().light)
    }

    /// The frame, tinted toward the colour of the space you are in once there is more
    /// than one; its alpha is kept, so glass stays glass.
    pub(super) fn frame_colour(&self) -> Rgba {
        let f = sk().frame;
        if self.spaces.len() < 2 {
            return f;
        }
        let mut c = design::mix(f, self.space_colour(self.space()), if sk().light { 0.07 } else { 0.10 });
        c[3] = f[3];
        c
    }

    /// The wheel over the dots brings up the ones that do not fit.
    pub(super) fn spaces_wheel(&mut self, x: f32, y: f32, up: bool) -> bool {
        if !self.column_out() || !self.space_strip.contains(x / self.scale, y / self.scale) {
            return false;
        }
        self.space_top = if up { self.space_top.saturating_sub(1) } else { (self.space_top + 1).min(self.spaces.len().saturating_sub(1)) };
        self.render();
        true
    }

    /// The dots at the foot of the column, one a space and one to make another, with the
    /// name of the space you are in beside them. `y` is the strip's top.
    pub(super) fn draw_spaces(&mut self, x0: f32, w: f32, y: f32) {
        let s = sk();
        let cur = self.space();
        let mut x = x0 + PAD;
        let cy = y + STRIP_H / 2.0;
        // as many dots as fit beside the +; the wheel over them brings up the others,
        // and the space you are in is always one of those shown when you change space
        let fits = (((w - 2.0 * PAD - DOOR) / (DOOR - 2.0)).floor().max(1.0)) as usize;
        let shown = fits.min(self.spaces.len());
        self.space_top = self.space_top.min(self.spaces.len() - shown);
        if self.space_seen != cur {
            self.space_seen = cur;
            self.space_top = self.space_top.min(cur).max((cur + 1).saturating_sub(shown));
        }
        self.space_strip = Rect::new(x0, y, w, STRIP_H);
        for n in self.space_top..self.space_top + shown {
            let r = Rect::new(x, y + (STRIP_H - DOOR) / 2.0, DOOR - 4.0, DOOR);
            if self.hover == Hit::Space(n) && n != cur {
                self.rect(r, design::hover(), 7.0);
            }
            let c = self.space_colour(n);
            let d = if n == cur { DOT } else { DOT - 6.0 };
            let dot = Rect::new(r.x + (r.w - d) / 2.0, cy - d / 2.0, d, d);
            self.rect(dot, if n == cur { c } else { motion::fade(c, 0.55) }, d / 2.0);
            self.hits.push((r, Hit::Space(n)));
            x += DOOR - 2.0;
        }
        let plus = Rect::new(x, y + (STRIP_H - DOOR) / 2.0, DOOR - 4.0, DOOR);
        if self.hover == Hit::NewSpace {
            self.rect(plus, design::hover(), 7.0);
        }
        self.icon('\u{E710}', plus.x + plus.w / 2.0, cy, 9.0, if self.hover == Hit::NewSpace { s.text } else { s.faint });
        self.hits.push((plus, Hit::NewSpace));
        if self.spaces.len() > 1 {
            let name = self.spaces[cur].name.clone();
            let nx = plus.x + plus.w + 8.0;
            // a name with no room for it is left out instead of cut to a letter or two
            let name = if x0 + w - PAD - nx < 30.0 { String::new() } else { name };
            self.label(&name, nx, cy - 12.0 * 1.33 / 2.0, 12.0, 500, s.muted, x0 + w - PAD - nx, UI_FONT);
        }
    }
}

/// Reads the first field of a session line: p for pinned, @N: for its space, gN: for its
/// group, then how far down it was. Lines from before spaces have no @, and from before
/// groups no g.
pub(super) fn session_flags(a: &str) -> (bool, usize, Option<u32>, f32) {
    let pinned = a.starts_with('p');
    let a = a.trim_start_matches('p');
    let (space, a) = match a.strip_prefix('@').and_then(|r| r.split_once(':')) {
        Some((n, s)) => (n.parse().unwrap_or(0), s),
        None => (0, a),
    };
    let (group, a) = match a.strip_prefix('g').and_then(|r| r.split_once(':')) {
        Some((n, s)) => (n.parse().ok(), s),
        None => (None, a),
    };
    (pinned, space, group, a.parse().unwrap_or(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_lines_old_and_new() {
        assert_eq!(session_flags("120"), (false, 0, None, 120.0));
        assert_eq!(session_flags("p40"), (true, 0, None, 40.0));
        assert_eq!(session_flags("p@2:40"), (true, 2, None, 40.0));
        assert_eq!(session_flags("@1:0"), (false, 1, None, 0.0));
        assert_eq!(session_flags("@1:g3:50"), (false, 1, Some(3), 50.0));
        assert_eq!(session_flags("g7:0"), (false, 0, Some(7), 0.0));
    }
}
