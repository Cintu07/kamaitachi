"""Writes data/suffixes.bin: every rule of the Public Suffix List as a 32-bit hash.

    python tools/suffixes.py [list.dat]

With no file it fetches https://publicsuffix.org/list/public_suffix_list.dat. The text of
the list is 150 KB; the hashes are a quarter of that and are searched where they lie, with
nothing to unpack. src/net/suffix.rs reads them. An ending with no dot in it is a suffix
whether it is listed or not, so those rules are left out.
"""

import struct
import sys
import urllib.request

URL = "https://publicsuffix.org/list/public_suffix_list.dat"


def fnv(s):
    h = 0x811C9DC5
    for b in s.encode():
        h = ((h ^ b) * 0x01000193) & 0xFFFFFFFF
    return h


def ascii(rule):
    """A name outside ascii the way it is sent: each such label as punycode."""
    return ".".join(l if l.isascii() else "xn--" + l.encode("punycode").decode() for l in rule.split("."))


if len(sys.argv) > 1:
    text = open(sys.argv[1], encoding="utf-8").read()
else:
    text = urllib.request.urlopen(URL, timeout=30).read().decode()

rules = {ascii(l.split()[0]) for l in text.splitlines() if l.strip() and not l.startswith("//")}
rules = {r for r in rules if "." in r}
hashes = sorted({fnv(r) for r in rules})
if len(rules) < 5000 or len(hashes) != len(rules):
    sys.exit(f"{len(rules)} rules made {len(hashes)} hashes; that list is not whole, or two rules collide")
with open("data/suffixes.bin", "wb") as f:
    f.write(struct.pack(f"<{len(hashes)}I", *hashes))
version = next((l[3:] for l in text.splitlines() if l.startswith("// VERSION:")), "")
print(f"{len(hashes)} rules, {4 * len(hashes)} bytes. {version}")
