//! Things you do to one tab or one site: give a tab a name of its own, see what you hid
//! on a site and bring it back, and float a page's video above every window.

use super::*;

impl App {
    /// Whether the address field is naming something rather than going somewhere.
    pub(super) fn naming(&self) -> bool {
        self.renaming.is_some() || self.renaming_space.is_some() || self.renaming_group.is_some()
    }

    // ---- naming a tab ----

    /// Opens the address field to name tab `i`, with its name or title in it.
    pub(super) fn start_rename(&mut self, i: usize) {
        self.pick_tab(i);
        self.focus_addr();
        let now = self.tabs[i].label().to_string();
        self.edit = Edit::new(&now);
        self.edit.select_all();
        self.renaming = Some(self.tabs[i].id);
    }

    /// Enter while naming: the words become the tab's name, and nothing puts the page's
    /// own title back.
    pub(super) fn finish_rename(&mut self) {
        if self.renaming_space.is_some() {
            return self.finish_space_name();
        }
        if self.renaming_group.is_some() {
            return self.finish_group_name();
        }
        let Some(id) = self.renaming.take() else { return };
        let name = self.edit.text().trim().to_string();
        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
            t.name = (!name.is_empty() && name != t.title).then_some(name);
        }
        self.addr_focused = false;
        self.update_title();
        self.session_changed();
    }

    // ---- passwords ----

    pub(super) fn show_passwords(&mut self, i: usize, find: &str, push: bool) {
        let html = self.passwords_html(find);
        let t = &mut self.tabs[i];
        if push && !t.url.is_empty() && !t.url.starts_with("https://kamaitachi.local/passwords") {
            t.back.push((t.url.clone(), t.scroll));
            t.fwd.clear();
        }
        t.full_mode = false;
        t.url = "https://kamaitachi.local/passwords".into();
        self.show_html(i, &html, "Passwords");
    }

    // ---- what is hidden on a site ----

    /// Ctrl+Shift+U: the boxes hidden on the site in front, each with a way back.
    pub(super) fn show_hidden(&mut self) {
        let host = self.tab().host();
        if host.is_empty() || host == "kamaitachi.local" {
            return self.say("nothing hidden here");
        }
        let c = self.cur;
        let t = &mut self.tabs[c];
        t.back.push((t.url.clone(), t.scroll));
        t.fwd.clear();
        self.show_hidden_page(c, &host);
    }

    pub(super) fn show_hidden_page(&mut self, i: usize, host: &str) {
        let list = crate::web::hide::list(host);
        let site = host.trim_start_matches("www.");
        let rows: String = list
            .iter()
            .enumerate()
            .map(|(n, sel)| {
                format!(
                    "<div class=row><i class=g>{}</i><div class=go><b>{}</b><span>hidden with Ctrl+Shift+H</span></div><a class=x href=\"https://kamaitachi.local/unhide?h={}&amp;n={n}\">Show again</a></div>",
                    n + 1,
                    places::esc(&short(sel)),
                    crate::url::encode(host)
                )
            })
            .collect();
        let rows = if rows.is_empty() { format!("<p class=none>Nothing is hidden on {}. Ctrl+Shift+H, then click a box, hides it for good.</p>", places::esc(site)) } else { rows };
        let html = places::page(&format!("Hidden on {site}"), "", "", "", &rows, "");
        let t = &mut self.tabs[i];
        t.full_mode = false;
        t.url = format!("https://kamaitachi.local/hidden?h={}", crate::url::encode(host));
        self.show_html(i, &html, "Hidden");
    }

    // ---- video above everything ----

    /// Ctrl+Shift+P: the page's playing video, or its largest, goes into a small window
    /// that stays above every other. Only Chromium plays video; the light engine has
    /// none to float.
    pub(super) fn float_video(&mut self) {
        let Some(f) = &self.tab().full else { return self.say("videos play in full, Ctrl+Shift+E opens this page there") };
        full::float_video(&f.wv);
    }
}

/// A selector cut down to what a person can read: its last part, and no more than 60
/// letters.
fn short(sel: &str) -> String {
    let last = sel.rsplit(" > ").next().unwrap_or(sel);
    let s = if last.len() < sel.len() { format!("… {last}") } else { sel.to_string() };
    if s.chars().count() > 60 { s.chars().take(59).chain(Some('…')).collect() } else { s }
}
