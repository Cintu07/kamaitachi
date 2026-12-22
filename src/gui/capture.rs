//! Pictures of a page. Ctrl+Shift+X keeps the part you can see, in Downloads and on the
//! clipboard. Ctrl+Alt+X keeps the whole page in Downloads.
//!
//! A long page is drawn a screenful at a time and each one goes straight into the png,
//! so it takes the memory of one screen however long the page is.

use super::*;

/// The tallest picture, in device px. Past this many programs cannot open the file.
const TALLEST: u32 = 32_000;

/// The first row of each screenful of a picture `total` rows tall, and how many of its
/// rows to keep.
fn screens(total: u32, screen: u32) -> Vec<(u32, u32)> {
    (0..total.div_ceil(screen.max(1))).map(|n| (n * screen, screen.min(total - n * screen))).collect()
}

/// The rows of `h` lines of a picture, cut out of a frame `fw` wide, as bgr.
fn cut(frame: &[u8], fw: usize, x: usize, y: usize, w: usize, h: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(w * h * 3);
    for row in y..y + h {
        for px in frame[(row * fw + x) * 4..(row * fw + x + w) * 4].as_chunks::<4>().0 {
            out.extend_from_slice(&px[..3]);
        }
    }
    out
}

impl App {
    /// A name for a picture of the page in front: its site and the time.
    fn picture_name(&self) -> String {
        let t = self.tab();
        let host = host_of(&t.url);
        let site: String = host.trim_start_matches("www.").chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')).take(60).collect();
        let now = (crate::sys::now_unix() as i64 + places::local_offset()).max(0);
        let (y, m, d) = crate::adapters::civil_from_days(now / 86_400);
        let s = now % 86_400;
        format!("{} {y}-{m:02}-{d:02} {:02}.{:02}.{:02}.png", if site.is_empty() { "page" } else { &site }, s / 3600, s / 60 % 60, s % 60)
    }

    /// The page in front and nothing else, drawn at its scroll: where it is in the frame
    /// (x, y, w, h), the frame's width, and the frame.
    fn page_frame(&mut self) -> Option<([usize; 4], usize, Vec<u8>)> {
        let b = self.page_box();
        let k = self.scale;
        self.capturing = true;
        self.gpu.begin(sk().field);
        let card = self.card_colour();
        self.rect(b, card, 0.0);
        self.draw_page();
        self.capturing = false;
        self.gpu.draw().ok()?;
        let (fw, fh, px) = self.gpu.capture().ok()?;
        let (x, y) = ((b.x * k).round() as usize, (b.y * k).round() as usize);
        let (w, h) = (((b.w * k) as usize).min((fw as usize).saturating_sub(x)), ((b.h * k) as usize).min((fh as usize).saturating_sub(y)));
        (w > 0 && h > 0).then_some(([x, y, w, h], fw as usize, px))
    }

    /// Ctrl+Shift+X, or Ctrl+Alt+X for the whole page.
    pub(super) fn capture(&mut self, whole: bool) {
        let t = self.tab();
        if t.full_mode {
            return match &t.full {
                Some(f) => full::picture(&f.wv, whole),
                None => self.say("the page is still opening"),
            };
        }
        let name = self.picture_name();
        let path = places::free_path(&name);
        let done = if whole && self.tab().dl.is_some() { self.capture_whole(&path) } else { self.capture_seen(&path) };
        self.kept_picture(done.then_some(path));
    }

    fn capture_seen(&mut self, path: &std::path::Path) -> bool {
        let Some(([x, y, w, h], fw, px)) = self.page_frame() else { return false };
        let rows = cut(&px, fw, x, y, w, h);
        let Some(mut png) = image::PngFile::new(path, w as u32, h as u32) else { return false };
        let ok = png.rows(&rows) && png.done();
        if ok {
            self.copy_picture(w, h, &rows);
        }
        ok
    }

    fn capture_whole(&mut self, path: &std::path::Path) -> bool {
        let k = self.k();
        let (scroll, target) = (self.tab().scroll, self.tab().target);
        let total = ((self.tab().dl.as_ref().map_or(0.0, |d| d.height) * k).ceil() as u32).clamp(1, TALLEST);
        self.tab_mut().scroll = 0.0;
        let ok = (|| {
            let ([x, y, w, h], _, _) = self.page_frame()?;
            let mut png = image::PngFile::new(path, w as u32, total)?;
            for (first, keep) in screens(total, h as u32) {
                self.tab_mut().scroll = first as f32 / k;
                // the pictures of this screenful, which may not have been decoded yet
                let top = first as f32 / k;
                self.pics_now(top, top + keep as f32 / k);
                let (_, fw, px) = self.page_frame()?;
                if !png.rows(&cut(&px, fw, x, y, w, keep as usize)) {
                    return None;
                }
            }
            png.done().then_some(())
        })();
        let t = self.tab_mut();
        (t.scroll, t.target) = (scroll, target);
        ok.is_some()
    }

    /// A picture Chromium took of its page.
    pub(super) fn chromium_picture(&mut self, png: Option<Vec<u8>>, whole: bool) {
        let Some(png) = png else { return self.kept_picture(None) };
        let path = places::free_path(&self.picture_name());
        let ok = std::fs::write(&path, &png).is_ok();
        if ok
            && !whole
            && let Some((w, h)) = image::size(&png)
            && let Some((w, h, px)) = image::decode(&png, w, h)
        {
            let (w, h) = (w as usize, h as usize);
            self.copy_picture(w, h, &cut(&px, w, 0, 0, w, h));
        }
        self.kept_picture(ok.then_some(path));
    }

    /// Puts a picture in the downloads list and says so, or says it did not work.
    fn kept_picture(&mut self, path: Option<std::path::PathBuf>) {
        match path {
            Some(p) => {
                let from = self.tab().url.clone();
                places::note_download(&p, &from);
                self.say(&format!("picture kept in Downloads: {}", p.file_name().unwrap_or_default().to_string_lossy()));
            }
            None => self.say("the picture could not be saved"),
        }
        self.render();
    }

    /// Puts a bgr picture on the clipboard, for pasting into anything.
    fn copy_picture(&self, w: usize, h: usize, bgr: &[u8]) {
        let stride = (w * 3).div_ceil(4) * 4;
        let mut dib = Vec::with_capacity(40 + stride * h);
        for v in [40u32, w as u32, h as u32, 1 | 24 << 16, 0, (stride * h) as u32, 0, 0, 0, 0] {
            dib.extend_from_slice(&v.to_le_bytes());
        }
        // a dib starts with its bottom row, and each row ends on four bytes
        for row in bgr.chunks_exact(w * 3).rev() {
            dib.extend_from_slice(row);
            dib.resize(dib.len() + stride - w * 3, 0);
        }
        unsafe {
            if testing() || OpenClipboard(Some(self.hwnd)).is_err() {
                return;
            }
            let _ = EmptyClipboard();
            if let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, dib.len()) {
                let p = GlobalLock(m) as *mut u8;
                if !p.is_null() {
                    std::ptr::copy_nonoverlapping(dib.as_ptr(), p, dib.len());
                    let _ = GlobalUnlock(m);
                    // 8 is CF_DIB
                    let _ = SetClipboardData(8, Some(HANDLE(m.0)));
                }
            }
            let _ = CloseClipboard();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenfuls_cover_every_row_once() {
        for (total, screen) in [(1, 700), (700, 700), (701, 700), (31_999, 913)] {
            let s = screens(total, screen);
            assert_eq!(s.iter().map(|x| x.1).sum::<u32>(), total);
            assert!(s.windows(2).all(|p| p[0].0 + p[0].1 == p[1].0));
        }
    }

    #[test]
    fn a_cut_keeps_the_right_pixels() {
        // a frame 3 wide and 2 tall; each pixel's blue is its number
        let frame: Vec<u8> = (0..6u8).flat_map(|n| [n, 0, 0, 255]).collect();
        assert_eq!(cut(&frame, 3, 1, 1, 2, 1), vec![4, 0, 0, 5, 0, 0]);
    }
}
