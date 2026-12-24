//! SVG written in a page, `<svg>...</svg>`, turned back into a document of its own so it
//! is drawn the way an SVG file is. The parser keeps names in lower case, as html does,
//! and SVG's mixed-case names are put back. `currentColor`, the way most icons take the
//! colour of the text around them, becomes that colour.
//!
//! Many sites keep every icon once, as `<symbol>`s in a hidden svg, and show one with
//! `<use href="#name">`. The picture stands alone once it leaves the page, so what a
//! `<use>` names is copied into it.

use super::dom::{lookup, name, Dom, Elem, Kind, NodeId};
use super::style::{Display, Ink, Styles};
use super::Rgba;
use std::collections::HashMap;

/// The mixed-case names SVG has, for tags and attributes, as the parser lowered them.
const CASED: &[&str] = &[
    "viewBox", "preserveAspectRatio", "gradientUnits", "gradientTransform", "patternUnits", "patternContentUnits", "patternTransform", "clipPathUnits", "maskUnits",
    "maskContentUnits", "markerWidth", "markerHeight", "markerUnits", "refX", "refY", "spreadMethod", "stdDeviation", "textLength", "lengthAdjust", "startOffset",
    "pathLength", "baseFrequency", "numOctaves", "kernelMatrix", "primitiveUnits", "filterUnits", "xChannelSelector", "yChannelSelector", "linearGradient",
    "radialGradient", "clipPath", "foreignObject", "textPath", "feBlend", "feColorMatrix", "feComposite", "feFlood", "feGaussianBlur", "feMerge", "feMergeNode",
    "feOffset", "feTurbulence", "feDropShadow", "animateTransform",
];

fn cased(n: &str) -> &str {
    CASED.iter().find(|c| c.eq_ignore_ascii_case(n)).copied().unwrap_or(n)
}

/// The most markup one picture may take; past it the picture is left out.
const LARGEST: usize = 512 << 10;

fn escape(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

/// How deep one `<use>` may lead to another, which also ends one that names itself.
const DEEPEST: u32 = 8;

/// The most that `<use>` may copy in one page. A short page can name one large symbol
/// thousands of times, so this is counted over all of its pictures.
const COPIED: usize = 4 << 20;

/// What the pictures of one page share while they are written.
#[derive(Default)]
pub struct Shared {
    /// the first element with each id, gathered when the first `<use>` is met
    ids: Option<HashMap<u32, NodeId>>,
    copied: usize,
}

struct Writer<'a> {
    dom: &'a Dom,
    st: &'a Styles,
    colour: String,
    shared: &'a mut Shared,
    /// how many `<use>` deep this is
    depth: u32,
    /// the size `width="100%"` means
    view: (f32, f32),
    out: String,
}

/// The `<svg>` at `n` as a document of its own, drawn in `color` where it says
/// currentColor, shown `size` css px large and with the colours `st` gives its shapes. None when there is too much of it.
pub fn markup(dom: &Dom, st: &Styles, n: NodeId, color: Rgba, size: (f32, f32), shared: &mut Shared) -> Option<String> {
    let e = dom.elem(n)?;
    let vb = view_box(e);
    let mut w = Writer { dom, st, colour: format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2]), shared, depth: 0, view: vb.map_or(size, |v| (v[2], v[3])), out: String::from("<svg") };
    w.attrs(n, e, &["xmlns"]);
    if vb.is_none() {
        // with no viewBox a unit is a css px, whatever size css then gives the box
        w.out.push_str(&format!(" viewBox=\"0 0 {} {}\"", size.0, size.1));
    }
    w.out.push_str(" xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\">");
    w.children(n);
    w.out.push_str("</svg>");
    (w.out.len() <= LARGEST).then_some(w.out)
}

fn attr<'a>(e: &'a Elem, n: &str) -> Option<&'a str> {
    e.attrs.iter().find(|(a, _)| name(*a) == n).map(|(_, v)| v.as_str())
}

/// A length in the picture's units. A percentage is of `whole`.
fn length(v: &str, whole: f32) -> Option<f32> {
    let v = v.trim();
    let n = match v.strip_suffix('%') {
        Some(p) => p.trim().parse::<f32>().ok()? * whole / 100.0,
        None => v.trim_end_matches("px").parse().ok()?,
    };
    n.is_finite().then_some(n)
}

fn view_box(e: &Elem) -> Option<[f32; 4]> {
    let v: Vec<f32> = attr(e, "viewbox")?.split(|c: char| c == ',' || c.is_ascii_whitespace()).filter(|s| !s.is_empty()).map_while(|s| s.parse().ok()).collect();
    let v: [f32; 4] = v.try_into().ok()?;
    (v.iter().all(|n| n.is_finite()) && v[2] > 0.0 && v[3] > 0.0).then_some(v)
}

/// The transform that puts the `vb` part of a drawing into a box `w` by `h`, following
/// preserveAspectRatio: scale on each axis, then how far to move.
fn fit(vb: [f32; 4], w: f32, h: f32, par: &str) -> (f32, f32, f32, f32) {
    let (mut sx, mut sy) = (w / vb[2], h / vb[3]);
    let par = par.trim();
    let mut at = (0.5, 0.5);
    if par != "none" {
        let s = if par.ends_with("slice") { sx.max(sy) } else { sx.min(sy) };
        (sx, sy) = (s, s);
        let side = |min: &str, max: &str| if par.contains(min) { 0.0 } else if par.contains(max) { 1.0 } else { 0.5 };
        at = (side("xMin", "xMax"), side("YMin", "YMax"));
    }
    (sx, sy, (w - vb[2] * sx) * at.0 - vb[0] * sx, (h - vb[3] * sy) * at.1 - vb[1] * sy)
}

/// Says where a box goes and how large it is; its own group has these as a transform.
const PLACING: &[&str] = &["x", "y", "width", "height", "href", "xlink:href", "viewbox", "preserveaspectratio", "id", "xmlns", "overflow"];

impl Writer<'_> {
    fn attrs(&mut self, n: NodeId, e: &Elem, but: &[&str]) {
        // a colour from css goes before the attribute of the same name
        let css = self.st.get(n).map_or([("fill", Ink::Unset), ("stroke", Ink::Unset)], |s| [("fill", s.fill), ("stroke", s.stroke)]);
        for (k, ink) in css {
            match ink {
                Ink::Unset => {}
                Ink::None => self.out.push_str(&format!(" {k}=\"none\"")),
                Ink::Color(c) => {
                    self.out.push_str(&format!(" {k}=\"#{:02x}{:02x}{:02x}\"", c[0], c[1], c[2]));
                    if c[3] < 255 {
                        self.out.push_str(&format!(" {k}-opacity=\"{:.3}\"", c[3] as f32 / 255.0));
                    }
                }
            }
        }
        for (a, v) in &e.attrs {
            let an = name(*a);
            // the browser's own notes, and handlers that would never run. A prefix the
            // picture does not declare is an error in xml, and drawing programs leave many
            if css.iter().any(|(k, ink)| *ink != Ink::Unset && (an == *k || an.strip_suffix("-opacity") == Some(k))) {
                continue;
            }
            if an.starts_with('\u{1}') || an.starts_with("on") || (an.contains(':') && an != "xlink:href") || but.contains(&an) {
                continue;
            }
            self.out.push(' ');
            self.out.push_str(cased(an));
            self.out.push_str("=\"");
            let v = if v.eq_ignore_ascii_case("currentcolor") { self.colour.clone() } else { v.replace("currentColor", &self.colour).replace("currentcolor", &self.colour) };
            escape(&v, &mut self.out);
            self.out.push('"');
        }
    }

    fn children(&mut self, n: NodeId) {
        for c in self.dom.children(n) {
            if self.out.len() > LARGEST {
                return;
            }
            self.node(c);
        }
    }

    fn node(&mut self, n: NodeId) {
        let e = match &self.dom.nodes[n as usize].kind {
            Kind::Text(t) => return escape(t, &mut self.out),
            Kind::Elem(e) => e,
            _ => return,
        };
        if self.st.get(n).is_some_and(|s| s.display == Display::None) {
            return;
        }
        let tag = cased(name(e.tag));
        match tag {
            // scripts do nothing in a picture, foreignObject holds html Direct2D cannot
            // draw, and a symbol shows only where a <use> asks for it
            "script" | "foreignObject" | "symbol" => {}
            _ if tag.contains(':') => {}
            "use" => self.copy(n, e),
            "svg" => self.viewport(n, e, attr(e, "x"), attr(e, "y"), attr(e, "width"), attr(e, "height")),
            _ => self.plain(n, e, tag, &[]),
        }
    }

    fn plain(&mut self, n: NodeId, e: &Elem, tag: &str, but: &[&str]) {
        self.out.push('<');
        self.out.push_str(tag);
        self.attrs(n, e, but);
        self.out.push('>');
        self.children(n);
        self.out.push_str("</");
        self.out.push_str(tag);
        self.out.push('>');
    }

    /// An `<svg>` or `<symbol>` inside the picture, as a group moved and scaled to where
    /// it belongs.
    fn viewport(&mut self, n: NodeId, e: &Elem, x: Option<&str>, y: Option<&str>, w: Option<&str>, h: Option<&str>) {
        let was = self.view;
        let get = |v: Option<&str>, whole: f32, or: f32| v.and_then(|v| length(v, whole)).unwrap_or(or);
        let (x, y, w, h) = (get(x, was.0, 0.0), get(y, was.1, 0.0), get(w, was.0, was.0), get(h, was.1, was.1));
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let (sx, sy, dx, dy) = match view_box(e) {
            Some(vb) => {
                self.view = (vb[2], vb[3]);
                fit(vb, w, h, attr(e, "preserveaspectratio").unwrap_or(""))
            }
            None => {
                self.view = (w, h);
                (1.0, 1.0, 0.0, 0.0)
            }
        };
        self.out.push_str(&format!("<g transform=\"matrix({sx} 0 0 {sy} {} {})\">", x + dx, y + dy));
        self.plain(n, e, "g", PLACING);
        self.out.push_str("</g>");
        self.view = was;
    }

    /// What a `<use>` names, copied to where the `<use>` is. One that names something in
    /// another file, or nothing, draws nothing.
    fn copy(&mut self, u: NodeId, e: &Elem) {
        let Some(id) = attr(e, "href").or_else(|| attr(e, "xlink:href")).and_then(|v| v.trim().strip_prefix('#')).and_then(lookup) else { return };
        if self.depth >= DEEPEST || self.shared.copied > COPIED {
            return;
        }
        let dom = self.dom;
        let ids = self.shared.ids.get_or_insert_with(|| {
            let mut m = HashMap::new();
            for n in 0..dom.nodes.len() as NodeId {
                if let Some(a) = dom.elem(n).and_then(|e| attr(e, "id")).and_then(lookup) {
                    m.entry(a).or_insert(n);
                }
            }
            m
        });
        let Some(&n) = ids.get(&id) else { return };
        let Some(t) = dom.elem(n) else { return };
        let start = self.out.len();
        self.depth += 1;
        self.out.push_str("<g");
        self.attrs(u, e, PLACING);
        self.out.push('>');
        let tag = cased(name(t.tag));
        let own = |k: &str| attr(e, k).or_else(|| attr(t, k));
        match tag {
            "symbol" | "svg" => self.viewport(n, t, attr(e, "x"), attr(e, "y"), own("width"), own("height")),
            "g" | "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "image" | "use" => {
                let (x, y) = (attr(e, "x").and_then(|v| length(v, self.view.0)).unwrap_or(0.0), attr(e, "y").and_then(|v| length(v, self.view.1)).unwrap_or(0.0));
                self.out.push_str(&format!("<g transform=\"translate({x} {y})\">"));
                if tag == "use" { self.copy(n, t) } else { self.plain(n, t, tag, &["id"]) }
                self.out.push_str("</g>");
            }
            _ => {}
        }
        self.out.push_str("</g>");
        // nested copies are counted once, by the outermost
        self.depth -= 1;
        if self.depth == 0 {
            self.shared.copied += self.out.len() - start;
        }
    }
}

/// An address for the markup that the image loader reads back as it was.
pub fn data_url(markup: &str) -> String {
    format!("data:image/svg+xml,{}", markup.replace('%', "%25").replace('+', "%2B"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::dom::t;
    use crate::web::parse::parse;

    #[test]
    fn inline_svg_comes_back_as_a_document() {
        let d = parse(r#"<p><svg viewBox="0 0 16 16" width=16 onclick="x()"><linearGradient id=g gradientUnits="userSpaceOnUse"></linearGradient><path fill="currentColor" d="M0 0h16v8z"/><script>evil()</script></svg></p>"#);
        let n = (0..d.nodes.len() as u32).find(|&n| d.tag(n) == t::svg).unwrap();
        let m = markup(&d, &styles(&d, ""), n, [0x12, 0x34, 0x56, 255], (16.0, 16.0), &mut Shared::default()).unwrap();
        assert!(m.starts_with(r#"<svg viewBox="0 0 16 16" width="16" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">"#), "{m}");
        assert!(m.contains(r#"<linearGradient id="g" gradientUnits="userSpaceOnUse">"#), "{m}");
        assert!(m.contains(r##"fill="#123456""##), "{m}");
        assert!(!m.contains("evil") && !m.contains("onclick"), "{m}");
        assert_eq!(crate::url::percent_decode(&data_url("a+b 100%")["data:image/svg+xml,".len()..]), "a+b 100%");
    }

    fn styles(d: &Dom, css: &str) -> Styles {
        let sheets = [std::sync::Arc::new(crate::web::css::parse_sheet(css))];
        crate::web::style::Cascade { dom: d, sheets: &sheets, vw: 800.0, vh: 600.0 }.run()
    }

    #[test]
    fn css_colours_the_shapes() {
        let d = parse("<a><svg class=i fill=red width=1em height=2em><path fill=blue stroke=green d='M0 0h1'/><circle class=ring /><rect class=off /></svg></a>");
        let st = styles(&d, "svg{font-size:20px} a{color:#112233} a>.i{fill:currentColor} path{stroke:none} .ring{fill:rgba(0,0,255,.5)} .off{display:none}");
        let n = (0..d.nodes.len() as u32).find(|&n| d.tag(n) == t::svg).unwrap();
        let s = st.get(n).unwrap();
        assert_eq!((s.width.get(0.0), s.height.get(0.0)), (Some(20.0), Some(40.0)));
        let m = markup(&d, &st, n, [0, 0, 0, 255], (20.0, 40.0), &mut Shared::default()).unwrap();
        assert!(m.starts_with(r##"<svg fill="#112233" class"##) && !m.contains("red"), "{m}");
        // a shape's own attribute still beats what it inherits
        assert!(m.contains(r##"<path stroke="none" fill="blue""##), "{m}");
        assert!(m.contains(r##"<circle fill="#0000ff" fill-opacity="0.502""##) && !m.contains("rect"), "{m}");
    }

    fn first_svg_with(page: &str, wants: &str, shared: &mut Shared) -> Option<String> {
        let d = parse(page);
        let n = (0..d.nodes.len() as u32).find(|&n| d.tag(n) == t::svg && d.elem(n).is_some_and(|e| attr(e, "class") == Some(wants))).unwrap();
        markup(&d, &styles(&d, ""), n, [0, 0, 0, 255], (24.0, 24.0), shared)
    }

    #[test]
    fn a_symbol_named_by_use_is_copied_into_the_picture() {
        let page = r##"<svg style="display:none"><symbol id="mail" viewBox="0 0 48 48"><path d="M1 2h3"/></symbol></svg>
            <svg class=a><use xlink:href="#mail" fill="red"/></svg><svg class=b viewBox="0 0 10 10"><use href="#mail" x=2 width=4 height=4 /><use href="#none"/><use href="/s.svg#mail"/></svg>"##;
        let a = first_svg_with(page, "a", &mut Shared::default()).unwrap();
        // half size, as the symbol is 48 across and the box 24
        assert!(a.contains(r#"viewBox="0 0 24 24""#) && a.contains(r#"<g fill="red"><g transform="matrix(0.5 0 0 0.5 0 0)">"#) && a.contains(r#"<path d="M1 2h3">"#), "{a}");
        let b = first_svg_with(page, "b", &mut Shared::default()).unwrap();
        assert!(b.contains("matrix(0.083333336 0 0 0.083333336 2 0)") && b.matches("<path").count() == 1, "{b}");
        assert!(!b.contains("<use") && !b.contains("symbol"), "{b}");
        assert!(crate::gui::image::decode(a.as_bytes(), 24, 24).is_some());
    }

    #[test]
    fn use_cannot_run_away() {
        // one that names itself ends
        let own = first_svg_with(r##"<svg class=a><g id=x><path d="M0 0h1"/><use href="#x"/></g></svg>"##, "a", &mut Shared::default()).unwrap();
        assert!(own.matches("<path").count() <= DEEPEST as usize + 1);
        // each level names the next ten times: ten million paths, if let
        let mut page = String::from("<svg class=a><use href='#l0'/></svg><svg>");
        for i in 0..7 {
            page += &format!("<symbol id=l{i}>{}</symbol>", format!("<use href='#l{}'/>", i + 1).repeat(10));
        }
        page += "<symbol id=l7><path d='M0 0h1'/></symbol></svg>";
        let t = std::time::Instant::now();
        assert!(first_svg_with(&page, "a", &mut Shared::default()).is_none());
        assert!(t.elapsed().as_millis() < 1000);
        // and a page stops copying once it has had its share
        let mut spent = Shared { copied: COPIED + 1, ..Default::default() };
        assert!(!first_svg_with("<svg class=a><use href='#p'/></svg><svg><path id=p d='M0 0h1'/></svg>", "a", &mut spent).unwrap().contains("<path"));
    }
}
