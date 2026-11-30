//! What you chose for one site, kept in %APPDATA%\hayate\sites.txt as `host<tab>choice`
//! a line. Two choices so far:
//!
//! - `awake`: its tabs are never put to sleep or closed for you, not even when memory
//!   runs short. Closing one yourself still works.
//! - `ads`: the blocker leaves this site alone, for when blocking breaks it.
//!
//! Both engines read the same file.

use std::sync::{Mutex, OnceLock};

fn file() -> std::path::PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    std::path::Path::new(&base).join("hayate").join("sites.txt")
}

fn all() -> &'static Mutex<Vec<(String, String)>> {
    static S: OnceLock<Mutex<Vec<(String, String)>>> = OnceLock::new();
    S.get_or_init(|| {
        let text = std::fs::read_to_string(file()).unwrap_or_default();
        Mutex::new(text.lines().filter_map(|l| l.split_once('\t')).map(|(h, c)| (h.to_string(), c.to_string())).collect())
    })
}

/// The name a site is kept under: "www." makes no difference.
fn key(host: &str) -> String {
    host.trim_start_matches("www.").to_ascii_lowercase()
}

pub fn has(host: &str, choice: &str) -> bool {
    if host.is_empty() {
        return false;
    }
    let k = key(host);
    all().lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(h, c)| *h == k && c == choice)
}

pub fn set(host: &str, choice: &str, on: bool) {
    let k = key(host);
    let mut v = all().lock().unwrap_or_else(|e| e.into_inner());
    v.retain(|(h, c)| !(*h == k && c == choice));
    if on {
        v.push((k, choice.to_string()));
    }
    let text: String = v.iter().map(|(h, c)| format!("{h}\t{c}\n")).collect();
    let _ = std::fs::write(file(), text);
}
