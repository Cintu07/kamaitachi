//! Ctrl+Tab by most recent. Holding Ctrl shows the tabs of this space in the order you
//! last used them, each press of Tab moves one further, and letting go of Ctrl goes
//! there. A quick Ctrl+Tab goes back to the tab before this one.

use super::design::{self, LIST_SHADOW, ROW_RADIUS};
use super::*;

pub(super) struct Switcher {
    /// tabs by id, the one in front first
    order: Vec<u64>,
    at: usize,
}

const ROW: f32 = 36.0;
const MOST: usize = 9;

/// The first row to show so that `at` is among the `most` shown of `n`.
fn first_row(at: usize, n: usize, most: usize) -> usize {
    (at + 1).saturating_sub(most).min(n.saturating_sub(most))
}

/// Whether Ctrl is really down. Key messages can be behind when a Chromium page had the
/// keyboard, so this asks the keyboard itself. A test run says so with its own flag.
fn ctrl_down() -> bool {
    if testing() {
        return std::env::var_os("HAYATE_HOLD_CTRL").is_some();
    }
    unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 }
}

impl App {
    /// Ctrl+Tab, or with Shift the other way.
    pub(super) fn switch_recent(&mut self, back: bool) {
        if self.switcher.is_none() {
            let mut order = self.visible_tabs();
            if order.len() < 2 {
                return;
            }
            let cur = self.cur;
            order.sort_by_key(|&i| (i != cur, self.tabs[i].used.elapsed()));
            let order = order.into_iter().map(|i| self.tabs[i].id).collect();
            self.switcher = Some(Switcher { order, at: 0 });
            unsafe {
                // so letting go of Ctrl reaches us, not the Chromium page in front
                let _ = SetFocus(Some(self.hwnd));
                SetTimer(Some(self.hwnd), 8, 40, None);
            }
        }
        if let Some(s) = self.switcher.as_mut() {
            let n = s.order.len();
            s.at = if back { (s.at + n - 1) % n } else { (s.at + 1) % n };
        }
        // Ctrl was already let go: a quick press needs no list
        if !ctrl_down() {
            self.finish_switch(true);
        }
    }

    /// Looks whether Ctrl has been let go, for when its message went elsewhere.
    pub(super) fn watch_switch(&mut self) {
        if self.switcher.is_some() && !ctrl_down() {
            self.finish_switch(true);
            self.render();
        }
    }

    /// Puts the list away, going to the tab it is on unless it was called off. Returns
    /// whether it was up.
    pub(super) fn finish_switch(&mut self, go: bool) -> bool {
        let Some(s) = self.switcher.take() else { return false };
        unsafe {
            let _ = KillTimer(Some(self.hwnd), 8);
        }
        if let Some(i) = s.order.get(s.at).and_then(|id| self.tabs.iter().position(|t| t.id == *id)).filter(|_| go) {
            self.pick_tab(i);
        }
        // the page gets the keyboard back
        if let Some(f) = self.tab().full.as_ref().filter(|_| !self.addr_focused) {
            full::focus(&f.ctl);
        }
        true
    }

    pub(super) fn draw_switcher(&mut self) {
        let Some(w) = &self.switcher else { return };
        let at = w.at;
        let rows: Vec<(String, String, String)> = w
            .order
            .iter()
            .map(|id| self.tabs.iter().find(|t| t.id == *id).map_or_else(Default::default, |t| (shell::letter_of(t), t.label().to_string(), t.host().trim_start_matches("www.").to_string())))
            .collect();
        let s = sk();
        let (ww, wh) = (self.w as f32 / self.scale, self.h as f32 / self.scale);
        let shown = rows.len().min(MOST).min((((wh - 40.0) / ROW) as usize).max(1));
        let first = first_row(at, rows.len(), shown);
        let (bw, bh) = (460.0_f32.min(ww - 24.0), shown as f32 * ROW + 12.0);
        let r = Rect::new((ww - bw) / 2.0, (wh - bh) / 2.0, bw, bh);
        self.panel(r, 14.0, &LIST_SHADOW, 1.0);
        for (n, (letter, title, host)) in rows.iter().enumerate().skip(first).take(shown) {
            let row = Rect::new(r.x + 6.0, r.y + 6.0 + (n - first) as f32 * ROW, r.w - 12.0, ROW);
            if n == at {
                self.rect(row, design::panel_wash(), ROW_RADIUS);
            }
            let sq = Rect::new(row.x + 10.0, row.y + 9.0, 18.0, 18.0);
            self.rect(sq, design::tile_live(), 5.0);
            let lw = self.ui_text(letter, 10.5, 600, UI_FONT, s.text).1;
            self.label(letter, sq.x + (18.0 - lw) / 2.0, sq.y + 2.0, 10.5, 600, s.text, 18.0, UI_FONT);
            let hw = self.ui_text(host, 11.5, 400, UI_FONT, s.muted).1.min(row.w * 0.35);
            self.label(title, row.x + 38.0, row.y + (ROW - 13.0 * 1.33) / 2.0, 13.0, if n == at { 500 } else { 400 }, s.text, row.w - 60.0 - hw, UI_FONT);
            self.label(host, row.x + row.w - 12.0 - hw, row.y + (ROW - 11.5 * 1.33) / 2.0, 11.5, 400, s.muted, hw + 1.0, UI_FONT);
        }
    }

    // ---- from any program ----

    /// Asks Windows for Ctrl+Shift+Space, or gives it back, as the setting says. A test
    /// run never takes a key from you.
    pub(super) fn anywhere_key(&mut self) {
        let want = prefs::get().anywhere && !testing();
        if want == self.anywhere {
            return;
        }
        unsafe {
            if want {
                if RegisterHotKey(Some(self.hwnd), 1, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, VK_SPACE.0 as u32).is_err() {
                    return self.say("another program already uses Ctrl+Shift+Space");
                }
            } else {
                let _ = UnregisterHotKey(Some(self.hwnd), 1);
            }
        }
        self.anywhere = want;
    }

    /// Ctrl+Shift+Space in any program: the window comes up with the field ready, in a
    /// new tab so the page you were on stays as it was.
    pub(super) fn from_anywhere(&mut self) {
        unsafe {
            if IsIconic(self.hwnd).as_bool() {
                let _ = ShowWindow(self.hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(self.hwnd);
        }
        if self.tab().url != START {
            self.new_tab(START);
        }
        self.focus_addr();
        self.render();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picked_row_is_always_shown() {
        for n in 2..30 {
            for at in 0..n {
                for most in [1, 4, 9] {
                    let first = first_row(at, n, most.min(n));
                    assert!(first <= at && at < first + most, "{at} of {n}, {most} shown from {first}");
                    assert!(first + most.min(n) <= n);
                }
            }
        }
    }
}
