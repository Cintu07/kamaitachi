//! Chrome extensions, in the full engine. Paste an extension's Chrome Web Store link in
//! Settings, Extensions: it is downloaded from the store, unpacked into
//! %LOCALAPPDATA%\hayate\extensions\<id>, and handed to Chromium, which runs it in every
//! full tab from then on. Pages in the light engine run no scripts, so no extension
//! reaches them.
//!
//! Chromium only takes extensions through a live view, so a hidden one is made for the
//! moment it takes to add, list, switch or remove them, and closed again.
//!
//! An extension that has a popup (a password manager's list, a settings panel) opens it
//! in a tab of its own: WebView2 draws no toolbar buttons for extensions.
//!
//! extensions.txt keeps what Chromium was given: id, name, its popup page, on or off.

use super::full::{ExtInfo, ExtJob};
use super::*;

/// The id the hidden view is made under; no tab has it.
pub(super) const HELPER: u64 = u64::MAX;

/// One extension as kept in extensions.txt.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Ext {
    pub id: String,
    pub name: String,
    /// its popup page, relative to the extension, if it has one
    pub popup: String,
    pub on: bool,
}

fn dir() -> std::path::PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
    std::path::Path::new(&base).join("hayate").join("extensions")
}

fn list_file() -> std::path::PathBuf {
    wall_dir().join("extensions.txt")
}

pub(super) fn load() -> Vec<Ext> {
    std::fs::read_to_string(list_file())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 4).then(|| Ext { id: f[0].into(), name: f[1].into(), popup: f[2].into(), on: f[3] == "on" })
        })
        .collect()
}

/// The 32-letter id in a Chrome Web Store link, or the id itself.
pub(super) fn store_id(text: &str) -> Option<String> {
    let text = text.trim();
    text.split(['/', '?', '#', '&', '='])
        .rev()
        .find(|p| p.len() == 32 && p.bytes().all(|b| (b'a'..=b'p').contains(&b)))
        .map(str::to_string)
}

/// The id Chromium gives an extension with this public key: the first 16 bytes of its
/// sha-256, each half byte written as a letter from a to p.
fn id_of_key(key: &[u8]) -> String {
    let h = ring::digest::digest(&ring::digest::SHA256, key);
    h.as_ref()[..16].iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect()
}

/// A protobuf field: (number, bytes of a length-delimited value), skipping the rest.
fn fields(mut b: &[u8]) -> Vec<(u64, &[u8])> {
    fn varint(b: &mut &[u8]) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = b.split_first()?;
            *b = rest;
            v |= ((byte & 0x7f) as u64) << shift;
            if byte & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
    let mut out = Vec::new();
    while let Some(tag) = varint(&mut b) {
        match tag & 7 {
            0 => {
                if varint(&mut b).is_none() {
                    break;
                }
            }
            2 => {
                let Some(len) = varint(&mut b) else { break };
                let len = len as usize;
                if len > b.len() {
                    break;
                }
                out.push((tag >> 3, &b[..len]));
                b = &b[len..];
            }
            5 if b.len() >= 4 => b = &b[4..],
            1 if b.len() >= 8 => b = &b[8..],
            _ => break,
        }
    }
    out
}

/// Splits a CRX3 file into its zip and the public key whose id is `id`. A package with
/// no such key is not the extension that was asked for.
fn crx(bytes: &[u8], id: &str) -> Result<(Vec<u8>, Vec<u8>), String> {
    if bytes.len() < 12 || &bytes[..4] != b"Cr24" {
        return Err("the store did not send an extension".into());
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap_or_default());
    if version != 3 {
        return Err(format!("an extension package of version {version}, only 3 is understood"));
    }
    let len = u32::from_le_bytes(bytes[8..12].try_into().unwrap_or_default()) as usize;
    let header = bytes.get(12..12 + len).ok_or("a cut-off extension package")?;
    // the header's proofs (fields 2 and 3) each hold a public key (their field 1)
    let key = fields(header).into_iter().filter(|(n, _)| *n == 2 || *n == 3).filter_map(|(_, proof)| fields(proof).into_iter().find(|(n, _)| *n == 1).map(|(_, k)| k.to_vec())).find(|k| id_of_key(k) == id).ok_or("the package is not the extension that was asked for")?;
    Ok((bytes[12 + len..].to_vec(), key))
}

fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// The popup page a manifest names, under "action" or the older "browser_action".
fn popup_of(manifest: &str) -> String {
    for key in ["\"action\"", "\"browser_action\""] {
        if let Some(at) = manifest.find(key)
            && let Some(p) = manifest[at..].find("\"default_popup\"")
        {
            let rest = &manifest[at + p + 15..];
            if let Some(q1) = rest.find('"')
                && let Some(q2) = rest[q1 + 1..].find('"')
            {
                return rest[q1 + 1..q1 + 1 + q2].trim_start_matches('/').to_string();
            }
        }
    }
    String::new()
}

/// Downloads extension `id` from the store and unpacks it. Runs on a thread of its own.
/// Returns the folder and its popup page.
pub(super) fn fetch(id: &str) -> Result<(std::path::PathBuf, String), String> {
    let url = format!("https://clients2.google.com/service/update2/crx?response=redirect&prodversion=131.0.0.0&acceptformat=crx3&x=id%3D{id}%26uc");
    let bytes = crate::web::load::fetch_bytes(&url, "*/*", "").map_err(|e| format!("the store: {e}"))?;
    let (zip, key) = crx(&bytes, id)?;
    let to = dir().join(id);
    let _ = std::fs::remove_dir_all(&to);
    std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
    let zip_path = dir().join(format!("{id}.zip"));
    std::fs::write(&zip_path, &zip).map_err(|e| e.to_string())?;
    // Windows has carried tar since 2018, and it reads zip; no window flashes up
    let sys = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let tar = std::path::Path::new(&sys).join("System32").join("tar.exe");
    let ok = {
        use std::os::windows::process::CommandExt;
        std::process::Command::new(tar).arg("-xf").arg(&zip_path).arg("-C").arg(&to).creation_flags(0x0800_0000).status().map_err(|e| format!("unpacking: {e}"))?
    };
    let _ = std::fs::remove_file(&zip_path);
    if !ok.success() {
        return Err("the extension could not be unpacked".into());
    }
    let mf = to.join("manifest.json");
    let mut manifest = std::fs::read_to_string(&mf).map_err(|_| "the extension has no manifest".to_string())?;
    // with its key in the manifest it keeps the store's id, which some extensions sign
    // in with
    if !manifest.contains("\"key\"")
        && let Some(at) = manifest.find('{')
    {
        manifest.insert_str(at + 1, &format!("\n\"key\": \"{}\",", base64(&key)));
        std::fs::write(&mf, &manifest).map_err(|e| e.to_string())?;
    }
    Ok((to, popup_of(&manifest)))
}

impl App {
    fn save_exts(&self) {
        let text: String = self.exts.iter().map(|e| format!("{}\t{}\t{}\t{}\n", e.id, e.name.replace(['\t', '\n'], " "), e.popup, if e.on { "on" } else { "off" })).collect();
        let _ = std::fs::write(list_file(), text);
    }

    /// Starts adding the extension a link or an id names.
    pub(super) fn add_extension(&mut self, text: &str) {
        let Some(id) = store_id(text) else { return self.say("that is not a Chrome Web Store link") };
        self.say("downloading the extension");
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let r = fetch(&id).map(|(dir, popup)| (dir.to_string_lossy().into_owned(), popup));
            shared.post(Msg::ExtFetched(r));
        });
    }

    /// Queues work for Chromium's extension list and makes the hidden view to do it.
    pub(super) fn ext_job(&mut self, job: ExtJob) {
        if !self.ext_jobs.contains(&job) {
            self.ext_jobs.push(job);
        }
        if !self.ext_jobs.contains(&ExtJob::List) {
            self.ext_jobs.push(ExtJob::List);
        } else {
            // the list goes last, after whatever changes it
            self.ext_jobs.retain(|j| *j != ExtJob::List);
            self.ext_jobs.push(ExtJob::List);
        }
        if !self.ext_helper {
            self.ext_helper = true;
            self.request_view(HELPER);
        }
    }

    /// The hidden view could not be made: what was waiting for it is dropped, so the
    /// next try starts afresh.
    pub(super) fn ext_give_up(&mut self) {
        self.ext_helper = false;
        self.ext_jobs.clear();
        self.ext_popups.clear();
    }

    /// The hidden view is ready: it does the queued work and goes.
    pub(super) fn ext_ready(&mut self, ctl: ICoreWebView2Controller) {
        let jobs = std::mem::take(&mut self.ext_jobs);
        full::extension_jobs(&ctl, jobs);
        self.ext_ctl = Some(ctl);
    }

    /// Chromium's list came back: it is the truth, the file follows it.
    pub(super) fn ext_listed(&mut self, list: Vec<ExtInfo>) {
        let old = std::mem::take(&mut self.exts);
        // WebView2 brings a few of its own (a PDF viewer, a clipboard helper); only the
        // ones added here are shown
        self.exts = list
            .into_iter()
            .filter(|e| old.iter().any(|o| o.id == e.id) || dir().join(&e.id).is_dir())
            .map(|e| {
                let popup = old.iter().find(|o| o.id == e.id).map(|o| o.popup.clone()).unwrap_or_default();
                Ext { id: e.id, name: e.name, popup, on: e.on }
            })
            .collect();
        self.save_exts();
        if let Some(c) = self.ext_ctl.take() {
            unsafe {
                let _ = c.Close();
            }
        }
        self.ext_helper = false;
        if !self.ext_jobs.is_empty() {
            let jobs = std::mem::take(&mut self.ext_jobs);
            for j in jobs {
                self.ext_job(j);
            }
        }
        // the settings page shows the list as it is now
        let c = self.cur;
        if self.tabs[c].url.contains("settings?s=extensions") {
            self.show_settings(c, "", "extensions", false);
        }
    }

    /// Opens an extension's popup in a tab of its own.
    pub(super) fn open_extension(&mut self, id: &str) {
        let Some(e) = self.exts.iter().find(|e| e.id == id) else { return };
        let page = if e.popup.is_empty() { "manifest.json".to_string() } else { e.popup.clone() };
        let url = format!("chrome-extension://{}/{page}", e.id);
        self.new_tab(START);
        let c = self.cur;
        self.load_full(c, url, false);
    }

    /// The extensions part of Settings.
    pub(super) fn extensions_html(&self) -> String {
        let mut rows = String::new();
        for e in &self.exts {
            let sw = format!("<a class=\"sw{}\" href=\"https://kamaitachi.local/ext?{}={}\"><i></i></a>", if e.on { " on" } else { "" }, if e.on { "off" } else { "on" }, e.id);
            let open = if e.popup.is_empty() { String::new() } else { format!("<a class=btn href=\"https://kamaitachi.local/ext?open={}\">Open</a> ", e.id) };
            let remove = format!("<a class=btn href=\"https://kamaitachi.local/ext?remove={}\">Remove</a> ", e.id);
            rows.push_str(&super::settings::line("extension", &e.name, &e.id, &format!("{open}{remove}{sw}")));
        }
        let add = "<form action=\"https://kamaitachi.local/ext\"><input class=paste name=add placeholder=\"Paste a Chrome Web Store link\"></form>";
        let busy = if self.ext_helper { "<span class=none>Working on it…</span>" } else { "" };
        format!(
            "<h2>Extensions</h2><div class=card><div class=row><div class=t><b>Add an extension</b><span>They run in pages Chromium shows. Each one you add keeps a little of Chromium busy while it is open. {busy}</span>{add}</div></div>{rows}</div>"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_id_in_a_store_link() {
        let id = "cjpalhdlnbpafiamejdnhcphjbkeiagm";
        assert_eq!(store_id(&format!("https://chromewebstore.google.com/detail/ublock-origin/{id}")).as_deref(), Some(id));
        assert_eq!(store_id(&format!("https://chrome.google.com/webstore/detail/{id}?hl=en")).as_deref(), Some(id));
        assert_eq!(store_id(id).as_deref(), Some(id));
        assert_eq!(store_id("https://example.com/nothing"), None);
    }

    #[test]
    fn base64_and_popup() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(popup_of(r#"{"action": {"default_icon": "a.png", "default_popup": "/popup.html"}}"#), "popup.html");
        assert_eq!(popup_of(r#"{"browser_action": {"default_popup": "p/x.html"}}"#), "p/x.html");
        assert_eq!(popup_of(r#"{"name": "x"}"#), "");
    }

    #[test]
    fn reads_protobuf_fields() {
        // field 2 (bytes) holding field 1 (bytes "key")
        let inner = [0x0a, 3, b'k', b'e', b'y'];
        let mut outer = vec![0x12, inner.len() as u8];
        outer.extend_from_slice(&inner);
        let f = fields(&outer);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].0, 2);
        assert_eq!(fields(f[0].1), vec![(1, &b"key"[..])]);
    }
}
