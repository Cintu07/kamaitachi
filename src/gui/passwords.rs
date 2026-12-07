//! Passwords. Pages Chromium shows use Chromium's own: it offers to save a sign-in and
//! fills it next time, kept encrypted in its profile. Pages the light engine shows use
//! these: when a form with a password in it is sent, a note offers to keep it; it goes
//! into Windows Credential Manager, encrypted for this Windows user, under
//! "kamaitachi:<site>|<name>". Clicking the name or password box of a sign-in form on that
//! site lists the accounts kept for it, and picking one fills both boxes. Nothing is
//! filled without a click.
//!
//! kamaitachi.local/passwords lists them, copies a password, or forgets it.

use super::design::{self, LIST_SHADOW, ROW_RADIUS};
use super::*;
use crate::web::form::{self, Control};
use windows::Win32::Security::Credentials::{CredDeleteW, CredEnumerateW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_ENUMERATE_FLAGS, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC};

/// What every kept password's name starts with. Each profile has its own, and test runs
/// keep theirs apart, so neither ever sees the others.
fn prefix() -> String {
    prefix_of(&crate::profile::key(), super::testing())
}

/// The profile goes after an @ and ends with a colon. Neither can be in its name, so no
/// profile's start is the start of another's.
fn prefix_of(profile: &str, test: bool) -> String {
    let t = if test { "-test" } else { "" };
    if profile.is_empty() { format!("kamaitachi{t}:") } else { format!("kamaitachi{t}@{profile}:") }
}

/// A sign-in that may be kept: where, who, and the password.
pub(super) struct Offer {
    pub host: String,
    pub user: String,
    pub pw: String,
    pub at: Instant,
}

/// The list of accounts open under a box.
pub(super) struct Accounts {
    /// the form's name box and password box
    pub user_node: Option<u32>,
    pub pw_node: u32,
    pub users: Vec<String>,
    /// window css px
    pub r: Rect,
    pub hover: Option<usize>,
}

fn key(host: &str) -> String {
    host.trim_start_matches("www.").to_ascii_lowercase()
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Keeps a password. Returns whether Windows took it.
pub(super) fn save(host: &str, user: &str, pw: &str) -> bool {
    let mut target = wide(&format!("{}{}|{user}", prefix(), key(host)));
    let mut name = wide(user);
    let mut blob: Vec<u8> = pw.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: windows::core::PWSTR(target.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: windows::core::PWSTR(name.as_mut_ptr()),
        ..Default::default()
    };
    let ok = unsafe { CredWriteW(&cred, 0).is_ok() };
    blob.iter_mut().for_each(|b| *b = 0);
    ok
}

/// The password kept for `user` on `host`.
pub(super) fn password(host: &str, user: &str) -> Option<String> {
    let target = wide(&format!("{}{}|{user}", prefix(), key(host)));
    let mut p: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut p).ok()?;
        let c = &*p;
        let units: Vec<u16> = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
        CredFree(p as *const _);
        Some(String::from_utf16_lossy(&units))
    }
}

pub(super) fn forget(host: &str, user: &str) {
    let target = wide(&format!("{}{}|{user}", prefix(), key(host)));
    unsafe {
        let _ = CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None);
    }
}

/// Every account kept, as (site, name), or those of one site. Only names are read;
/// passwords stay in Windows until one is asked for.
pub(super) fn accounts(host: Option<&str>) -> Vec<(String, String)> {
    let filter = wide(&format!("{}*", prefix()));
    let mut n = 0u32;
    let mut list: *mut *mut CREDENTIALW = std::ptr::null_mut();
    let mut out = Vec::new();
    unsafe {
        if CredEnumerateW(PCWSTR(filter.as_ptr()), Some(CRED_ENUMERATE_FLAGS(0)), &mut n, &mut list).is_err() {
            return out;
        }
        for i in 0..n as usize {
            let c = &**list.add(i);
            let t = c.TargetName.to_string().unwrap_or_default();
            if let Some((site, user)) = t.strip_prefix(prefix().as_str()).and_then(|r| r.split_once('|')) {
                out.push((site.to_string(), user.to_string()));
            }
        }
        CredFree(list as *const _);
    }
    if let Some(h) = host {
        let k = key(h);
        out.retain(|(s, _)| *s == k);
    }
    out.sort();
    out
}

/// The sign-in a form holds: its name box and its password box, if it has a password
/// typed in. The name is the last text box before the password.
pub(super) fn login_boxes(dom: &crate::web::dom::Dom, f: u32) -> Option<(Option<u32>, u32)> {
    let in_form: Vec<u32> = (0..dom.nodes.len() as u32).filter(|&n| form::owner(dom, n) == Some(f)).collect();
    let pw = *in_form.iter().find(|&&n| form::control(dom, n) == Some(Control::Password))?;
    let user = in_form.iter().copied().filter(|&n| n < pw && form::control(dom, n) == Some(Control::Text)).rfind(|&n| {
        let ty = dom.attr(n, crate::web::dom::t::type_).unwrap_or("").to_ascii_lowercase();
        !matches!(ty.as_str(), "search" | "number" | "date" | "range" | "color")
    });
    Some((user, pw))
}

impl App {
    /// A form is being sent: if it holds a password this site has none kept for, offer
    /// to keep it once the page has gone.
    pub(super) fn note_login(&mut self, f: u32) {
        let Some(page) = self.tab().page.as_ref() else { return };
        let dom = &page.doc.dom;
        let Some((user, pw)) = login_boxes(dom, f) else { return };
        let pw = form::value(dom, pw);
        let user = user.map(|u| form::value(dom, u)).unwrap_or_default();
        let host = page.doc.url.host.clone();
        if pw.is_empty() || crate::web::sites::has(&host, "nopass") || password(&host, &user).as_deref() == Some(pw.as_str()) {
            return;
        }
        self.offer = Some(Offer { host, user, pw, at: Instant::now() });
    }

    /// A click on a sign-in form's box: the accounts kept for the site, under it.
    pub(super) fn offer_accounts(&mut self, node: u32) {
        let Some(page) = self.tab().page.as_ref() else { return };
        let dom = &page.doc.dom;
        let Some(f) = form::owner(dom, node) else { return };
        let Some((user, pw)) = login_boxes(dom, f) else { return };
        if Some(node) != user && node != pw {
            return;
        }
        let users: Vec<String> = accounts(Some(&page.doc.url.host)).into_iter().map(|a| a.1).collect();
        if users.is_empty() {
            return;
        }
        let Some((_, _, r)) = self.box_of(node) else { return };
        let (ox, oy) = self.page_origin();
        let k = self.k();
        let scroll = self.tab().scroll;
        let x = (ox + r.x * k) / self.scale;
        let y = (oy + (r.y + r.h - scroll) * k) / self.scale + 4.0;
        let w = (r.w * k / self.scale).max(220.0);
        let h = users.len().min(6) as f32 * 34.0 + 12.0;
        self.accounts = Some(Accounts { user_node: user, pw_node: pw, users, r: Rect::new(x, y, w, h), hover: None });
    }

    /// Fills the form's boxes with account `n`.
    fn fill_account(&mut self, n: usize) {
        let Some(a) = self.accounts.take() else { return };
        let Some(user) = a.users.get(n).cloned() else { return };
        let host = self.tab().page.as_ref().map(|p| p.doc.url.host.clone()).unwrap_or_default();
        let Some(pw) = password(&host, &user) else { return self.say("Windows has no password kept for that name any more") };
        self.focus = None;
        let c = self.cur;
        if let Some(page) = self.tabs[c].page.as_mut() {
            if let Some(u) = a.user_node {
                form::set_value(&mut page.doc.dom, u, &user);
            }
            form::set_value(&mut page.doc.dom, a.pw_node, &pw);
        }
        self.restyle();
    }

    /// A click while the list of accounts is open. Returns whether it used it.
    pub(super) fn accounts_click(&mut self, x: f32, y: f32) -> bool {
        let Some(a) = &self.accounts else { return false };
        let (cx, cy) = (x / self.scale, y / self.scale);
        if !a.r.contains(cx, cy) {
            self.accounts = None;
            return false;
        }
        let n = ((cy - a.r.y - 6.0) / 34.0).floor().max(0.0) as usize;
        self.fill_account(n);
        true
    }

    pub(super) fn accounts_hover(&mut self, x: f32, y: f32) -> bool {
        let Some(a) = self.accounts.as_mut() else { return false };
        let (cx, cy) = (x / self.scale, y / self.scale);
        let h = a.r.contains(cx, cy).then(|| ((cy - a.r.y - 6.0) / 34.0).floor().max(0.0) as usize).filter(|n| *n < a.users.len());
        if h != a.hover {
            a.hover = h;
            return true;
        }
        false
    }

    pub(super) fn draw_accounts(&mut self) {
        let Some(a) = &self.accounts else { return };
        let (r, users, hover) = (a.r, a.users.clone(), a.hover);
        let s = sk();
        self.panel(r, 11.0, &LIST_SHADOW, 1.0);
        for (n, u) in users.iter().take(6).enumerate() {
            let row = Rect::new(r.x + 6.0, r.y + 6.0 + n as f32 * 34.0, r.w - 12.0, 34.0);
            if hover == Some(n) {
                self.rect(row, design::panel_wash(), ROW_RADIUS);
            }
            self.icon('\u{E77B}', row.x + 16.0, row.y + 17.0, 12.0, s.muted);
            let name = if u.is_empty() { "(no name)" } else { u.as_str() };
            self.label(name, row.x + 34.0, row.y + (34.0 - 13.0 * 1.33) / 2.0, 13.0, 400, s.text, row.w - 46.0, UI_FONT);
        }
    }

    /// The offer to keep a sign-in, at the foot of the page, with its two answers.
    pub(super) fn draw_offer(&mut self) {
        let Some(o) = &self.offer else { return };
        if o.at.elapsed().as_secs() > 40 {
            self.offer = None;
            return;
        }
        let s = sk();
        let b = self.page_box();
        let who = if o.user.is_empty() { String::new() } else { format!(" for {}", o.user) };
        let words = format!("Keep the password{who} on {}?", o.host.trim_start_matches("www."));
        let ww = self.ui_text(&words, 13.0, 400, UI_FONT, s.text).1;
        // the words, then room before the two buttons
        let w = ww + 36.0 + 16.0 + 168.0;
        let r = Rect::new(b.x + (b.w - w) / 2.0, b.y + b.h - 64.0, w, 44.0);
        self.panel(r, 12.0, &LIST_SHADOW, 1.0);
        self.icon('\u{E72E}', r.x + 20.0, r.y + 22.0, 12.0, s.muted);
        self.label(&words, r.x + 36.0, r.y + (44.0 - 13.0 * 1.33) / 2.0, 13.0, 400, s.text, ww + 4.0, UI_FONT);
        let keep = Rect::new(r.x + r.w - 168.0, r.y + 8.0, 70.0, 28.0);
        let never = Rect::new(r.x + r.w - 92.0, r.y + 8.0, 84.0, 28.0);
        self.rect(keep, if self.hover == Hit::OfferKeep { design::mix(s.accent, s.text, 0.15) } else { s.accent }, 8.0);
        let kw = self.ui_text("Keep", 13.0, 600, UI_FONT, s.text).1;
        self.label("Keep", keep.x + (keep.w - kw) / 2.0, keep.y + (28.0 - 13.0 * 1.33) / 2.0, 13.0, 600, colour::on_accent(s.light), kw + 2.0, UI_FONT);
        if self.hover == Hit::OfferNever {
            self.rect(never, design::panel_hover(), 8.0);
        }
        let nw = self.ui_text("Not here", 13.0, 500, UI_FONT, s.text).1;
        self.label("Not here", never.x + (never.w - nw) / 2.0, never.y + (28.0 - 13.0 * 1.33) / 2.0, 13.0, 500, s.muted, nw + 2.0, UI_FONT);
        self.hits.push((r, Hit::Panel));
        self.hits.push((keep, Hit::OfferKeep));
        self.hits.push((never, Hit::OfferNever));
    }

    pub(super) fn answer_offer(&mut self, keep: bool) {
        let Some(o) = self.offer.take() else { return };
        if keep {
            if save(&o.host, &o.user, &o.pw) {
                self.say("kept in Windows' Credential Manager");
            } else {
                self.say("Windows would not keep it");
            }
        } else {
            crate::web::sites::set(&o.host, "nopass", true);
            self.say("no more offers on this site");
        }
    }

    /// kamaitachi.local/passwords
    pub(super) fn passwords_html(&self, find: &str) -> String {
        let list = accounts(None);
        let rows: String = list
            .iter()
            .filter(|(s, u)| find.split_whitespace().all(|w| s.contains(&w.to_lowercase()) || u.to_lowercase().contains(&w.to_lowercase())))
            .map(|(site, user)| {
                let q = format!("s={}&amp;u={}", crate::url::encode(site), crate::url::encode(user));
                format!(
                    "<div class=row><i class=g>{}</i><div class=go><b>{}</b><span>{}</span></div><a class=x href=\"https://kamaitachi.local/pw?copy&amp;{q}\">Copy password</a><a class=x href=\"https://kamaitachi.local/pw?forget&amp;{q}\">Forget</a></div>",
                    places::esc(&site.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()),
                    places::esc(site),
                    places::esc(if user.is_empty() { "(no name)" } else { user })
                )
            })
            .collect();
        let rows = if rows.is_empty() { "<p class=none>None kept yet. Sign in on a page and the browser offers to keep the password.</p>".to_string() } else { rows };
        let extra = "<p class=none>Pages that open in Chromium keep their passwords in Chromium, which offers to save and fill them itself.</p><a class=btn href=\"https://kamaitachi.local/pw?chromium\">Forget every password Chromium kept</a>";
        places::page("Passwords", "https://kamaitachi.local/passwords", find, "Search passwords", &rows, extra)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_profile_can_see_anothers_passwords() {
        let all: Vec<String> = ["", "work", "work 2", "test", "main"].iter().flat_map(|p| [prefix_of(p, false), prefix_of(p, true)]).collect();
        for (i, a) in all.iter().enumerate() {
            for (j, b) in all.iter().enumerate() {
                assert!(i == j || !b.starts_with(a.as_str()), "{b} starts with {a}");
            }
        }
        // what was kept before there were profiles is still found
        assert_eq!(prefix_of("", false), "kamaitachi:");
    }
}
