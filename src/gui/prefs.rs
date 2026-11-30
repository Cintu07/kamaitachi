//! Everything you can change about kamaitachi, kept in %APPDATA%\hayate\settings.txt as
//! one `name = value` a line. A line it does not know is kept as it is, so an older
//! version never throws away what a newer one wrote.

use std::cell::{Cell, RefCell};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Light,
    Dark,
    /// whatever Windows is set to
    System,
    /// one of colour::LOOKS beyond marble and night
    Look(usize),
}

/// Where the tabs go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left,
    Right,
    /// across the top, above the page
    Top,
}

#[derive(Clone, Copy, Debug)]
pub struct Prefs {
    pub theme: Theme,
    /// index into colour::ACCENT_HUES
    pub accent: usize,
    pub side: Side,
    /// css px
    pub column: f32,
    pub roomy: bool,
    pub card: bool,
    pub address: bool,
    pub loading_line: bool,
    /// faint veins in the marble of the column
    pub veins: bool,
    pub contrast: bool,
    /// the welcome has been shown
    pub welcomed: bool,
    /// the window stays open on a new tab when its last tab closes
    pub keep_window: bool,
    /// the column stays out of the way until the mouse reaches its edge of the window
    pub autohide: bool,
    /// pages with no dark look of their own are darkened in Night
    pub darken: bool,
    /// the column and the frame are glass: what is behind the window shows through, blurred
    pub glass: bool,
    /// how much of the marble's colour lies on the glass, in percent
    pub tint: u32,
    /// each tab fills in as you read down its page
    pub read_fill: bool,
    pub dim_sleeping: bool,
    pub tab_numbers: bool,
    /// index into SEARCH
    pub search: usize,
    /// minutes before a tab you are not using lets its page go; 0 never
    pub sleep_after: u32,
    /// hours before a tab you have not looked at is closed; 0 never
    pub close_after: u32,
    pub restore: bool,
    pub close_goes_back: bool,
    pub beside: bool,
    pub backspace_back: bool,
    pub smooth: bool,
    pub block_ads: bool,
    pub clean_links: bool,
    pub gpc: bool,
    /// offer to keep passwords, in both engines
    pub passwords: bool,
    /// back, forward, reload and the address in a bar above the page
    pub bar: bool,
    /// the column shows only each tab's letter
    pub icons: bool,
    /// Ctrl+Tab goes through tabs by when you last used them
    pub recent: bool,
    /// Ctrl+Shift+Space brings the address field up from any program
    pub anywhere: bool,
    /// Windows draws its own title bar above the window
    pub title_bar: bool,
    /// percent
    pub zoom: u32,
    /// what is behind the new tab: 0 your picture or nothing, then colour::SKIES
    pub home: usize,
}

/// (name in the settings, the address a search goes to, with %s for the words)
pub const SEARCH: [(&str, &str); 7] = [
    ("DuckDuckGo Lite", "https://lite.duckduckgo.com/lite/?q=%s"),
    ("DuckDuckGo", "https://duckduckgo.com/?q=%s"),
    ("Google", "https://www.google.com/search?q=%s"),
    ("Bing", "https://www.bing.com/search?q=%s"),
    ("Brave Search", "https://search.brave.com/search?q=%s"),
    ("Startpage", "https://www.startpage.com/do/search?q=%s"),
    ("Kagi", "https://kagi.com/search?q=%s"),
];

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs {
            theme: Theme::Light,
            accent: 0,
            side: Side::Left,
            column: 232.0,
            roomy: false,
            card: true,
            address: true,
            loading_line: true,
            veins: true,
            contrast: false,
            welcomed: false,
            keep_window: false,
            autohide: false,
            darken: true,
            glass: true,
            tint: 60,
            read_fill: true,
            dim_sleeping: true,
            tab_numbers: true,
            search: 0,
            sleep_after: 30,
            close_after: 0,
            restore: true,
            close_goes_back: true,
            beside: true,
            backspace_back: false,
            smooth: true,
            block_ads: true,
            clean_links: true,
            gpc: true,
            passwords: true,
            bar: false,
            icons: false,
            recent: true,
            anywhere: false,
            title_bar: false,
            zoom: 100,
            home: 0,
        }
    }
}

fn file() -> std::path::PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    std::path::Path::new(&base).join("hayate").join("settings.txt")
}

thread_local! {
    static PREFS: Cell<Prefs> = Cell::new(Prefs::default());
    /// the file as it was read, so lines this version does not know are written back
    static LINES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The settings now.
pub fn get() -> Prefs {
    PREFS.with(|p| p.get())
}

/// Reads the settings file. Call once, at start.
pub fn load() {
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut p = Prefs::default();
    for l in &lines {
        if let Some((k, v)) = l.split_once('=') {
            p.apply(k.trim(), v.trim());
        }
    }
    PREFS.with(|c| c.set(p));
    LINES.with(|l| *l.borrow_mut() = lines);
}

/// Changes one setting and writes the file. Returns whether the name and value made
/// sense.
pub fn set(key: &str, value: &str) -> bool {
    let mut p = get();
    if !p.apply(key, value) {
        return false;
    }
    PREFS.with(|c| c.set(p));
    LINES.with(|l| {
        let mut lines = l.borrow_mut();
        let line = format!("{key} = {value}");
        match lines.iter_mut().find(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == key)) {
            Some(l) => *l = line,
            None => lines.push(line),
        }
        let _ = std::fs::write(file(), lines.join("\n") + "\n");
    });
    true
}

fn flag(v: &str) -> Option<bool> {
    match v {
        "on" | "true" | "1" | "yes" => Some(true),
        "off" | "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

impl Prefs {
    /// The value of a setting as the settings page and the file write it.
    pub fn value(&self, key: &str) -> String {
        let on = |b: bool| if b { "on" } else { "off" }.to_string();
        match key {
            "theme" => match self.theme {
                Theme::Light => "light",
                Theme::Dark => "dark",
                Theme::System => "system",
                Theme::Look(i) => super::colour::LOOKS[i].key,
            }
            .into(),
            "accent" => self.accent.to_string(),
            "side" => match self.side {
                Side::Left => "left",
                Side::Right => "right",
                Side::Top => "top",
            }
            .into(),
            "column" => format!("{:.0}", self.column),
            "search" => self.search.to_string(),
            "sleep_after" => self.sleep_after.to_string(),
            "close_after" => self.close_after.to_string(),
            "zoom" => self.zoom.to_string(),
            "home" => self.home.to_string(),
            "tint" => self.tint.to_string(),
            k => on(self.flag(k).unwrap_or(false)),
        }
    }

    fn flag(&self, key: &str) -> Option<bool> {
        Some(match key {
            "roomy" => self.roomy,
            "card" => self.card,
            "address" => self.address,
            "loading_line" => self.loading_line,
            "veins" => self.veins,
            "contrast" => self.contrast,
            "welcomed" => self.welcomed,
            "keep_window" => self.keep_window,
            "autohide" => self.autohide,
            "darken" => self.darken,
            "glass" => self.glass,
            "read_fill" => self.read_fill,
            "dim_sleeping" => self.dim_sleeping,
            "tab_numbers" => self.tab_numbers,
            "restore" => self.restore,
            "close_goes_back" => self.close_goes_back,
            "beside" => self.beside,
            "backspace_back" => self.backspace_back,
            "smooth" => self.smooth,
            "block_ads" => self.block_ads,
            "clean_links" => self.clean_links,
            "gpc" => self.gpc,
            "passwords" => self.passwords,
            "bar" => self.bar,
            "icons" => self.icons,
            "recent" => self.recent,
            "anywhere" => self.anywhere,
            "title_bar" => self.title_bar,
            _ => return None,
        })
    }

    fn apply(&mut self, key: &str, v: &str) -> bool {
        let num = v.parse::<u32>().ok();
        match key {
            "theme" => {
                self.theme = match v {
                    "light" => Theme::Light,
                    "dark" => Theme::Dark,
                    "system" => Theme::System,
                    k => match super::colour::look_index(k) {
                        Some(i) => Theme::Look(i),
                        None => return false,
                    },
                }
            }
            "accent" => match num.filter(|n| (*n as usize) < super::colour::ACCENT_HUES.len()) {
                Some(n) => self.accent = n as usize,
                None => return false,
            },
            "side" => {
                self.side = match v {
                    "left" => Side::Left,
                    "right" => Side::Right,
                    "top" => Side::Top,
                    _ => return false,
                }
            }
            "column" => match num.filter(|n| (176..=440).contains(n)) {
                Some(n) => self.column = n as f32,
                None => return false,
            },
            "search" => match num.filter(|n| (*n as usize) < SEARCH.len()) {
                Some(n) => self.search = n as usize,
                None => return false,
            },
            "sleep_after" => match num {
                Some(n) => self.sleep_after = n,
                None => return false,
            },
            "close_after" => match num {
                Some(n) => self.close_after = n,
                None => return false,
            },
            "home" => match num.filter(|n| *n as usize <= super::colour::SKIES.len()) {
                Some(n) => self.home = n as usize,
                None => return false,
            },
            "tint" => match num.filter(|n| (20..=95).contains(n)) {
                Some(n) => self.tint = n,
                None => return false,
            },
            "zoom" => match num.filter(|n| (50..=300).contains(n)) {
                Some(n) => self.zoom = n,
                None => return false,
            },
            k => {
                let Some(b) = flag(v) else { return false };
                let slot = match k {
                    "roomy" => &mut self.roomy,
                    "card" => &mut self.card,
                    "address" => &mut self.address,
                    "loading_line" => &mut self.loading_line,
                    "veins" => &mut self.veins,
                    "contrast" => &mut self.contrast,
                    "welcomed" => &mut self.welcomed,
                    "keep_window" => &mut self.keep_window,
                    "autohide" => &mut self.autohide,
                    "darken" => &mut self.darken,
                    "glass" => &mut self.glass,
                    "read_fill" => &mut self.read_fill,
                    "dim_sleeping" => &mut self.dim_sleeping,
                    "tab_numbers" => &mut self.tab_numbers,
                    "restore" => &mut self.restore,
                    "close_goes_back" => &mut self.close_goes_back,
                    "beside" => &mut self.beside,
                    "backspace_back" => &mut self.backspace_back,
                    "smooth" => &mut self.smooth,
                    "block_ads" => &mut self.block_ads,
                    "clean_links" => &mut self.clean_links,
                    "gpc" => &mut self.gpc,
                    "passwords" => &mut self.passwords,
                    "bar" => &mut self.bar,
                    "icons" => &mut self.icons,
                    "recent" => &mut self.recent,
                    "anywhere" => &mut self.anywhere,
                    "title_bar" => &mut self.title_bar,
                    _ => return false,
                };
                *slot = b;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_go_in_and_come_back_out() {
        let mut p = Prefs::default();
        for (k, v) in [("theme", "dark"), ("accent", "2"), ("column", "280"), ("roomy", "on"), ("search", "3"), ("zoom", "125"), ("side", "right")] {
            assert!(p.apply(k, v), "{k}");
            assert_eq!(p.value(k), v);
        }
        for (k, v) in [("theme", "pink"), ("column", "9000"), ("roomy", "maybe"), ("nonsense", "on"), ("search", "99")] {
            assert!(!p.apply(k, v), "{k}={v}");
        }
    }
}
