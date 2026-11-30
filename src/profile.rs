//! Profiles: separate sets of everything the browser keeps, each in a window and a
//! process of its own. `--profile NAME` picks one when the browser starts, and after
//! that every file it reads or writes is in that profile's folder. The first profile
//! has no name and keeps the folders it always had.
//!
//! The ad blocker's lists are the one thing they share. They are the same for everyone
//! and say nothing about you.

use std::path::PathBuf;
use std::sync::OnceLock;

static NAME: OnceLock<String> = OnceLock::new();

/// A name that can be used: letters, digits, spaces, - and _, up to 24 of them. It
/// becomes part of a folder's name, so nothing that could lead out of it is let in.
pub fn clean(name: &str) -> Option<String> {
    let n = name.trim();
    let fine = !n.is_empty() && n.len() <= 24 && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'-' | b'_'));
    fine.then(|| n.to_string())
}

/// Picks the profile, once, before anything is read.
pub fn choose(name: &str) -> Result<(), String> {
    let n = clean(name).ok_or("a profile's name has letters, digits, spaces, - and _, up to 24 of them")?;
    NAME.set(n).map_err(|_| "a profile is already open".to_string())
}

/// This profile's name; empty for the first one.
pub fn name() -> &'static str {
    NAME.get().map_or("", String::as_str)
}

/// The name where capitals make no difference, as they make none in a folder's name.
pub fn key() -> String {
    name().to_lowercase()
}

fn base(var: &str) -> PathBuf {
    PathBuf::from(std::env::var(var).unwrap_or_else(|_| ".".into())).join("hayate")
}

/// The folder `name` has under `base`. The p- keeps names Windows uses for devices,
/// such as con and nul, from being a folder's whole name.
fn folder(base: PathBuf, name: &str) -> PathBuf {
    if name.is_empty() { base } else { base.join("profiles").join(format!("p-{name}")) }
}

/// Where this profile keeps its settings, bookmarks, history and sign-ins.
pub fn roaming() -> PathBuf {
    folder(base("APPDATA"), name())
}

/// Where this profile keeps Chromium's data and its extensions.
pub fn local() -> PathBuf {
    folder(base("LOCALAPPDATA"), name())
}

/// Where what every profile shares is kept.
pub fn shared() -> PathBuf {
    base("APPDATA")
}

/// Every profile but the first, by name.
pub fn others() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(shared().join("profiles"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| clean(e.file_name().to_str()?.strip_prefix("p-")?))
        .collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

/// Makes a profile's folder. Returns its name, or the name it already has when only the
/// capitals differ.
pub fn add(name: &str) -> Option<String> {
    let n = clean(name)?;
    if let Some(have) = others().into_iter().find(|o| o.eq_ignore_ascii_case(&n)) {
        return Some(have);
    }
    std::fs::create_dir_all(folder(shared(), &n)).ok()?;
    Some(n)
}

/// Writes a whole file or leaves the old one as it was: a crash or a full disk half way
/// through never leaves part of it.
pub fn write_whole(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut part = path.as_os_str().to_owned();
    part.push(format!(".{}.part", std::process::id()));
    let part = PathBuf::from(part);
    let done = (|| {
        let mut f = std::fs::File::create(&part)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&part, path)
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_can_only_be_one_folder() {
        for ok in ["Work", " Home 2 ", "my-profile_1"] {
            assert_eq!(clean(ok).as_deref(), Some(ok.trim()));
        }
        for bad in ["", "   ", "..", "a/b", "a\\b", "C:", "a.b", "x\0", "caf\u{e9}", "--profile=x", "a name that is far too long to use"] {
            if bad != "--profile=x" {
                assert_eq!(clean(bad), None, "{bad:?}");
            }
        }
        assert_eq!(clean("--profile=x"), None);
        assert_eq!(folder(PathBuf::from("b"), "con"), PathBuf::from("b").join("profiles").join("p-con"));
        assert_eq!(folder(PathBuf::from("b"), ""), PathBuf::from("b"));
    }

    #[test]
    fn a_whole_file_replaces_the_old_one_and_leaves_no_part() {
        let dir = std::env::temp_dir().join(format!("kamaitachi-whole-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.txt");
        write_whole(&p, "one").unwrap();
        write_whole(&p, "two").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
