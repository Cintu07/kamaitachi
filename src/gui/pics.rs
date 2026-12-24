//! Pictures are decoded when they come near the screen and let go when they are far
//! from it. A page keeps each picture as it came, compressed, which is a tenth of its
//! size or less; only the ones within a couple of screens of where you are reading are
//! decoded. The Rust book on one page held 25 MB of decoded pictures this way before.

use super::*;

/// How far ahead and behind of the screen pictures are decoded, and how far away a
/// decoded one is let go, in screens.
const NEAR: f32 = 2.0;
const FAR: f32 = 5.0;

/// Where one picture is drawn, to know when it comes near.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    id: u32,
    top: f32,
    bottom: f32,
}

/// What a tab keeps of its pictures besides what is decoded.
#[derive(Default)]
pub(super) struct Pics {
    /// each picture as it came, by id
    pub raw: Vec<Option<Arc<[u8]>>>,
    /// the largest each picture is shown, css px
    want: HashMap<u32, (f32, f32)>,
    spots: Vec<Spot>,
    /// the display list the spots were taken from: its item count and height
    sig: (usize, u32),
    /// dark drawings are turned light, for a page that is
    flip: bool,
    /// being decoded now
    pub busy: std::collections::HashSet<u32>,
}

impl Pics {
    pub fn new(raw: Vec<Option<Vec<u8>>>) -> Pics {
        Pics { raw: raw.into_iter().map(|b| b.map(Arc::from)).collect(), ..Default::default() }
    }

    /// Laying a page out again can draw an inline SVG at a size it did not have before,
    /// which is a new picture. Those hold all there is to them, so nothing is fetched.
    fn take_inline(&mut self, images: &Images) {
        for u in images.urls.iter().skip(self.raw.len()) {
            let own = u.strip_prefix("data:image/svg+xml,").map(|m| Arc::from(crate::url::percent_decode(m).into_bytes()));
            self.raw.push(own);
            self.sig = (0, 0);
        }
    }

    /// The page was laid out again, so every picture may have moved.
    pub fn moved(&mut self) {
        self.sig = (0, 0);
    }

    /// Takes the pictures' places from a display list that changed.
    fn take_spots(&mut self, dl: &DisplayList) {
        let sig = (dl.items.len(), dl.height as u32);
        if sig == self.sig {
            return;
        }
        self.sig = sig;
        self.spots.clear();
        self.want.clear();
        for it in &dl.items {
            if let Item::Image { r, img, .. } = it
                && r.w > 0.0
                && self.raw.get(*img as usize).is_some_and(Option::is_some)
            {
                self.spots.push(Spot { id: *img, top: r.y, bottom: r.y + r.h });
                let e = self.want.entry(*img).or_insert((0.0, 0.0));
                e.0 = e.0.max(r.w);
                e.1 = e.1.max(r.h);
            }
        }
    }

    /// The pictures shown anywhere between `a` and `b`.
    fn between(&self, a: f32, b: f32) -> std::collections::HashSet<u32> {
        self.spots.iter().filter(|s| s.bottom >= a && s.top <= b).map(|s| s.id).collect()
    }
}

/// Decodes pictures off the window's thread, each sent back as it is ready.
fn decode(jobs: Vec<(u32, Arc<[u8]>, u32, u32)>, flip: bool, tab: u64, seq: u64, shared: Arc<Shared>) {
    std::thread::spawn(move || {
        for (id, raw, w, h) in jobs {
            let mut px = image::decode(&raw, w, h);
            if flip && let Some((_, _, px)) = &mut px {
                lighten(px);
            }
            shared.post(Msg::Pixels { tab, seq, id, px });
        }
    });
}

/// Turns the black of a drawing with nothing behind it white, so a logo made for a white
/// page shows on one that was darkened. A photo, or a drawing that brings its own
/// background, is left alone. `px` is premultiplied BGRA.
fn lighten(px: &mut [u8]) {
    let ink = |p: &[u8]| {
        let (hi, lo) = (p[0].max(p[1]).max(p[2]) as u32, p[0].min(p[1]).min(p[2]) as u32);
        let a = p[3] as u32;
        a > 0 && hi * 255 < 110 * a && (hi - lo) * 255 < 40 * a
    };
    let all = px.len() / 4;
    let (mut clear, mut black, mut solid) = (0, 0, 0);
    // a drawing has a few colours, a photo hundreds: 5 bits of each channel, one bit a colour
    let mut seen = vec![0u64; 512];
    for p in px.chunks_exact(4) {
        if p[3] < 32 {
            clear += 1;
        } else if p[3] >= 250 {
            solid += 1;
            black += ink(p) as usize;
            let c = (p[0] as usize >> 3) << 10 | (p[1] as usize >> 3) << 5 | p[2] as usize >> 3;
            seen[c >> 6] |= 1 << (c & 63);
        }
    }
    let colours: u32 = seen.iter().map(|w| w.count_ones()).sum();
    if clear * 10 < all || black * 10 < solid || black == 0 || colours > 64 {
        return;
    }
    for p in px.chunks_exact_mut(4) {
        if ink(p) {
            for k in 0..3 {
                p[k] = p[3] - p[k].min(p[3]);
            }
        }
    }
}

impl App {
    /// Decodes the pictures near the screen in tab `i` and lets go of the far ones. Cheap
    /// when nothing moved: it looks only at where the pictures are.
    pub(super) fn feed_pics(&mut self, i: usize) {
        let (vh, k) = (self.view_h(), self.k());
        let t = &mut self.tabs[i];
        let (Some(dl), Some(pics)) = (t.dl.as_ref(), t.pics.as_mut()) else { return };
        if t.full_mode {
            return;
        }
        if let Some(p) = &t.page {
            pics.take_inline(&p.images);
        }
        pics.take_spots(dl);
        let flip = darkened(dl);
        if flip != pics.flip {
            pics.flip = flip;
            t.tex.clear();
        }
        let near = pics.between(t.scroll - NEAR * vh, t.scroll + (1.0 + NEAR) * vh);
        let keep = pics.between(t.scroll - FAR * vh, t.scroll + (1.0 + FAR) * vh);
        t.tex.retain(|id, _| keep.contains(id));
        let mut jobs = Vec::new();
        for id in near {
            if t.tex.contains_key(&id) || pics.busy.contains(&id) {
                continue;
            }
            let (Some(Some(raw)), Some(&(w, h))) = (pics.raw.get(id as usize), pics.want.get(&id)) else { continue };
            pics.busy.insert(id);
            jobs.push((id, raw.clone(), (w * k).ceil() as u32, (h * k).ceil() as u32));
        }
        if !jobs.is_empty() {
            decode(jobs, flip, t.id, t.seq, self.shared.clone());
        }
    }

    /// Decodes, now, every picture between `a` and `b` on the page in front, for a
    /// picture of the page that cannot wait.
    pub(super) fn pics_now(&mut self, a: f32, b: f32) {
        let k = self.k();
        let c = self.cur;
        let t = &mut self.tabs[c];
        let (Some(dl), Some(pics)) = (t.dl.as_ref(), t.pics.as_mut()) else { return };
        pics.take_spots(dl);
        for id in pics.between(a, b) {
            if t.tex.contains_key(&id) {
                continue;
            }
            let (Some(Some(raw)), Some(&(w, h))) = (pics.raw.get(id as usize), pics.want.get(&id)) else { continue };
            if let Some((pw, ph, mut px)) = image::decode(raw, (w * k).ceil() as u32, (h * k).ceil() as u32) {
                if pics.flip {
                    lighten(&mut px);
                }
                if let Ok(img) = self.gpu.image(pw, ph, &px) {
                    t.tex.insert(id, img);
                }
            }
        }
    }

    /// A picture is decoded.
    pub(super) fn got_pixels(&mut self, tab: u64, seq: u64, id: u32, px: Option<(u32, u32, Vec<u8>)>) {
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab && t.seq == seq) else { return };
        if let Some(p) = t.pics.as_mut() {
            p.busy.remove(&id);
        }
        if let Some((w, h, px)) = px
            && let Ok(img) = self.gpu.image(w, h, &px)
        {
            t.tex.insert(id, img);
        }
    }
}

/// Whether a page drawn light is turned dark: only in a dark look, when that is on, and
/// when the page has no dark colours of its own.
pub(super) fn darkened(dl: &DisplayList) -> bool {
    !sk().light && prefs::get().darken && colour::luminance(dl.bg) > 0.35
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_black_logo_turns_light_and_a_photo_does_not() {
        let mut logo = [[0u8, 0, 0, 0]; 60].concat();
        logo.extend([[10u8, 10, 10, 255]; 30].concat());
        logo.extend([[20u8, 20, 200, 255]; 10].concat());
        // half see-through at the edge of a letter, premultiplied
        logo.extend([5, 5, 5, 128]);
        lighten(&mut logo);
        assert_eq!(logo[240..244], [245, 245, 245, 255]);
        assert_eq!(logo[360..364], [20, 20, 200, 255]);
        assert_eq!(logo[400..404], [123, 123, 123, 128]);
        // nothing see-through: it has its own background
        let mut card = [[10u8, 10, 10, 255]; 50].concat();
        card.extend([[255u8, 255, 255, 255]; 50].concat());
        let was = card.clone();
        lighten(&mut card);
        assert_eq!(card, was);
        // a cut-out photo: see-through round it, and many colours
        let mut photo = [[0u8, 0, 0, 0]; 60].concat();
        photo.extend((0..200u8).flat_map(|v| [v, v / 2, v / 3, 255]));
        let was = photo.clone();
        lighten(&mut photo);
        assert_eq!(photo, was);
    }
}
