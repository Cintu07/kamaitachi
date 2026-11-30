//! Bookmarks kept the same on several computers, through a folder they share: one that
//! OneDrive, Dropbox, Syncthing or a network drive already copies between them. There
//! is no account and no server.
//!
//! Each computer writes only its own file there and reads the others', so two can
//! never write the same file. A file lists every bookmark that computer knows of, when
//! it last changed, and whether it is kept or was taken away. For each address the
//! newest line wins, and everyone ends up with the same list whatever order the files
//! arrive in.
//!
//! Profiles sync with the profile of the same name. Only bookmarks are synced.

use super::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Record {
    /// unix seconds of its last change
    at: u64,
    kept: bool,
    title: String,
}

/// Bookmarks by address.
pub(super) type Log = BTreeMap<String, Record>;

const DAY: u64 = 86_400;
/// How long it is remembered that a bookmark was taken away.
const FORGET: u64 = 400 * DAY;
/// The largest file read, and the most of them.
const LARGEST: u64 = 4 << 20;
const MOST_FILES: usize = 32;

fn state_file() -> PathBuf {
    wall_dir().join("sync.txt")
}

fn log_file() -> PathBuf {
    wall_dir().join("sync-bookmarks.txt")
}

/// The folder and this computer's id, when syncing is on.
pub(super) fn state() -> Option<(String, String)> {
    let text = std::fs::read_to_string(state_file()).ok()?;
    let mut l = text.lines();
    let (folder, id) = (l.next()?.to_string(), l.next()?.to_string());
    (!folder.is_empty() && !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit())).then_some((folder, id))
}

/// Reads a file of records. The folder is shared, so nothing in it is trusted: only web
/// addresses, short titles, and no times from the future, which would win for ever.
fn parse(text: &str, now: u64) -> Log {
    let mut log = Log::new();
    for l in text.lines() {
        let mut f = l.splitn(4, '\t');
        let (Some(at), Some(kept), Some(url), Some(title)) = (f.next().and_then(|a| a.parse().ok()), f.next(), f.next(), f.next()) else { continue };
        let web = (url.starts_with("https://") || url.starts_with("http://")) && url.len() < 4096 && !url.chars().any(|c| c.is_control() || c == ' ');
        if at > now + DAY || !matches!(kept, "0" | "1") || !web || host_of(url) == OWN {
            continue;
        }
        let title: String = title.chars().filter(|c| !c.is_control()).take(300).collect();
        put(&mut log, url, Record { at, kept: kept == "1", title });
    }
    log
}

fn write(log: &Log) -> String {
    log.iter().map(|(u, r)| format!("{}\t{}\t{u}\t{}\n", r.at, r.kept as u8, r.title)).collect()
}

/// Keeps the newer of two records. The same time on both goes to the one that is kept,
/// then by title, so every computer picks the same one.
fn put(log: &mut Log, url: &str, r: Record) {
    match log.get_mut(url) {
        Some(old) if (old.at, old.kept, &old.title) >= (r.at, r.kept, &r.title) => {}
        Some(old) => *old = r,
        None => {
            log.insert(url.to_string(), r);
        }
    }
}

fn merge(a: &mut Log, b: &Log) {
    for (u, r) in b {
        put(a, u, r.clone());
    }
}

/// Brings the log up to date with the bookmarks as they are: one it does not have is
/// new, and one it has that is gone was taken away. Taking one away is written down at
/// once, so two or more gone together, and most of those there were, mean the file is
/// damaged. That fails, because passing it on would take them from every computer.
fn note(log: &mut Log, marks: &[(String, String)], now: u64) -> Result<(), &'static str> {
    let have: BTreeMap<&str, &str> = marks.iter().map(|(u, t)| (u.as_str(), t.as_str())).collect();
    let kept = log.values().filter(|r| r.kept).count();
    let gone = log.iter().filter(|(u, r)| r.kept && !have.contains_key(u.as_str())).count();
    if gone >= 2 && gone * 2 > kept {
        return Err("most bookmarks are missing here, so nothing was synced. Turning sync off and on brings them back");
    }
    for (u, r) in log.iter_mut() {
        let here = have.get(u.as_str());
        if here.is_some() != r.kept || here.is_some_and(|t| **t != r.title) {
            // always newer than what it replaces, even with a slow clock
            *r = Record { at: now.max(r.at + 1), kept: here.is_some(), title: here.map_or_else(|| r.title.clone(), |t| t.to_string()) };
        }
    }
    for (u, t) in marks {
        log.entry(u.clone()).or_insert_with(|| Record { at: now, kept: true, title: t.clone() });
    }
    log.retain(|_, r| r.kept || r.at + FORGET > now);
    Ok(())
}

/// The bookmarks as the log says they should be, the ones already here in their order
/// and new ones after them.
fn marks_of(log: &Log, marks: &[(String, String)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = marks.iter().filter_map(|(u, t)| match log.get(u) {
        Some(r) if !r.kept => None,
        Some(r) => Some((u.clone(), r.title.clone())),
        None => Some((u.clone(), t.clone())),
    }).collect();
    let mut new: Vec<(&String, &Record)> = log.iter().filter(|(u, r)| r.kept && !marks.iter().any(|m| m.0 == **u)).collect();
    new.sort_by_key(|(_, r)| r.at);
    out.extend(new.into_iter().map(|(u, r)| (u.clone(), r.title.clone())));
    out
}

/// What a profile's files start with. ~ cannot be in a profile's name, so the first
/// profile never shares files with one called main.
fn prefix(profile: &str) -> String {
    format!("kamaitachi-{}-", if profile.is_empty() { "main~" } else { profile })
}

/// Whether a file in the folder is another computer's for this profile.
fn is_peer(name: &str, prefix: &str, id: &str) -> bool {
    let other = name.strip_prefix(prefix).and_then(|r| r.strip_suffix(".txt"));
    other.is_some_and(|o| o.len() == 8 && o != id && o.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Reads the other computers' files, puts everything together, and writes ours. Runs
/// on a thread of its own, because the folder can be slow or away. Returns what it all
/// comes to, and how many other computers there are.
fn exchange(folder: &Path, profile: &str, id: &str, mut log: Log, now: u64) -> Result<(Log, usize), String> {
    use std::io::Read;
    let prefix = prefix(profile);
    let dir = std::fs::read_dir(folder).map_err(|e| format!("the sync folder cannot be read: {e}"))?;
    let mut peers = 0;
    for e in dir.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if peers == MOST_FILES || !is_peer(&name, &prefix, id) || !e.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let mut text = String::new();
        // a file that is still arriving is read next time
        if std::fs::File::open(e.path()).and_then(|f| f.take(LARGEST).read_to_string(&mut text)).is_ok() {
            merge(&mut log, &parse(&text, now));
            peers += 1;
        }
    }
    let ours = folder.join(format!("{prefix}{id}.txt"));
    let text = write(&log);
    if std::fs::read_to_string(&ours).ok().as_deref() != Some(text.as_str()) {
        crate::profile::write_whole(&ours, &text).map_err(|e| format!("the sync folder cannot be written: {e}"))?;
    }
    Ok((log, peers))
}

impl App {
    /// Starts a sync, if syncing is on and none is running. `say` reports how it went
    /// even when it went well.
    pub(super) fn sync(&mut self, say: bool) {
        let Some((folder, id)) = state() else { return };
        let now = crate::sys::now_unix();
        let mut log = parse(&std::fs::read_to_string(log_file()).unwrap_or_default(), now);
        // no bookmarks file is not the same as no bookmarks
        let marks = match places::marks() {
            Some(m) => m,
            None if log.values().any(|r| r.kept) => return self.say("the bookmarks file is missing, so nothing was synced"),
            None => Vec::new(),
        };
        if let Err(e) = note(&mut log, &marks, now) {
            self.sync_note = e.into();
            return self.say(e);
        }
        let _ = crate::profile::write_whole(&log_file(), &write(&log));
        // the change is written down even while another sync is running
        if self.syncing {
            return;
        }
        self.syncing = true;
        let shared = self.shared.clone();
        let profile = crate::profile::key();
        std::thread::spawn(move || {
            let r = exchange(Path::new(&folder), &profile, &id, log, now);
            shared.post(Msg::Synced(r, say));
        });
    }

    /// The other computers' bookmarks are in.
    pub(super) fn synced(&mut self, r: Result<(Log, usize), String>, say: bool) {
        self.syncing = false;
        // turned off while it ran
        if state().is_none() {
            return;
        }
        let (theirs, peers) = match r {
            Ok(x) => x,
            Err(e) => {
                self.sync_note = e.clone();
                if say {
                    self.say(&e);
                }
                return;
            }
        };
        let now = crate::sys::now_unix();
        let mut log = parse(&std::fs::read_to_string(log_file()).unwrap_or_default(), now);
        // what changed here meanwhile is newer, and wins
        let marks = places::marks().unwrap_or_default();
        if let Err(e) = note(&mut log, &marks, now) {
            return self.say(e);
        }
        merge(&mut log, &theirs);
        let after = marks_of(&log, &marks);
        if after != marks && !places::set_marks(after) {
            return self.say("the synced bookmarks could not be saved");
        }
        let _ = crate::profile::write_whole(&log_file(), &write(&log));
        self.sync_note = match peers {
            // a list this computer wrote before syncing was last turned off counts too
            0 => "No other list in the folder yet".into(),
            1 => "Synced with 1 other list in the folder".into(),
            n => format!("Synced with {n} other lists in the folder"),
        };
        if say {
            let words = self.sync_note.clone();
            self.say(&words);
        }
        let c = self.cur;
        if self.tabs[c].own && self.tabs[c].url.contains("settings?s=sync") {
            self.show_settings(c, "", "sync", false);
        }
    }

    /// Turns syncing on with a folder, or moves it to another.
    pub(super) fn sync_with(&mut self, folder: &str) {
        let folder = folder.trim().trim_matches('"');
        if !Path::new(folder).is_absolute() || folder.contains(['\n', '\r']) {
            return self.say("that is not a whole folder path, like C:\\Users\\you\\OneDrive\\browser");
        }
        let id = state().map(|s| s.1).or_else(|| {
            use ring::rand::SecureRandom;
            let mut b = [0u8; 4];
            ring::rand::SystemRandom::new().fill(&mut b).ok()?;
            Some(b.iter().map(|b| format!("{b:02x}")).collect())
        });
        let Some(id) = id else { return self.say("syncing could not be set up") };
        if crate::profile::write_whole(&state_file(), &format!("{folder}\n{id}\n")).is_err() {
            return self.say("syncing could not be set up");
        }
        self.sync(true);
    }

    /// Turns syncing off. The bookmarks stay, here and on the other computers. What was
    /// remembered of earlier changes goes, so turning it on again only adds.
    pub(super) fn sync_stop(&mut self) {
        let _ = std::fs::remove_file(state_file());
        let _ = std::fs::remove_file(log_file());
        self.sync_note.clear();
        self.say("syncing is off, and your bookmarks stay as they are");
    }

    pub(super) fn sync_html(&self) -> String {
        let form = |hint: &str| format!("<form action=\"https://kamaitachi.local/sync\"><input class=paste name=folder placeholder=\"{hint}\"></form>");
        let body = match state() {
            Some((folder, _)) => {
                let note = if self.syncing { "Syncing\u{2026}" } else { &self.sync_note };
                settings::line("sync", &folder, note, "<a class=btn href=\"https://kamaitachi.local/sync?now\">Sync now</a> <a class=btn href=\"https://kamaitachi.local/sync?stop\">Turn off</a>")
            }
            None => format!(
                "<div class=row><div class=t><b>Keep bookmarks the same on your computers</b><span>Paste the path of a folder that OneDrive, Dropbox or a network drive already copies between them, then do the same on each. Anyone who can open that folder can read your bookmarks.</span>{}</div></div>",
                form("C:\\Users\\you\\OneDrive\\browser")
            ),
        };
        format!("<h2>Sync</h2><div class=card>{body}</div>")
    }

    pub(super) fn profiles_html(&self) -> String {
        let here = crate::profile::name();
        let row = |name: &str| {
            let shown = if name.is_empty() { "Main" } else { name };
            let button = if name.eq_ignore_ascii_case(here) { "<span class=k>This window</span>".to_string() } else { format!("<a class=btn href=\"https://kamaitachi.local/profile?open={}\">Open</a>", crate::url::encode(name)) };
            settings::line("profile", shown, "", &button)
        };
        let rows: String = std::iter::once(String::new()).chain(crate::profile::others()).map(|n| row(&n)).collect();
        format!(
            "<h2>Profiles</h2><div class=card>{rows}<div class=row><div class=t><b>Add a profile</b><span>It has its own window, with its own tabs, bookmarks, history, sign-ins, passwords, extensions and settings. Each open profile takes its own memory.</span><form action=\"https://kamaitachi.local/profile\"><input class=paste name=add placeholder=\"Its name, such as Work\"></form></div></div></div>"
        )
    }

    /// Opens a profile's window: its own process, or the one it already has.
    pub(super) fn open_profile(&mut self, name: &str) {
        let Ok(exe) = std::env::current_exe() else { return self.say("the profile could not be opened") };
        let mut c = std::process::Command::new(exe);
        if !name.is_empty() {
            let Some(n) = crate::profile::clean(name) else { return self.say("that name can't be used: letters, digits, spaces, - and _") };
            c.arg("--profile").arg(n);
        }
        if c.spawn().is_err() {
            self.say("the profile could not be opened");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 2_000_000_000;

    fn m(v: &[&str]) -> Vec<(String, String)> {
        v.iter().map(|u| (format!("https://{u}/"), u.to_string())).collect()
    }

    fn names(v: &[(String, String)]) -> Vec<&str> {
        v.iter().map(|x| x.1.as_str()).collect()
    }

    /// One computer: its bookmarks and what it remembers.
    #[derive(Default)]
    struct Pc {
        marks: Vec<(String, String)>,
        log: Log,
    }

    impl Pc {
        fn sync(&mut self, dir: &Path, id: &str, now: u64) {
            note(&mut self.log, &self.marks, now).unwrap();
            self.log = exchange(dir, "", id, self.log.clone(), now).unwrap().0;
            self.marks = marks_of(&self.log, &self.marks);
        }
    }

    #[test]
    fn two_computers_end_up_the_same() {
        let dir = std::env::temp_dir().join(format!("kamaitachi-sync-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut a, mut b) = (Pc { marks: m(&["one", "two"]), ..Default::default() }, Pc { marks: m(&["two", "three"]), ..Default::default() });
        // joining only ever adds
        a.sync(&dir, "aaaaaaaa", NOW);
        b.sync(&dir, "bbbbbbbb", NOW + 10);
        a.sync(&dir, "aaaaaaaa", NOW + 20);
        for pc in [&a, &b] {
            let mut n = names(&pc.marks);
            n.sort();
            assert_eq!(n, ["one", "three", "two"]);
        }
        // one taken away on a goes on b, and does not come back
        a.marks.retain(|x| x.1 != "two");
        a.sync(&dir, "aaaaaaaa", NOW + 30);
        b.sync(&dir, "bbbbbbbb", NOW + 40);
        a.sync(&dir, "aaaaaaaa", NOW + 50);
        assert!(!names(&a.marks).contains(&"two") && !names(&b.marks).contains(&"two"));
        // both at once: the later change wins on both, whichever syncs first
        a.marks.retain(|x| x.1 != "one");
        a.sync(&dir, "aaaaaaaa", NOW + 60);
        b.marks.iter_mut().find(|x| x.1 == "one").unwrap().1 = "renamed".into();
        b.sync(&dir, "bbbbbbbb", NOW + 70);
        a.sync(&dir, "aaaaaaaa", NOW + 80);
        assert!(names(&a.marks).contains(&"renamed") && names(&b.marks).contains(&"renamed"));
        assert_eq!(a.log, b.log);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_damaged_bookmarks_file_is_not_passed_on() {
        let mut log = Log::new();
        note(&mut log, &m(&["a", "b", "c", "d", "e", "f", "g", "h"]), NOW).unwrap();
        let before = log.clone();
        assert!(note(&mut log, &[], NOW + 5).is_err());
        assert!(note(&mut log, &m(&["a", "b"]), NOW + 5).is_err());
        assert_eq!(log, before, "nothing is recorded when it fails");
        // nor is a short list that is suddenly empty
        let mut few = Log::new();
        note(&mut few, &m(&["a", "b", "c"]), NOW).unwrap();
        assert!(note(&mut few, &[], NOW + 5).is_err());
        assert!(note(&mut few, &m(&["a"]), NOW + 5).is_err());
        // the last one can be taken away, and turning sync on again brings all back
        let mut one = Log::new();
        note(&mut one, &m(&["a"]), NOW).unwrap();
        note(&mut one, &[], NOW + 5).unwrap();
        let mut again = Log::new();
        note(&mut again, &[], NOW + 9).unwrap();
        merge(&mut again, &before);
        assert_eq!(marks_of(&again, &[]).len(), 8);
        // one at a time is fine
        note(&mut log, &m(&["a", "b", "c", "d", "e", "f", "g"]), NOW + 5).unwrap();
        assert!(!log["https://h/"].kept);
    }

    #[test]
    fn the_order_files_come_in_makes_no_difference() {
        let r = |at, kept, t: &str| Record { at, kept, title: t.into() };
        let logs: Vec<Log> = [r(5, true, "x"), r(5, false, "x"), r(5, true, "y"), r(4, true, "z")].into_iter().map(|x| Log::from([("https://a/".to_string(), x)])).collect();
        for order in [[0, 1, 2, 3], [3, 2, 1, 0], [1, 3, 0, 2], [2, 0, 3, 1]] {
            let mut all = Log::new();
            order.iter().for_each(|&i| merge(&mut all, &logs[i]));
            assert_eq!(all["https://a/"], r(5, true, "y"));
        }
    }

    #[test]
    fn only_web_addresses_from_now_or_before_are_read() {
        let bad = [
            "javascript:alert(1)", "file:///C:/x", "https://kamaitachi.local/forget", "chrome-extension://abc/x.html", "https://a b/",
        ];
        for b in bad {
            assert!(parse(&format!("5\t1\t{b}\tx\n"), NOW).is_empty(), "{b}");
        }
        assert!(parse(&format!("{}\t1\thttps://a/\tx\n", NOW + 2 * DAY), NOW).is_empty(), "a time from the future");
        assert!(parse("nonsense\n5\t7\thttps://a/\tx\n5\t1\n", NOW).is_empty());
        let log = parse(&format!("5\t1\thttps://a/\t{}\n", "t".repeat(900)), NOW);
        assert_eq!(log["https://a/"].title.len(), 300);
        assert_eq!(parse(&write(&log), NOW), log);
    }

    #[test]
    fn profiles_and_our_own_file_are_kept_apart() {
        assert!(is_peer("kamaitachi-main~-0123abcd.txt", &prefix(""), "ffffffff"));
        assert!(!is_peer("kamaitachi-main~-0123abcd.txt", &prefix(""), "0123abcd"), "our own");
        assert!(!is_peer("kamaitachi-work-0123abcd.txt", &prefix(""), "ffffffff"), "another profile's");
        // a profile called "work" does not read one called "work-2"
        assert!(!is_peer("kamaitachi-work-2-0123abcd.txt", &prefix("work"), "ffffffff"));
        assert!(!is_peer("kamaitachi-work-0123abcd.txt.99.part", &prefix("work"), "ffffffff"));
    }
}
