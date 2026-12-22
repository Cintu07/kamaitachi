//! Image decoding with WIC (part of windows): png, jpeg, gif, webp, bmp, ico. Images are
//! decoded straight to the size they are shown at, so a 4000 px photo in an 800 px slot
//! costs 800 px of memory. SVG is drawn by Direct2D, also part of windows, at exactly
//! the size it is shown, so it stays sharp at any zoom.

use windows::core::GUID;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;

fn wic() -> Option<IWICImagingFactory> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()
    }
}

fn frame(f: &IWICImagingFactory, bytes: &[u8]) -> Option<IWICBitmapFrameDecode> {
    unsafe {
        let stream = f.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let dec = f.CreateDecoderFromStream(&stream, std::ptr::null::<GUID>(), WICDecodeMetadataCacheOnDemand).ok()?;
        dec.GetFrame(0).ok()
    }
}

/// Whether the bytes are an SVG document rather than a picture file.
pub fn is_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(4096)];
    let text = String::from_utf8_lossy(head);
    let t = text.trim_start_matches('\u{feff}').trim_start();
    (t.starts_with('<') && t.contains("<svg")) || t.starts_with("<svg")
}

/// The number in a length such as "24", "24px" or "1.5em" (an em is taken as 16 px). A
/// percentage, or nothing, is no size.
fn length(v: &str) -> Option<f32> {
    let v = v.trim();
    let (num, unit) = v.split_at(v.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(v.len()));
    let n: f32 = num.parse().ok()?;
    let k = match unit.trim() {
        "" | "px" => 1.0,
        "em" | "rem" => 16.0,
        "pt" => 4.0 / 3.0,
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        _ => return None,
    };
    (n > 0.0).then_some(n * k)
}

/// An attribute of the root <svg> element.
fn root_attr<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let start = text.find("<svg")?;
    let tag = &text[start..start + text[start..].find('>')?];
    let mut at = 0;
    while let Some(p) = tag[at..].find(name) {
        let i = at + p;
        at = i + name.len();
        // the whole name, not the end of another (viewBox in data-viewBox)
        if !tag[..i].ends_with(|c: char| c.is_ascii_whitespace()) {
            continue;
        }
        let rest = tag[at..].trim_start().strip_prefix('=')?.trim_start();
        let q = rest.chars().next()?;
        if q == '"' || q == '\'' {
            return rest[1..].split(q).next();
        }
    }
    None
}

/// An SVG's own size: its width and height, else its viewBox, else what css gives a box
/// with no size (300 by 150).
fn svg_size(bytes: &[u8]) -> (f32, f32) {
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(16384)]);
    let vb: Option<(f32, f32)> = root_attr(&text, "viewBox").and_then(|v| {
        let n: Vec<f32> = v.split([' ', ',']).filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect();
        (n.len() == 4 && n[2] > 0.0 && n[3] > 0.0).then(|| (n[2], n[3]))
    });
    let (w, h) = (root_attr(&text, "width").and_then(length), root_attr(&text, "height").and_then(length));
    match (w, h, vb) {
        (Some(w), Some(h), _) => (w, h),
        (Some(w), None, Some((vw, vh))) => (w, w * vh / vw),
        (None, Some(h), Some((vw, vh))) => (h * vw / vh, h),
        (_, _, Some(v)) => v,
        _ => (300.0, 150.0),
    }
}

/// Draws an SVG `w` by `h` px, as premultiplied BGRA.
fn draw_svg(bytes: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_SIZE_F};
    use windows::Win32::Graphics::Direct2D::*;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows::core::Interface;
    let (nw, nh) = svg_size(bytes);
    let f = wic()?;
    unsafe {
        let bmp = f.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad).ok()?;
        let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()?;
        let props = D2D1_RENDER_TARGET_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, ..Default::default() };
        let rt = d2d.CreateWicBitmapRenderTarget(&bmp, &props).ok()?;
        // SVG needs Windows 10 1703 or later; before that there is no picture
        let dc: ID2D1DeviceContext5 = rt.cast().ok()?;
        let stream = windows::Win32::UI::Shell::SHCreateMemStream(Some(bytes))?;
        let doc = dc.CreateSvgDocument(&stream, D2D_SIZE_F { width: nw, height: nh }).ok()?;
        dc.BeginDraw();
        dc.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        let m = windows_numerics::Matrix3x2 { M11: w as f32 / nw, M12: 0.0, M21: 0.0, M22: h as f32 / nh, M31: 0.0, M32: 0.0 };
        dc.SetTransform(&m);
        dc.DrawSvgDocument(&doc);
        dc.EndDraw(None, None).ok()?;
        drop(dc);
        drop(rt);
        let mut px = vec![0u8; (w * h * 4) as usize];
        bmp.CopyPixels(std::ptr::null(), w * 4, &mut px).ok()?;
        Some(px)
    }
}

/// Natural size, read from the header.
pub fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    if is_svg(bytes) {
        let (w, h) = svg_size(bytes);
        return Some((w.round().max(1.0) as u32, h.round().max(1.0) as u32));
    }
    let f = wic()?;
    let fr = frame(&f, bytes)?;
    let (mut w, mut h) = (0u32, 0u32);
    unsafe { fr.GetSize(&mut w, &mut h).ok()? };
    (w > 0 && h > 0).then_some((w, h))
}

/// Premultiplied BGRA pixels no larger than (max_w, max_h), keeping the aspect ratio. An
/// SVG is drawn to fill that size, larger than its own if need be.
pub fn decode(bytes: &[u8], max_w: u32, max_h: u32) -> Option<(u32, u32, Vec<u8>)> {
    if is_svg(bytes) {
        let (nw, nh) = svg_size(bytes);
        let k = (max_w.max(1) as f32 / nw).min(max_h.max(1) as f32 / nh);
        // no larger than a big screen, whatever a page asks for
        let k = k.min(8192.0 / nw.max(nh));
        let (w, h) = (((nw * k).round() as u32).max(1), ((nh * k).round() as u32).max(1));
        return draw_svg(bytes, w, h).map(|px| (w, h, px));
    }
    let f = wic()?;
    let fr = frame(&f, bytes)?;
    unsafe {
        let (mut w, mut h) = (0u32, 0u32);
        fr.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 {
            return None;
        }
        let conv = f.CreateFormatConverter().ok()?;
        conv.Initialize(&fr, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let k = (max_w.max(1) as f32 / w as f32).min(max_h.max(1) as f32 / h as f32).min(1.0);
        let (tw, th) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
        let mut px = vec![0u8; (tw * th * 4) as usize];
        if tw < w || th < h {
            let sc = f.CreateBitmapScaler().ok()?;
            sc.Initialize(&conv, tw, th, WICBitmapInterpolationModeFant).ok()?;
            sc.CopyPixels(std::ptr::null(), tw * 4, &mut px).ok()?;
        } else {
            conv.CopyPixels(std::ptr::null(), tw * 4, &mut px).ok()?;
        }
        Some((tw, th, px))
    }
}

/// A png written to a file a few rows at a time, so a tall picture is never all in
/// memory. Rows are bgr.
pub struct PngFile {
    w: u32,
    enc: IWICBitmapEncoder,
    frame: IWICBitmapFrameEncode,
}

impl PngFile {
    pub fn new(path: &std::path::Path, w: u32, h: u32) -> Option<PngFile> {
        let f = wic()?;
        unsafe {
            let stream = f.CreateStream().ok()?;
            stream.InitializeFromFilename(&windows::core::HSTRING::from(path), windows::Win32::Foundation::GENERIC_WRITE.0).ok()?;
            let enc = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null()).ok()?;
            enc.Initialize(&stream, WICBitmapEncoderNoCache).ok()?;
            let mut frame = None;
            enc.CreateNewFrame(&mut frame, std::ptr::null_mut()).ok()?;
            let frame = frame?;
            frame.Initialize(None).ok()?;
            frame.SetSize(w, h).ok()?;
            let mut format = GUID_WICPixelFormat24bppBGR;
            frame.SetPixelFormat(&mut format).ok()?;
            (format == GUID_WICPixelFormat24bppBGR).then_some(PngFile { w, enc, frame })
        }
    }

    /// The next rows, from the top.
    pub fn rows(&mut self, bgr: &[u8]) -> bool {
        let stride = self.w * 3;
        unsafe { self.frame.WritePixels(bgr.len() as u32 / stride, stride, bgr).is_ok() }
    }

    /// Finishes the file. Every row has to have been written.
    pub fn done(self) -> bool {
        unsafe { self.frame.Commit().is_ok() && self.enc.Commit().is_ok() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_svg_has_a_size_and_is_drawn() {
        let svg = br##"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" data-viewBox="1 1 1 1" viewBox="0 0 18 18" width="18px"><rect width="18" height="9" fill="#ff6600"/></svg>"##;
        assert!(is_svg(svg));
        assert!(!is_svg(b"\x89PNG\r\n"));
        assert_eq!(size(svg), Some((18, 18)));
        assert_eq!(svg_size(br#"<svg viewBox="0 0 40 20" height="10">"#), (20.0, 10.0));
        assert_eq!(svg_size(br#"<svg width="100%">"#), (300.0, 150.0));
        // drawn three times as large: the top half orange, the bottom half clear
        let (w, h, px) = decode(svg, 54, 54).expect("a picture");
        assert_eq!((w, h), (54, 54));
        let at = |x: u32, y: u32| &px[((y * w + x) * 4) as usize..((y * w + x) * 4 + 4) as usize];
        assert_eq!(at(10, 5), [0x00, 0x66, 0xff, 0xff]);
        assert_eq!(at(10, 45)[3], 0);
    }

    #[test]
    fn a_png_written_in_parts_reads_back_the_same() {
        let path = std::env::temp_dir().join("kamaitachi-png-test.png");
        let (w, h) = (5u32, 7u32);
        let px: Vec<u8> = (0..w * h * 3).map(|n| (n * 7 % 251) as u8).collect();
        let mut png = PngFile::new(&path, w, h).expect("a new png");
        for part in px.chunks((w * 3 * 2) as usize) {
            assert!(png.rows(part));
        }
        assert!(png.done());
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(size(&bytes), Some((w, h)));
        let (_, _, back) = decode(&bytes, w, h).unwrap();
        let back: Vec<u8> = back.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
        assert_eq!(back, px);
    }
}
