//! Image decoding with WIC (part of windows): png, jpeg, gif, webp, bmp, ico. Images are
//! decoded straight to the size they are shown at, so a 4000 px photo in an 800 px slot
//! costs 800 px of memory.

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

/// Natural size, read from the header.
pub fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    let f = wic()?;
    let fr = frame(&f, bytes)?;
    let (mut w, mut h) = (0u32, 0u32);
    unsafe { fr.GetSize(&mut w, &mut h).ok()? };
    (w > 0 && h > 0).then_some((w, h))
}

/// Premultiplied BGRA pixels no larger than (max_w, max_h), keeping the aspect ratio.
pub fn decode(bytes: &[u8], max_w: u32, max_h: u32) -> Option<(u32, u32, Vec<u8>)> {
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
