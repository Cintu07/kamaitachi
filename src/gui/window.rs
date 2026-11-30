//! The window without Windows' title bar. The column (or the strip of tabs) reaches the
//! top of the window, the empty part of its top band drags the window, and minimise,
//! maximise and close are drawn there, small, in the window's own colours. With the
//! column put away the page keeps a thin band above it for them.
//!
//! Windows still draws the resize borders and the shadow: WM_NCCALCSIZE keeps what
//! Windows asks for on the left, right and bottom and only gives the top back.

use super::design::{self, DOOR, DOOR_GAP, PAD, STRIP};
use super::prefs::{self, Side};
use super::*;

/// The band above the page while the column is away.
pub(super) const BAND: f32 = 32.0;
/// The buttons in that band, as wide as Windows' own.
const BAND_BUTTON: f32 = 46.0;

/// The frame Windows keeps around a window, in device px.
unsafe fn border(hwnd: HWND) -> i32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        GetSystemMetricsForDpi(SM_CYFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

/// Has Windows work out the window's frame again. Without the title bar the window also
/// gives up WS_SYSMENU: with glass on, the frame reaches under the whole window, and
/// Windows would draw its own three buttons there, showing through behind ours.
pub(super) fn frame(hwnd: HWND) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let menu = WS_SYSMENU.0 as isize;
        SetWindowLongPtrW(hwnd, GWL_STYLE, if prefs::get().title_bar { style | menu } else { style & !menu });
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// WM_NCCALCSIZE: the client area takes the title bar's place. Returns None to let
/// Windows answer.
pub(super) unsafe fn calc_size(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if wp.0 == 0 || prefs::get().title_bar {
        return None;
    }
    unsafe {
        let p = lp.0 as *mut NCCALCSIZE_PARAMS;
        let top = (*p).rgrc[0].top;
        let r = DefWindowProcW(hwnd, WM_NCCALCSIZE, wp, lp);
        (*p).rgrc[0].top = top;
        // maximised, the window hangs over the screen's edge by its frame
        if IsZoomed(hwnd).as_bool() {
            (*p).rgrc[0].top += border(hwnd);
        }
        Some(r)
    }
}

impl App {
    /// Whether our own window buttons are drawn.
    pub(super) fn frameless(&self) -> bool {
        !prefs::get().title_bar
    }

    /// How much room the page leaves at its top for the window buttons, in css px.
    pub(super) fn band(&self) -> f32 {
        let p = prefs::get();
        if self.frameless() && p.side != Side::Top && !self.buttons_in_column() { BAND } else { 0.0 }
    }

    /// Whether the window's buttons are in the column: it has to be there all the time
    /// and wide enough for them.
    pub(super) fn buttons_in_column(&self) -> bool {
        let p = prefs::get();
        self.column_out() && !p.autohide && !p.icons && p.side != Side::Top
    }

    /// Minimise, maximise and close, in window css px.
    pub(super) fn window_buttons(&self) -> [Rect; 3] {
        let p = prefs::get();
        let w = self.w as f32 / self.scale;
        if self.buttons_in_column() {
            let col = self.column_box();
            let size = DOOR - 2.0;
            let y = (STRIP - size) / 2.0;
            let right = col.x + col.w - PAD;
            return [0, 1, 2].map(|n| Rect::new(right - (3 - n) as f32 * (size + DOOR_GAP) + DOOR_GAP, y, size, size));
        }
        let h = if p.side == Side::Top && !self.column_hidden { STRIP } else { BAND };
        [0, 1, 2].map(|n| Rect::new(w - (3 - n) as f32 * BAND_BUTTON, 0.0, BAND_BUTTON, h.min(BAND)))
    }

    /// The room the buttons take at the right of the strip of tabs.
    pub(super) fn buttons_width(&self) -> f32 {
        if self.frameless() { 3.0 * BAND_BUTTON + 4.0 } else { 0.0 }
    }

    pub(super) fn draw_window_buttons(&mut self) {
        if !self.frameless() {
            return;
        }
        let s = sk();
        let zoomed = unsafe { IsZoomed(self.hwnd).as_bool() };
        let small = self.buttons_in_column();
        let glyphs = ['\u{E921}', if zoomed { '\u{E923}' } else { '\u{E922}' }, '\u{E8BB}'];
        let hits = [Hit::WinMin, Hit::WinMax, Hit::WinClose];
        for (n, r) in self.window_buttons().into_iter().enumerate() {
            let hit = hits[n];
            let over = self.hover == hit;
            let close = n == 2;
            if over {
                // close goes red, as it does everywhere in Windows
                let fill = if close { [0xc4, 0x2b, 0x1c, 255] } else { design::hover() };
                self.rect(r, fill, if small { 7.0 } else { 0.0 });
            }
            let c = if over && close { [255, 255, 255, 255] } else if over { s.text } else { s.muted };
            self.icon(glyphs[n], r.x + r.w / 2.0, r.y + r.h / 2.0, if small { 9.0 } else { 10.0 }, c);
            self.hits.push((r, hit));
        }
    }

    pub(super) fn window_button(&mut self, hit: Hit) {
        unsafe {
            match hit {
                Hit::WinMin => {
                    let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
                }
                Hit::WinMax => {
                    let _ = ShowWindow(self.hwnd, if IsZoomed(self.hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
                }
                _ => {
                    let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
    }

    /// WM_NCHITTEST: the top edge resizes, the empty top band drags the window, the rest
    /// is ours.
    pub(super) fn hit_test(&self, lp: LPARAM) -> Option<LRESULT> {
        if !self.frameless() {
            return None;
        }
        let mut pt = POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32 };
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut pt);
            let edge = border(self.hwnd);
            if pt.y < edge && !IsZoomed(self.hwnd).as_bool() {
                let w = self.w as i32;
                return Some(LRESULT(if pt.x < edge * 2 {
                    HTTOPLEFT
                } else if pt.x > w - edge * 2 {
                    HTTOPRIGHT
                } else {
                    HTTOP
                } as isize));
            }
        }
        let (x, y) = (pt.x as f32, pt.y as f32);
        let cy = y / self.scale;
        let top = if prefs::get().side == Side::Top && !self.column_hidden { STRIP } else if self.band() > 0.0 { BAND } else { STRIP };
        // the empty parts of the bar drag the window too
        let in_bar = self.bar_box().is_some_and(|b| b.contains(x / self.scale, cy));
        let in_column = self.column_out() && self.column_box().contains(x / self.scale, cy);
        let over_page = self.in_page(x, y) || self.other_pane().is_some_and(|o| self.page_box_for(o).contains(x / self.scale, cy));
        let caption = self.hit(x, y) == Hit::None && !over_page && (in_bar || (cy < top && (in_column || self.band() > 0.0 || prefs::get().side == Side::Top)));
        caption.then_some(LRESULT(HTCAPTION as isize))
    }
}
