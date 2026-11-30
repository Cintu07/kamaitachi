//! Bookmarks brought in from the Chromium browsers people come from: Chrome, Edge,
//! Brave, Vivaldi and Opera keep them in one JSON file per profile, readable while the
//! browser is open. Every profile's go in, without the folders, and an address already
//! kept is not kept twice.

/// (name shown, where its profiles are, under %LOCALAPPDATA% or %APPDATA%)
const FROM: [(&str, &str, bool); 5] = [
    ("Chrome", "Google\\Chrome\\User Data", false),
    ("Edge", "Microsoft\\Edge\\User Data", false),
    ("Brave", "BraveSoftware\\Brave-Browser\\User Data", false),
    ("Vivaldi", "Vivaldi\\User Data", false),
    ("Opera", "Opera Software\\Opera Stable", true),
];

fn base(roaming: bool) -> std::path::PathBuf {
    let var = if roaming { "APPDATA" } else { "LOCALAPPDATA" };
    std::path::PathBuf::from(std::env::var(var).unwrap_or_default())
}

/// Every Bookmarks file of one browser: its profiles' folders, and Opera's own.
fn files(dir: &str, roaming: bool) -> Vec<std::path::PathBuf> {
    let root = base(roaming).join(dir);
    let mut v: Vec<std::path::PathBuf> = std::fs::read_dir(&root).into_iter().flatten().flatten().map(|e| e.path().join("Bookmarks")).filter(|p| p.is_file()).collect();
    if root.join("Bookmarks").is_file() {
        v.push(root.join("Bookmarks"));
    }
    v
}

/// The browsers on this computer that have bookmarks to bring.
pub(super) fn found() -> Vec<&'static str> {
    FROM.iter().filter(|(_, d, r)| !files(d, *r).is_empty()).map(|f| f.0).collect()
}

/// The bookmarks of the browser called `name`: (address, title).
pub(super) fn bookmarks(name: &str) -> Vec<(String, String)> {
    let Some((_, dir, roaming)) = FROM.iter().find(|f| f.0.eq_ignore_ascii_case(name)) else { return Vec::new() };
    let mut out = Vec::new();
    for f in files(dir, *roaming) {
        if let Ok(text) = std::fs::read_to_string(f) {
            out.extend(read(&text));
        }
    }
    out
}

/// The addresses in a Bookmarks file, each with its title. The file's keys come in
/// alphabetical order, so a bookmark's "name" is the last one seen before its "url";
/// a folder's name comes after its "children", so it never gets in between.
fn read(text: &str) -> Vec<(String, String)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut name = String::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'"' {
            i += 1;
            continue;
        }
        let Some((key, after)) = string(b, i) else { break };
        i = after;
        // a key is a string followed by a colon
        let mut j = i;
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if b.get(j) != Some(&b':') {
            continue;
        }
        j += 1;
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if b.get(j) != Some(&b'"') || (key != "name" && key != "url") {
            continue;
        }
        let Some((value, after)) = string(b, j) else { break };
        i = after;
        if key == "name" {
            name = value;
        } else if value.starts_with("https://") || value.starts_with("http://") {
            out.push((value, std::mem::take(&mut name)));
        }
    }
    out
}

/// The JSON string that starts at `b[at]` (a quote), and the place after it.
fn string(b: &[u8], at: usize) -> Option<(String, usize)> {
    let mut units: Vec<u16> = Vec::new();
    let mut raw: Vec<u8> = Vec::new();
    let flush = |raw: &mut Vec<u8>, units: &mut Vec<u16>| {
        units.extend(String::from_utf8_lossy(raw).encode_utf16());
        raw.clear();
    };
    let mut i = at + 1;
    while i < b.len() {
        match b[i] {
            b'"' => {
                flush(&mut raw, &mut units);
                return Some((String::from_utf16_lossy(&units), i + 1));
            }
            b'\\' => {
                flush(&mut raw, &mut units);
                let c = *b.get(i + 1)?;
                i += 2;
                match c {
                    b'u' => {
                        let hex = std::str::from_utf8(b.get(i..i + 4)?).ok()?;
                        units.push(u16::from_str_radix(hex, 16).ok()?);
                        i += 4;
                    }
                    b'n' => units.push(10),
                    b't' => units.push(9),
                    b'r' => units.push(13),
                    b'b' => units.push(8),
                    b'f' => units.push(12),
                    other => units.push(other as u16),
                }
            }
            c => {
                raw.push(c);
                i += 1;
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_bookmarks_not_folders() {
        let text = r#"{ "roots": { "bookmark_bar": { "children": [ {
              "date_added": "1", "guid": "a", "id": "2", "name": "Rust — blog", "type": "url", "url": "https://blog.rust-lang.org/" },
            { "children": [ { "id": "4", "name": "HN", "type": "url", "url": "https://news.ycombinator.com/" } ],
              "id": "3", "name": "News folder", "type": "folder" },
            { "id": "5", "name": "a \"quoted\" one", "type": "url", "url": "http://example.com/a?b=1" },
            { "id": "6", "name": "script", "type": "url", "url": "javascript:alert(1)" } ],
          "name": "Bookmarks bar", "type": "folder" } } }"#;
        let v = read(text);
        assert_eq!(
            v,
            vec![
                ("https://blog.rust-lang.org/".to_string(), "Rust \u{2014} blog".to_string()),
                ("https://news.ycombinator.com/".to_string(), "HN".to_string()),
                ("http://example.com/a?b=1".to_string(), "a \"quoted\" one".to_string()),
            ]
        );
    }
}
