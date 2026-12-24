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
fn decode(jobs: Vec<(u32, Arc<[u8]>, u32, u32)>, tab: u64, seq: u64, shared: Arc<Shared>) {
    std::thread::spawn(move || {
        for (id, raw, w, h) in jobs {
            let px = image::decode(&raw, w, h);
            shared.post(Msg::Pixels { tab, seq, id, px });
        }
    });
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
            decode(jobs, t.id, t.seq, self.shared.clone());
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
            if let Some((pw, ph, px)) = image::decode(raw, (w * k).ceil() as u32, (h * k).ceil() as u32)
                && let Ok(img) = self.gpu.image(pw, ph, &px)
            {
                t.tex.insert(id, img);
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
