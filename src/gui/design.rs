//! Every size, shade and timing the window is drawn with, in one place, so the column,
//! the card, the address field, the menus and the notes all agree with each other.
//!
//! Sizes are css px. Shades are the ink laid thinly over whatever is under them instead
//! of greys of their own: on glass a hover then darkens the glass a little, where a flat
//! grey would sit on it like a sticker, and on marble it keeps the marble's warmth.

use super::*;

// ---- the frame ----

/// The band at the top of the column that back, forward and reload sit in.
pub(super) const STRIP: f32 = 52.0;
/// Room around the card on its free sides.
pub(super) const CARD_GAP: f32 = 8.0;
pub(super) const CARD_RADIUS: f32 = 10.0;
/// What the column keeps clear on each side of its rows.
pub(super) const PAD: f32 = 10.0;

// ---- rows in the column ----

pub(super) const ROW: f32 = 28.0;
pub(super) const ROW_ROOMY: f32 = 36.0;
/// Between one row and the next.
pub(super) const ROW_GAP: f32 = 2.0;
pub(super) const ROW_RADIUS: f32 = 9.0;
pub(super) const TITLE: f32 = 12.5;
pub(super) const TITLE_ROOMY: f32 = 14.0;
/// A row's parts, left to right: its air, the site's mark, a gap, the title, then the
/// slot the close button takes (kept while empty so the title never moves under the
/// pointer) and the air at the right.
pub(super) const LEAD: f32 = 11.0;
pub(super) const MARK: f32 = 15.0;
pub(super) const SPACING: f32 = 6.0;
pub(super) const CLOSE_SLOT: f32 = 15.0;
pub(super) const TRAIL: f32 = 7.0;
/// Pinned tabs: tiles in rows across the top of the column.
pub(super) const TILE: f32 = 34.0;
pub(super) const TILE_GAP: f32 = 6.0;

/// Back, forward, reload, and the buttons at the column's foot.
pub(super) const DOOR: f32 = 26.0;
pub(super) const DOOR_GAP: f32 = 4.0;
pub(super) const DOOR_RADIUS: f32 = 7.0;

// ---- the address field and other panels ----

pub(super) const FIELD_W: f32 = 560.0;
/// The field: one line of 22, with 14 above and below it.
pub(super) const FIELD_H: f32 = 50.0;
pub(super) const FIELD_PAD: f32 = 22.0;
pub(super) const FIELD_TEXT: f32 = 15.5;
/// Where the words start in the field, after the search glyph.
pub(super) const FIELD_INSET: f32 = 44.0;
pub(super) const PANEL_RADIUS: f32 = 14.0;
/// The list of suggestions is its own panel under the field, this far below it.
pub(super) const LIST_GAP: f32 = 8.0;
pub(super) const LIST_PAD: f32 = 6.0;
pub(super) const OFFER: f32 = 36.0;
pub(super) const OFFER_TEXT: f32 = 13.0;

// ---- shadows: (how dark, how soft, how far down) ----

pub(super) struct Shadow {
    pub alpha: f32,
    pub blur: f32,
    pub y: f32,
}

/// Under the card: barely there, enough to lift the page off the marble.
pub(super) const CARD_SHADOW: Shadow = Shadow { alpha: 0.07, blur: 6.0, y: 1.0 };
/// Under the address field over a page.
pub(super) const FIELD_SHADOW: Shadow = Shadow { alpha: 0.06, blur: 24.0, y: 8.0 };
/// Under the list of suggestions, menus and notes, which stand further off the page.
pub(super) const LIST_SHADOW: Shadow = Shadow { alpha: 0.14, blur: 20.0, y: 6.0 };

// ---- motion ----

/// A spring, by how long one swing takes and how much it is held back (1 is no
/// overshoot at all). Things that move a distance use one, so they land rather than
/// stop.
#[derive(Clone, Copy)]
pub(super) struct Spring {
    pub response: f32,
    pub damping: f32,
}

/// A tab growing into the column, the column's rows making room.
pub(super) const GLIDE: Spring = Spring { response: 0.34, damping: 0.82 };
/// Panels settling into place.
pub(super) const SETTLE: Spring = Spring { response: 0.30, damping: 0.86 };
/// A closed tab folding away: quicker than anything arriving.
pub(super) const FOLD: Spring = Spring { response: 0.14, damping: 0.86 };
/// Fades: what is under the pointer, a list coming up.
pub(super) const QUICK_MS: f32 = 140.0;
pub(super) const LIGHT_MS: f32 = 160.0;
/// How far a button gives under a press.
pub(super) const GIVE: f32 = 0.97;

impl Spring {
    /// Where the spring is `t` seconds after letting go, from 0 to 1 and a little past.
    pub fn at(self, t: f32) -> f32 {
        if t <= 0.0 {
            return 0.0;
        }
        let w0 = std::f32::consts::TAU / self.response;
        let z = self.damping.min(0.999);
        let wd = w0 * (1.0 - z * z).sqrt();
        let decay = (-z * w0 * t).exp();
        1.0 - decay * ((wd * t).cos() + z * w0 / wd * (wd * t).sin())
    }

    /// How long it takes to come within half a percent of where it lands, in ms.
    pub fn ms(self) -> f32 {
        let w0 = std::f32::consts::TAU / self.response;
        200f32.ln() / (self.damping * w0) * 1000.0
    }

    /// Where a spring let go at `at` is now; 1 when there is none.
    pub fn part(self, at: Option<Instant>) -> f32 {
        at.map_or(1.0, |a| {
            let t = a.elapsed().as_secs_f32();
            if t * 1000.0 >= self.ms() { 1.0 } else { self.at(t) }
        })
    }
}

// ---- shades ----

/// The ink, at `a` of full strength, to lay over the frame or a panel.
fn shade(a: f32) -> Rgba {
    let s = sk();
    let c = if s.light { s.text } else { [255, 255, 255, 255] };
    [c[0], c[1], c[2], (a * 255.0).round() as u8]
}

/// The tab you are on.
pub(super) fn wash() -> Rgba {
    shade(if sk().light { 0.0628 } else { 0.0865 })
}

/// What is under the pointer.
pub(super) fn hover() -> Rgba {
    shade(if sk().light { 0.0419 } else { 0.0595 })
}

/// A pinned tab at rest.
pub(super) fn tile() -> Rgba {
    shade(if sk().light { 0.0314 } else { 0.0432 })
}

/// The pinned tab you are on.
pub(super) fn tile_live() -> Rgba {
    shade(if sk().light { 0.0995 } else { 0.1243 })
}

/// A row under the pointer, on a panel (the field's list, a menu) instead of the frame.
pub(super) fn panel_hover() -> Rgba {
    shade(if sk().light { 0.035 } else { 0.06 })
}

/// The row picked with the keys, on a panel.
pub(super) fn panel_wash() -> Rgba {
    shade(if sk().light { 0.063 } else { 0.09 })
}

/// The ground of the browser's own pages: by day a little of the frame's tint over the
/// card's white, so each look's pages lean the way its frame does; at night the card.
pub(super) fn page_ground() -> Rgba {
    let s = sk();
    if s.light { mix(s.field, [s.frame[0], s.frame[1], s.frame[2], 255], 0.4) } else { s.field }
}

/// A colour part of the way to another, for ink that warms up under the pointer.
pub(super) fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2]), m(a[3], b[3])]
}

/// A rectangle shrunk about its middle, for a press.
pub(super) fn give(r: Rect, k: f32) -> Rect {
    let (dw, dh) = (r.w * (1.0 - k), r.h * (1.0 - k));
    Rect::new(r.x + dw / 2.0, r.y + dh / 2.0, r.w - dw, r.h - dh)
}

impl App {
    /// A soft shadow under a rounded panel: a few rounded rectangles, each a little
    /// larger and fainter, which add up to a blur without blurring anything. Only for
    /// panels; the card's is drawn round its edges (card_shadow), since filling a shape
    /// the size of the page would make the painter visit every pixel of it.
    pub(super) fn shadow(&mut self, r: Rect, radius: f32, sh: &Shadow, fade: f32) {
        const LAYERS: usize = 4;
        let total = sh.alpha * fade.clamp(0.0, 1.0);
        for i in 0..LAYERS {
            let spread = sh.blur * 0.5 * (i + 1) as f32 / LAYERS as f32;
            // the layers overlap, so right at the edge all of them add up: half the
            // strength there, as a blur would have, fading to nothing at the outside
            let a = (total / (2 * LAYERS) as f32 * 255.0 * if sk().light { 1.0 } else { 2.2 }).round().min(255.0) as u8;
            let rr = Rect::new(r.x - spread, r.y - spread + sh.y, r.w + 2.0 * spread, r.h + 2.0 * spread);
            self.rect(rr, [0, 0, 0, a], radius + spread);
        }
    }

    /// The card's shadow: three thin bands round its outside edges and a ring at each
    /// corner, so the page inside is never drawn over twice.
    pub(super) fn card_shadow(&mut self, b: Rect) {
        let sh = CARD_SHADOW;
        let (k, r) = (self.scale, CARD_RADIUS);
        let light = sk().light;
        for i in 0..3 {
            let d = 1.0 + i as f32 * sh.blur / 3.0;
            let a = (sh.alpha / 3.0 * 255.0 * if light { 1.0 } else { 2.2 } * (1.0 - i as f32 * 0.25)).round() as u8;
            let c = [0, 0, 0, a];
            let o = Rect::new(b.x - d, b.y - d + sh.y, b.w + 2.0 * d, b.h + 2.0 * d);
            let rr = r + d;
            let (x0, y0, x1, y1) = (o.x * k, o.y * k, (o.x + o.w) * k, (o.y + o.h) * k);
            let (rk, w) = (rr * k, (sh.blur / 3.0).max(1.0) * k);
            for clip in [[x0, y0, x0 + rk, y0 + rk], [x1 - rk, y0, x1, y0 + rk], [x0, y1 - rk, x0 + rk, y1], [x1 - rk, y1 - rk, x1, y1]] {
                self.gpu.ring(x0, y0, x1 - x0, y1 - y0, w, c, rk, clip);
            }
            self.gpu.rect(x0 + rk, y0, x1 - x0 - 2.0 * rk, w, c, 0.0, gpu::NO_CLIP);
            self.gpu.rect(x0 + rk, y1 - w, x1 - x0 - 2.0 * rk, w, c, 0.0, gpu::NO_CLIP);
            self.gpu.rect(x0, y0 + rk, w, y1 - y0 - 2.0 * rk, c, 0.0, gpu::NO_CLIP);
            self.gpu.rect(x1 - w, y0 + rk, w, y1 - y0 - 2.0 * rk, c, 0.0, gpu::NO_CLIP);
        }
    }

    /// A one-pixel line round a rounded rectangle.
    pub(super) fn outline(&mut self, r: Rect, radius: f32, c: Rgba) {
        let k = self.scale;
        self.gpu.ring(r.x * k, r.y * k, r.w * k, r.h * k, 1.0, c, radius * k, gpu::NO_CLIP);
    }

    /// A raised panel: its shadow, its face and its edge.
    pub(super) fn panel(&mut self, r: Rect, radius: f32, sh: &Shadow, fade: f32) {
        let s = sk();
        self.over_page(r, radius);
        self.shadow(r, radius, sh, fade);
        self.rect(r, motion::fade(s.field, fade), radius);
        self.outline(r, radius, motion::fade(s.hairline, fade));
    }

    /// How far a button gives: GIVE while it is held down, else 1.
    pub(super) fn give_of(&self, hit: Hit) -> f32 {
        if self.pressed == Some(hit) { GIVE } else { 1.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn springs_start_still_and_land() {
        for s in [GLIDE, SETTLE, FOLD] {
            assert_eq!(s.at(0.0), 0.0);
            assert!((s.at(s.ms() / 1000.0) - 1.0).abs() < 0.01);
            // a little past and back, never far
            let most = (1..200).map(|i| s.at(i as f32 / 200.0)).fold(0.0, f32::max);
            assert!(most < 1.03, "{most}");
        }
        assert!(FOLD.ms() < GLIDE.ms());
    }
}
