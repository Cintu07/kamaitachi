//! Panels drawn over a Chromium page. Chromium's view is a window of its own on top of
//! ours, so anything we draw there is behind it. Instead of hiding the page, each panel
//! is cut out of the view's shape: ours shows through the hole, clicks in it come to
//! us, and the page goes on running around it.

use super::*;
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_DIFF};

/// A hole: a panel in window device px, and how round its corners are.
pub(super) type Hole = ([i32; 4], i32);

/// The holes that fall on a view at `v`, measured from the view's own corner.
fn holes_on(v: [i32; 4], holes: &[Hole]) -> Vec<Hole> {
    holes
        .iter()
        .filter(|([l, t, r, b], _)| *l < v[2] && *r > v[0] && *t < v[3] && *b > v[1])
        .map(|&([l, t, r, b], round)| ([l - v[0], t - v[1], r - v[0], b - v[1]], round))
        .collect()
}

impl App {
    /// Notes a panel drawn this frame that a Chromium page must not hide.
    pub(super) fn over_page(&mut self, r: Rect, radius: f32) {
        let k = self.scale;
        self.panels.push(([(r.x * k).round() as i32, (r.y * k).round() as i32, ((r.x + r.w) * k).round() as i32, ((r.y + r.h) * k).round() as i32], (radius * k * 2.0).round() as i32));
    }

    /// Cuts this frame's panels out of the Chromium views. Costs nothing on frames where
    /// no panel has moved.
    pub(super) fn cut_views(&mut self) {
        let mut want = Vec::new();
        for i in [Some(self.cur), self.other_pane()].into_iter().flatten() {
            let t = &self.tabs[i];
            if let Some(f) = t.full.as_ref().filter(|_| t.full_mode)
                && let Some(h) = full::window_of(&f.ctl, self.hwnd)
            {
                let mut r = RECT::default();
                unsafe {
                    let _ = GetWindowRect(h, &mut r);
                    let mut at = POINT { x: r.left, y: r.top };
                    let _ = ScreenToClient(self.hwnd, &mut at);
                    let v = [at.x, at.y, at.x + r.right - r.left, at.y + r.bottom - r.top];
                    want.push((h.0 as isize, v, holes_on(v, &self.panels)));
                }
            }
        }
        if want == self.cut {
            return;
        }
        for (h, v, holes) in &want {
            unsafe {
                let hwnd = HWND(*h as *mut _);
                if holes.is_empty() {
                    SetWindowRgn(hwnd, None, true);
                    continue;
                }
                let whole = CreateRectRgn(0, 0, v[2] - v[0], v[3] - v[1]);
                for &([l, t, r, b], round) in holes {
                    let hole = CreateRoundRectRgn(l, t, r + 1, b + 1, round, round);
                    CombineRgn(Some(whole), Some(whole), Some(hole), RGN_DIFF);
                    let _ = DeleteObject(hole.into());
                }
                // the window owns the region from here on
                SetWindowRgn(hwnd, Some(whole), true);
            }
        }
        // a view that is no longer in front gets its whole shape back
        for (h, _, holes) in &self.cut {
            let hwnd = HWND(*h as *mut _);
            if !holes.is_empty() && !want.iter().any(|w| w.0 == *h) && unsafe { IsWindow(Some(hwnd)).as_bool() } {
                unsafe { SetWindowRgn(hwnd, None, true) };
            }
        }
        self.cut = want;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holes_are_measured_from_the_view_and_others_are_left_out() {
        let v = [300, 10, 1300, 900];
        assert_eq!(holes_on(v, &[([500, 100, 900, 160], 28)]), vec![([200, 90, 600, 150], 28)]);
        // one that reaches past the edge still counts, one beside the view does not
        assert_eq!(holes_on(v, &[([250, 100, 400, 160], 8), ([10, 100, 290, 160], 8)]), vec![([-50, 90, 100, 150], 8)]);
    }
}
