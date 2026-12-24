//! Where one owner's names end and everyone's begin: "co.uk" and "github.io" are shared by
//! many sites, "bbc.co.uk" is one. A cookie for a shared ending would be read by all of
//! them, so the jar has to know. There is no rule to it, only a list, kept by the browser
//! makers at publicsuffix.org under the MPL 2.0.
//!
//! The list is 150 KB of text. What is kept here is a 32-bit hash of each rule, sorted,
//! 37 KB that are searched in place. A name that is not on the list has two chances in a
//! million of looking like it is, and then only loses a cookie its subdomains would share.
//! tools/suffixes.py writes the file again from a newer list.

static RULES: &[u8] = include_bytes!("../../data/suffixes.bin");

fn rule(i: usize) -> u32 {
    let at = i * 4;
    u32::from_le_bytes([RULES[at], RULES[at + 1], RULES[at + 2], RULES[at + 3]])
}

/// Whether the rule `mark` + `name` is on the list.
fn listed(mark: &str, name: &str) -> bool {
    let want = mark.bytes().chain(name.bytes()).fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
    let (mut lo, mut hi) = (0, RULES.len() / 4);
    while lo < hi {
        let mid = (lo + hi) / 2;
        match rule(mid).cmp(&want) {
            std::cmp::Ordering::Equal => return true,
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
        }
    }
    false
}

/// An address made of numbers has no owner above it and none below.
fn is_ip(host: &str) -> bool {
    host.contains(':') || host.rsplit('.').next().is_some_and(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether many owners share this ending. `host` is in lower case.
pub fn shared(host: &str) -> bool {
    let Some((_, up)) = host.split_once('.') else { return true };
    if is_ip(host) {
        return true;
    }
    // "!www.ck" is one owner's name although "*.ck" says all under ck are shared
    !listed("!", host) && (listed("", host) || listed("*.", up))
}

/// The part of a host one owner controls: "news.bbc.co.uk" gives "bbc.co.uk". A host that
/// is itself a shared ending, or a number, gives itself.
pub fn site(host: &str) -> &str {
    if is_ip(host) {
        return host;
    }
    let (mut below, mut at) = (host, host);
    loop {
        if listed("!", at) {
            return at;
        }
        if shared(at) {
            return below;
        }
        below = at;
        at = at.split_once('.').map_or("", |(_, up)| up);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rules_are_whole_and_in_order() {
        assert_eq!(RULES.len() % 4, 0);
        let n = RULES.len() / 4;
        assert!(n > 9000, "{n} rules");
        assert!((1..n).all(|i| rule(i - 1) < rule(i)));
    }

    #[test]
    fn a_site_is_one_label_under_the_longest_shared_ending() {
        // most of these are the list's own test cases
        for (host, want) in [
            ("com", "com"),
            ("example.com", "example.com"),
            ("a.b.example.com", "example.com"),
            ("b.example.example", "example.example"),
            ("uk.com", "uk.com"),
            ("a.b.example.uk.com", "example.uk.com"),
            ("news.bbc.co.uk", "bbc.co.uk"),
            ("test.ac", "test.ac"),
            ("c.mm", "c.mm"),
            ("a.b.c.mm", "b.c.mm"),
            ("www.test.kyoto.jp", "test.kyoto.jp"),
            ("a.b.ide.kyoto.jp", "b.ide.kyoto.jp"),
            ("a.b.c.kobe.jp", "b.c.kobe.jp"),
            ("www.city.kobe.jp", "city.kobe.jp"),
            ("www.www.ck", "www.ck"),
            ("a.b.test.ck", "b.test.ck"),
            ("www.test.k12.ak.us", "test.k12.ak.us"),
            ("me.github.io", "me.github.io"),
            ("github.io", "github.io"),
            ("shop.xn--85x722f.com.cn", "xn--85x722f.com.cn"),
            ("www.xn--85x722f.xn--55qx5d.cn", "xn--85x722f.xn--55qx5d.cn"),
            ("localhost", "localhost"),
            ("192.168.1.20", "192.168.1.20"),
            ("[::1]", "[::1]"),
            ("", ""),
        ] {
            assert_eq!(site(host), want, "{host}");
        }
    }
}
