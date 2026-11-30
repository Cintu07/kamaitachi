//! The settings page, at kamaitachi.local/settings. It is a page like any other, laid
//! out by the light engine: sections down the left, the settings of one section on the
//! right, and a box above the sections that finds a setting by its words.
//!
//! Every change is an address under kamaitachi.local/set, which only pages the browser
//! made itself may open. A switch is a link to it. A list is a form, and on these pages
//! a form with `data-auto` goes as soon as something is picked in its list.

use super::prefs::{self, SEARCH};
use super::skin::{self, Skin};
use super::*;

enum Kind {
    Switch,
    List(Vec<(String, String)>),
    Themes,
    Accents,
}

struct Row {
    key: &'static str,
    title: &'static str,
    detail: &'static str,
    kind: Kind,
}

fn list(v: &[(&str, &str)]) -> Kind {
    Kind::List(v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect())
}

fn row(key: &'static str, title: &'static str, detail: &'static str, kind: Kind) -> Row {
    Row { key, title, detail, kind }
}

/// (id, name, rows)
fn sections() -> Vec<(&'static str, &'static str, Vec<Row>)> {
    let engines = Kind::List(SEARCH.iter().enumerate().map(|(i, e)| (i.to_string(), e.0.to_string())).collect());
    let skies = Kind::List(std::iter::once(("0".to_string(), "Your picture, or plain".to_string())).chain(super::colour::SKIES.iter().enumerate().map(|(i, s)| ((i + 1).to_string(), s.0.to_string()))).collect());
    vec![
        (
            "look",
            "Appearance",
            vec![
                row("theme", "Theme", "", Kind::Themes),
                row("accent", "Accent", "The colour of focus, selection and pages loading", Kind::Accents),
                row("home", "New tab background", "Or drop a picture on the window and choose Your picture", skies),
                row("glass", "Glass", "See what is behind the window, blurred, through the tabs and the frame", Kind::Switch),
                row("tint", "Transparency", "How much of the marble lies on the glass", list(&[("30", "Clear"), ("45", "Light"), ("60", "Frosted"), ("80", "Nearly solid")])),
                row("side", "Tabs", "Down the side of the page or across its top. Ctrl+Shift+S moves them", list(&[("left", "On the left"), ("right", "On the right"), ("top", "Across the top")])),
                row("column", "Column width", "Ctrl+S puts the column away", list(&[("200", "Narrow"), ("232", "Normal"), ("280", "Wide"), ("340", "Wider")])),
                row("autohide", "Hide the column until the mouse reaches the edge", "The page takes the whole window, and the tabs slide out over it", Kind::Switch),
                row("darken", "Darken pages that stay light", "In Night, pages with no dark look of their own are darkened too", Kind::Switch),
                row("bar", "Address bar above the page", "Back, forward, reload and the address in a bar of their own", Kind::Switch),
                row("icons", "Only letters in the column", "A narrow column with each tab's letter. Rest on one to see its name", Kind::Switch),
                row("title_bar", "Windows' title bar", "Off, the tabs reach the top of the window and its buttons sit beside them", Kind::Switch),
                row("roomy", "Roomier tabs", "Taller rows and larger titles in the column", Kind::Switch),
                row("card", "The page as a card", "A little room around the page, with rounded corners", Kind::Switch),
                row("address", "Always show the address", "At the top of the column. Off, Ctrl+L brings it up", Kind::Switch),
                row("loading_line", "Loading line", "A thin line along the top of a page while it loads", Kind::Switch),
                row("read_fill", "Show how far you have read", "The tab you are on fills as you read down its page", Kind::Switch),
                row("dim_sleeping", "Dim sleeping tabs", "A tab that has let its page go fades until you go to it", Kind::Switch),
                row("tab_numbers", "Tab numbers while Ctrl is held", "Which tab each Ctrl+1 to Ctrl+9 picks", Kind::Switch),
                row("contrast", "High contrast text", "Tab titles in full black or white, instead of grey", Kind::Switch),
                row("veins", "Marble veins", "Faint veins through the marble, when it is not glass", Kind::Switch),
            ],
        ),
        (
            "tabs",
            "Tabs",
            vec![
                row("restore", "Bring back last time's tabs", "Each one loads only when you go to it", Kind::Switch),
                row("sleep_after", "Sleep tabs you aren't using", "A resting tab lets its page go and comes back where you left it", list(&[("0", "Never"), ("10", "After 10 minutes"), ("30", "After 30 minutes"), ("60", "After an hour")])),
                row("close_after", "Close tabs you leave alone", "Ctrl+Shift+T brings one back", list(&[("0", "Never"), ("12", "After 12 hours"), ("24", "After a day"), ("168", "After a week")])),
                row("close_goes_back", "Closing a tab goes back to the one before", "Off, you land on the tab beside it", Kind::Switch),
                row("keep_window", "Keep the window when its last tab closes", "Off, closing the last tab closes the window", Kind::Switch),
                row("recent", "Ctrl+Tab goes by most recent", "Off, it goes down the column. Ctrl+Page Down always does", Kind::Switch),
                row("beside", "Links open beside their page", "A link opened in a new tab goes right after the tab it came from", Kind::Switch),
            ],
        ),
        (
            "browsing",
            "Browsing",
            vec![
                row("search", "Search with", "Where words typed in the address field go", engines),
                row("zoom", "Page zoom", "Where every page starts. Ctrl+ and Ctrl- change it", list(&[("90", "90%"), ("100", "100%"), ("110", "110%"), ("125", "125%"), ("150", "150%")])),
                row("anywhere", "Address field from any program", "Ctrl+Shift+Space brings the browser up with the field ready, while it is running", Kind::Switch),
                row("smooth", "Smooth scrolling", "Each notch of the wheel glides over a few frames instead of jumping", Kind::Switch),
                row("backspace_back", "Backspace goes back", "As older browsers did", Kind::Switch),
            ],
        ),
        (
            "privacy",
            "Privacy",
            vec![
                row("block_ads", "Block ads and trackers", "Stopped before they load, in both engines", Kind::Switch),
                row("clean_links", "Remove click trackers from links", "Takes codes like utm_source, gclid and fbclid out of addresses", Kind::Switch),
                row("gpc", "Tell sites not to sell or share your data", "Sends Global Privacy Control with every page", Kind::Switch),
                row("passwords", "Offer to keep passwords", "After you sign in. Ctrl+Alt+L lists the ones kept", Kind::Switch),
            ],
        ),
    ]
}

/// Sections the window makes itself, because what is in them changes.
const MADE: [&str; 3] = ["extensions", "profiles", "sync"];

/// The glyph in the small tile beside a setting, from the Windows icon font.
fn glyph(key: &str) -> char {
    match key {
        "theme" => '\u{E706}',
        "accent" | "veins" => '\u{E790}',
        "glass" | "tint" => '\u{E81E}',
        "side" | "column" => '\u{E8A9}',
        "autohide" | "contrast" => '\u{E890}',
        "darken" | "dim_sleeping" | "sleep_after" => '\u{E708}',
        "roomy" => '\u{E8FD}',
        "bar" => '\u{E774}',
        "icons" => '\u{E8C1}',
        "home" => '\u{E706}',
        "recent" => '\u{E823}',
        "anywhere" => '\u{E721}',
        "profile" | "profiles" => '\u{E77B}',
        "sync" => '\u{E895}',
        "title_bar" => '\u{E737}',
        "card" => '\u{E7C3}',
        "address" => '\u{E774}',
        "loading_line" => '\u{E72C}',
        "read_fill" => '\u{E8A5}',
        "tab_numbers" => '\u{E8C1}',
        "restore" => '\u{E7A7}',
        "close_after" => '\u{E823}',
        "close_goes_back" | "backspace_back" => '\u{E72B}',
        "keep_window" => '\u{E8A7}',
        "beside" | "clean_links" => '\u{E71B}',
        "search" => '\u{E721}',
        "zoom" => '\u{E71E}',
        "smooth" => '\u{E8CB}',
        "block_ads" => '\u{E72E}',
        "gpc" => '\u{E8D7}',
        "passwords" => '\u{E8D7}',
        "cookies" => '\u{E77B}',
        "import" => '\u{E896}',
        "extensions" | "extension" => '\u{EA86}',
        // sections
        "look" => '\u{E790}',
        "tabs" => '\u{E8A9}',
        "browsing" => '\u{E774}',
        "privacy" => '\u{E72E}',
        _ => '\u{E765}',
    }
}

/// A setting's tile, its words, and its control, as one line of a card.
pub(super) fn line(key: &str, title: &str, detail: &str, control: &str) -> String {
    let detail = if detail.is_empty() { String::new() } else { format!("<span>{}</span>", esc(detail)) };
    format!("<div class=row><i class=g>{}</i><div class=t><b>{}</b>{detail}</div><div class=cs>{control}</div></div>", glyph(key), esc(title))
}

/// The keys, listed so the find box can find them too.
const KEYS: &[(&str, &str)] = &[
    ("Ctrl+L or Ctrl+K", "go somewhere, or to an open tab"),
    ("Ctrl+T, Ctrl+W", "new tab, close tab"),
    ("Ctrl+Shift+T", "open the last closed tab again"),
    ("Ctrl+Tab", "the tab you used before. Hold Ctrl for the list"),
    ("Ctrl+Page Up and Down, Ctrl+1 to 9", "tabs in the column's order, a tab by number"),
    ("Ctrl+Shift+[ and ]", "the tab before, the tab after"),
    ("Ctrl+Alt+N", "a new tab side by side with this page"),
    ("Ctrl+Alt+L", "the passwords kept"),
    ("Ctrl+Shift+X", "a picture of what you see, kept in Downloads and copied"),
    ("Ctrl+Alt+X", "a picture of the whole page, kept in Downloads"),
    ("Alt+1 to 9", "go to another space"),
    ("Ctrl+Alt+Left and Right", "from one page of a pair to the other"),
    ("Ctrl+S", "put the column of tabs away, or bring it back"),
    ("Ctrl+Shift+S", "tabs across the top, or down the side"),
    ("Ctrl+Shift+E", "this site in the other engine"),
    ("Ctrl+Shift+H", "hide a box on this site for good"),
    ("Ctrl+Shift+U", "what is hidden on this site, and bring it back"),
    ("Ctrl+Shift+P", "float the video above every window"),
    ("Ctrl+Shift+R", "reading view"),
    ("Ctrl+M", "mute a page in Chromium"),
    ("Ctrl+F", "find on this page"),
    ("Shift+click a link", "peek at it in a card over the page"),
    ("Right-click a tab", "pin, rename, keep the site awake, allow its ads, close others"),
    ("Ctrl+Shift+C, Ctrl+Shift+V", "copy the address, paste an address and go"),
    ("Ctrl+Z", "open the last closed tab again"),
    ("Ctrl+D", "bookmark this page"),
    ("Ctrl+H", "history"),
    ("Ctrl+Shift+O", "bookmarks"),
    ("Ctrl+J", "downloads"),
    ("Ctrl+,", "these settings"),
];

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn hex(c: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn set_link(key: &str, value: &str, section: &str) -> String {
    format!("https://kamaitachi.local/set?{key}={value}&amp;s={section}")
}

/// A small picture of the window in one theme: the column, three tab lines, and the card.
fn theme_card(value: &str, name: &str, look: (Rgba, Rgba, Rgba), on: bool, section: &str) -> String {
    let (frame, card, line) = look;
    let inner = format!(
        "<div class=mini style=\"background:{f}\"><div class=mc><i style=\"background:{l}\"></i><i style=\"background:{l};width:60%\"></i><i style=\"background:{l};width:75%\"></i></div><div class=mk style=\"background:{c}\"></div></div><span>{name}</span>",
        f = hex(frame),
        c = hex(card),
        l = hex(line),
    );
    if on {
        format!("<div class=\"theme on\">{inner}</div>")
    } else {
        format!("<a class=theme href=\"{}\">{inner}</a>", set_link("theme", value, section))
    }
}

fn control(r: &Row, p: &prefs::Prefs, s: &Skin, section: &str) -> String {
    let now = p.value(r.key);
    match &r.kind {
        Kind::Switch => {
            let on = now == "on";
            format!("<a class=\"sw{}\" href=\"{}\"><i></i></a>", if on { " on" } else { "" }, set_link(r.key, if on { "off" } else { "on" }, section))
        }
        Kind::List(choices) => {
            let opts: String = choices.iter().map(|(v, l)| format!("<option value=\"{v}\"{}>{}</option>", if *v == now { " selected" } else { "" }, esc(l))).collect();
            format!("<form action=\"https://kamaitachi.local/set\" data-auto><input type=hidden name=s value={section}><select name={}>{opts}</select></form>", r.key)
        }
        Kind::Accents => skin::accents()
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let c = hex(if s.light { a.1 } else { a.2 });
                if i.to_string() == now {
                    format!("<b class=\"dot on\" style=\"border-color:{c}\"><i style=\"background:{c}\"></i></b>")
                } else {
                    format!("<a class=dot href=\"{}\"><i style=\"background:{c}\"></i></a>", set_link("accent", &i.to_string(), section))
                }
            })
            .collect(),
        Kind::Themes => String::new(),
    }
}

/// The page: one section, or everything that matches `find`.
pub(super) fn html(find: &str, section: &str, extensions: &str) -> String {
    let s = sk();
    let p = prefs::get();
    let q = find.trim().to_lowercase();
    let all = sections();
    let section = if all.iter().any(|x| x.0 == section) || section == "keys" || MADE.contains(&section) { section } else { "look" };
    let matches = |t: &str, d: &str| q.split_whitespace().all(|w| t.to_lowercase().contains(w) || d.to_lowercase().contains(w));
    let mut nav = String::new();
    for (id, name) in all.iter().map(|x| (x.0, x.1)).chain([("extensions", "Extensions"), ("profiles", "Profiles"), ("sync", "Sync"), ("keys", "Keys")]) {
        let g = glyph(id);
        if q.is_empty() && id == section {
            nav.push_str(&format!("<b class=nav><i class=ng>{g}</i>{name}</b>"));
        } else {
            nav.push_str(&format!("<a class=nav href=\"https://kamaitachi.local/settings?s={id}\"><i class=ng>{g}</i>{name}</a>"));
        }
    }
    let mut body = String::new();
    for (id, name, rows) in &all {
        let wanted = |r: &&Row| {
            if q.is_empty() {
                return *id == section;
            }
            matches(r.title, r.detail) || (r.key == "search" && matches("search engine google bing duckduckgo", "")) || (r.key == "theme" && matches("theme light dark night marble", ""))
        };
        let rows: Vec<&Row> = rows.iter().filter(wanted).collect();
        if rows.is_empty() {
            continue;
        }
        body.push_str(&format!("<h2>{name}</h2><div class=card>"));
        for r in rows {
            if let Kind::Themes = r.kind {
                let now = p.value("theme");
                // every look, four to a line, then Like Windows
                let mut cards: Vec<String> = super::colour::LOOKS.iter().enumerate().map(|(i, lk)| theme_card(lk.key, lk.name, skin::preview_look(i), now == lk.key, id)).collect();
                cards.push(theme_card("system", "Like Windows", skin::preview(s.light), now == "system", id));
                for line in cards.chunks(4) {
                    body.push_str("<div class=themes>");
                    for c in line {
                        body.push_str(c);
                    }
                    // an unfilled line keeps its cards the same width as the others
                    for _ in line.len()..4 {
                        body.push_str("<div class=theme></div>");
                    }
                    body.push_str("</div>");
                }
                continue;
            }
            body.push_str(&line(r.key, r.title, r.detail, &control(r, &p, &s, id)));
        }
        body.push_str("</div>");
    }
    if (q.is_empty() && MADE.contains(&section)) || (!q.is_empty() && matches("extensions chrome add-ons plugins", "")) {
        body.push_str(extensions);
    }
    let keys: Vec<&(&str, &str)> = KEYS.iter().filter(|(k, d)| if q.is_empty() { section == "keys" } else { matches(k, d) }).collect();
    if !keys.is_empty() {
        body.push_str("<h2>Keys</h2><div class=card>");
        for (k, d) in keys {
            let d = d[..1].to_uppercase() + &d[1..];
            body.push_str(&line("keys", &d, "", &format!("<span class=k>{}</span>", esc(k))));
        }
        body.push_str("</div>");
    }
    let from = super::import::found();
    if !from.is_empty() && ((q.is_empty() && section == "browsing") || (!q.is_empty() && matches("import bring bookmarks chrome edge brave opera vivaldi", ""))) {
        body.push_str("<h2>From another browser</h2><div class=card>");
        for b in from {
            body.push_str(&line("import", &format!("Bookmarks from {b}"), "All of its profiles, without the folders. Ones you already have are skipped", &format!("<a class=btn href=\"https://kamaitachi.local/import?from={b}\">Bring them in</a>")));
        }
        body.push_str("</div>");
    }
    if (q.is_empty() && section == "privacy") || (!q.is_empty() && matches("cookies sign-ins sign out forget clear", "")) {
        let kept = crate::net::cookies::sites();
        let detail = format!("Kept for {kept} site{}. Chromium keeps its own", if kept == 1 { "" } else { "s" });
        body.push_str("<h2>Sign-ins</h2><div class=card>");
        body.push_str(&line("cookies", "Cookies and site storage", &detail, "<a class=btn href=\"https://kamaitachi.local/sitedata\">See each site</a>"));
        body.push_str(&line("passwords", "Passwords", "Kept in Windows Credential Manager. Ctrl+Alt+L", "<a class=btn href=\"https://kamaitachi.local/passwords\">See them</a>"));
        body.push_str("</div>");
    }
    if body.is_empty() {
        body = format!("<p class=none>No setting has \u{201c}{}\u{201d} in it.</p>", esc(find.trim()));
    }
    let on_accent = hex(super::colour::on_accent(s.light));
    format!(
        r#"<!doctype html><html><head><title>Settings</title><style>
html {{ background: {page}; color: {text}; font-family: "Inter", "Segoe UI", sans-serif; font-size: 13px; }}
body {{ margin: 0; }}
.wrap {{ display: flex; max-width: 860px; margin: 0 auto; padding: 36px 28px 90px; }}
aside {{ flex: 0 0 200px; margin-right: 32px; padding: 8px; background: {rail}; border-radius: 12px; align-self: flex-start; }}
main {{ flex: 1 1 auto; min-width: 0; }}
h1 {{ font-family: "Cinzel", Georgia, serif; font-weight: 400; font-size: 17px; letter-spacing: 1.5px; margin: 8px 0 14px 10px; }}
form {{ margin: 0; }}
aside input {{ width: 100%; box-sizing: border-box; font-size: 12.5px; padding: 6px 9px; border: 1px solid {line}; border-radius: 8px; background: {field}; color: {text}; margin-bottom: 10px; }}
.nav {{ display: block; height: 30px; line-height: 30px; padding: 0 10px; margin: 0 0 2px; border-radius: 8px; color: {muted}; text-decoration: none; font-weight: 400; border: 1px solid transparent; }}
b.nav {{ background: {field}; color: {text}; font-weight: 500; border-color: {line}; }}
.ng {{ display: inline-block; width: 16px; margin-right: 9px; font-family: "Segoe Fluent Icons", "Segoe MDL2 Assets"; font-style: normal; font-size: 12px; }}
h2 {{ font-size: 13px; font-weight: 600; color: {text}; margin: 6px 0 10px 2px; }}
.gap {{ height: 26px; }}
.card {{ background: {field}; border: 1px solid {line}; border-radius: 11px; }}
.row {{ display: flex; align-items: center; padding: 10px 14px; border-top: 1px solid {line}; }}
.card .row:first-child {{ border-top: 0; }}
.g {{ flex: 0 0 26px; height: 26px; line-height: 26px; margin-right: 12px; text-align: center; border-radius: 7px; background: {wash}; color: {glyph}; font-family: "Segoe Fluent Icons", "Segoe MDL2 Assets"; font-style: normal; font-size: 12px; }}
.t {{ flex: 1 1 auto; padding-right: 18px; }}
.t b {{ display: block; font-weight: 400; font-size: 13px; }}
.t span {{ display: block; font-size: 11.5px; color: {muted}; margin-top: 2px; }}
.cs {{ flex: 0 0 auto; text-align: right; }}
select {{ font-size: 12.5px; padding: 4px 9px; border: 1px solid {line}; border-radius: 7px; background: {field}; color: {text}; }}
.sw {{ display: inline-block; width: 34px; height: 20px; border-radius: 10px; background: {off}; }}
.sw i {{ display: block; width: 16px; height: 16px; border-radius: 8px; background: {knob}; margin: 2px; }}
.sw.on {{ background: {accent}; }}
.sw.on i {{ margin-left: 16px; background: {on_accent}; }}
.dot {{ display: inline-block; width: 16px; height: 16px; padding: 2px; margin-left: 5px; border: 2px solid {field}; border-radius: 12px; }}
.dot i {{ display: block; width: 16px; height: 16px; border-radius: 8px; }}
.themes {{ display: flex; align-items: flex-start; padding: 12px 14px 4px; }}
.themes + .row {{ margin-top: 10px; }}
.theme {{ flex: 1 1 0; margin-right: 10px; color: {text}; text-decoration: none; text-align: center; font-size: 12px; }}
.theme:last-child {{ margin-right: 0; }}
.mini {{ display: flex; height: 64px; border-radius: 9px; border: 2px solid {line}; margin-bottom: 6px; }}
.theme.on .mini {{ border-color: {accent}; }}
.theme.on span {{ font-weight: 500; }}
.mc {{ width: 30%; padding: 10px 0 0 7px; }}
.mc i {{ display: block; height: 4px; width: 85%; border-radius: 2px; margin-bottom: 5px; }}
.mk {{ flex: 1 1 auto; margin: 5px 5px 5px 0; border-radius: 5px; }}
.k {{ font-size: 11.5px; color: {muted}; padding: 2px 7px; border: 1px solid {line}; border-radius: 5px; }}
.paste {{ width: 100%; box-sizing: border-box; margin-top: 10px; font-size: 12.5px; padding: 7px 10px; border: 1px solid {line}; border-radius: 8px; background: {page}; color: {text}; }}
.cs .sw {{ margin-left: 8px; vertical-align: middle; }}
.btn {{ display: inline-block; font-size: 12.5px; padding: 5px 11px; border: 1px solid {line}; border-radius: 7px; color: {text}; text-decoration: none; }}
.none {{ color: {muted}; }}
</style></head><body><div class=wrap><aside><h1>Settings</h1><form action="https://kamaitachi.local/settings"><input name=q value="{find}" placeholder="Find a setting"></form>{nav}</aside><main>{body}</main></div></body></html>"#,
        field = hex(s.field),
        page = hex(super::design::page_ground()),
        text = hex(s.text),
        muted = hex(s.muted),
        line = hex(s.hairline),
        wash = hex(super::design::mix(s.field, s.wash, 0.8)),
        rail = hex(super::design::mix(super::design::page_ground(), s.wash, 0.45)),
        glyph = hex(super::design::mix(s.field, s.text, 0.78)),
        off = hex(super::design::mix(s.field, s.faint, 0.75)),
        accent = hex(s.accent),
        knob = if s.light { "#ffffff" } else { "#cfd3da" },
        find = esc(find),
    )
    .replace("</div><h2>", "</div><div class=gap></div><h2>")
}

impl App {
    /// Shows the settings in tab `i`: a section, or what matches `find`.
    pub(super) fn show_settings(&mut self, i: usize, find: &str, section: &str, push: bool) {
        let t = &mut self.tabs[i];
        if push && !t.url.is_empty() && !t.url.starts_with(SETTINGS) {
            t.back.push((t.url.clone(), t.scroll));
            t.fwd.clear();
        }
        let same = t.url.starts_with(SETTINGS) && t.url.contains(&format!("s={section}"));
        let keep = if same { t.scroll } else { 0.0 };
        t.full_mode = false;
        t.url = if find.is_empty() { format!("{SETTINGS}?s={section}") } else { format!("{SETTINGS}?q={}", crate::url::encode(find)) };
        let ext = match section {
            "profiles" => self.profiles_html(),
            "sync" => self.sync_html(),
            _ => self.extensions_html(),
        };
        self.show_html(i, &html(find, section, &ext), "Settings");
        let t = &mut self.tabs[i];
        t.scroll = keep;
        t.target = keep;
    }

    /// Takes in changes from the settings page, `key=value&...`, and says which section
    /// they came from.
    pub(super) fn take_setting(&mut self, query: &str) -> String {
        let mut section = String::from("look");
        let mut changed = false;
        for pair in query.split('&') {
            let Some((k, v)) = pair.split_once('=') else { continue };
            let v = crate::url::percent_decode(v);
            if k == "s" {
                section = v;
            } else {
                changed |= prefs::set(k, &v);
            }
        }
        if changed {
            self.apply_prefs();
        }
        section
    }

    /// Puts the settings into effect.
    pub(super) fn apply_prefs(&mut self) {
        let p = prefs::get();
        super::window::frame(self.hwnd);
        self.anywhere_key();
        skin::refresh();
        crate::url::set_search(SEARCH[p.search].1);
        crate::web::block::set_on(p.block_ads);
        crate::web::load::set_gpc(p.gpc);
        self.frame_colors();
        self.wall = None;
        self.wall_checked = false;
        if self.tabs.is_empty() {
            return;
        }
        self.sync_size();
        self.relayout_due = true;
        self.relayout();
        self.update_views();
    }

    /// The window's own title bar in the marble's colour, dark when the look is, and
    /// the glass behind the whole window when it is on.
    pub(super) fn frame_colors(&self) {
        use windows::Win32::UI::Controls::MARGINS;
        let mut s = sk();
        s.frame = self.frame_colour();
        let glass = s.frame[3] < 255;
        unsafe {
            // Acrylic: Windows blurs what is behind the window and shows it through every
            // pixel the window leaves see-through. The frame has to reach into the client
            // area for that, which -1 margins do
            let m = if glass { MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 } } else { MARGINS::default() };
            let _ = DwmExtendFrameIntoClientArea(self.hwnd, &m);
            let kind = if glass { DWMSBT_TRANSIENTWINDOW } else { DWMSBT_AUTO };
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &kind as *const _ as *const _, 4);
        }
        let dark: BOOL = (!s.light).into();
        // DWMWA_COLOR_NONE lets the glass show in the title bar too
        let cap = if glass { COLORREF(0xFFFF_FFFE) } else { COLORREF((s.frame[0] as u32) | (s.frame[1] as u32) << 8 | (s.frame[2] as u32) << 16) };
        let text = COLORREF((s.muted[0] as u32) | (s.muted[1] as u32) << 8 | (s.muted[2] as u32) << 16);
        unsafe {
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const BOOL as *const _, 4);
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_CAPTION_COLOR, &cap as *const COLORREF as *const _, 4);
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_TEXT_COLOR, &text as *const COLORREF as *const _, 4);
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_BORDER_COLOR, &cap as *const COLORREF as *const _, 4);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_or_what_matches() {
        let look = html("", "look", "");
        assert!(look.contains("Roomier tabs") && !look.contains("Search with"));
        assert!(look.contains("class=\"theme on\"") && look.contains("<select name=side>"));
        let found = html("zoom", "look", "");
        assert!(found.contains("Page zoom") && !found.contains("Roomier tabs"));
        assert!(html("google", "look", "").contains("Search with"));
        assert!(html("dark", "tabs", "").contains("class=themes"));
        assert!(html("weasel stamps", "look", "").contains("No setting has"));
        assert!(html("", "nonsense", "").contains("Roomier tabs"));
    }
}
