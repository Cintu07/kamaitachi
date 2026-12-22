//! SVG written in a page, `<svg>...</svg>`, turned back into a document of its own so it
//! is drawn the way an SVG file is. The parser keeps names in lower case, as html does,
//! and SVG's mixed-case names are put back. `currentColor`, the way most icons take the
//! colour of the text around them, becomes that colour.

use super::dom::{name, Dom, Kind, NodeId};
use super::Rgba;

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

/// The `<svg>` at `n` as a document of its own, drawn in `color` where it says
/// currentColor. None when there is too much of it.
pub fn markup(dom: &Dom, n: NodeId, color: Rgba) -> Option<String> {
    let colour = format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2]);
    let mut out = String::new();
    write(dom, n, &colour, true, &mut out);
    (out.len() <= LARGEST).then_some(out)
}

fn write(dom: &Dom, n: NodeId, colour: &str, root: bool, out: &mut String) {
    if out.len() > LARGEST {
        return;
    }
    match &dom.nodes[n as usize].kind {
        Kind::Text(t) => escape(t, out),
        Kind::Elem(e) => {
            let tag = cased(name(e.tag));
            // scripts do nothing in a picture, and foreignObject holds html Direct2D cannot draw
            if matches!(tag, "script" | "foreignObject") {
                return;
            }
            out.push('<');
            out.push_str(tag);
            let mut ns = false;
            for (a, v) in &e.attrs {
                let an = name(*a);
                // the browser's own notes, and handlers that would never run
                if an.starts_with('\u{1}') || an.starts_with("on") {
                    continue;
                }
                ns |= an == "xmlns";
                out.push(' ');
                out.push_str(cased(an));
                out.push_str("=\"");
                let v = if v.eq_ignore_ascii_case("currentcolor") { colour.to_string() } else { v.replace("currentColor", colour).replace("currentcolor", colour) };
                escape(&v, out);
                out.push('"');
            }
            if root && !ns {
                out.push_str(" xmlns=\"http://www.w3.org/2000/svg\"");
            }
            out.push('>');
            for c in dom.children(n) {
                write(dom, c, colour, false, out);
            }
            out.push_str("</");
            out.push_str(tag);
            out.push('>');
        }
        _ => {}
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
        let m = markup(&d, n, [0x12, 0x34, 0x56, 255]).unwrap();
        assert!(m.starts_with(r#"<svg viewBox="0 0 16 16" width="16" xmlns="http://www.w3.org/2000/svg">"#), "{m}");
        assert!(m.contains(r#"<linearGradient id="g" gradientUnits="userSpaceOnUse">"#), "{m}");
        assert!(m.contains(r##"fill="#123456""##), "{m}");
        assert!(!m.contains("evil") && !m.contains("onclick"), "{m}");
        assert_eq!(crate::url::percent_decode(&data_url("a+b 100%")["data:image/svg+xml,".len()..]), "a+b 100%");
    }
}
