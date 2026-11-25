//! Uploaded files: the type is decided from the content, never the name or the
//! client's content type. Images are decoded and re-encoded to JPEG, which
//! drops EXIF (location, camera) and anything that isn't pixels. PDFs are kept
//! as uploaded, after checks that reject HTML smuggled into them.

use std::io::Cursor;

use image::{
    DynamicImage, ImageDecoder, ImageReader, Limits, RgbImage, codecs::jpeg::JpegEncoder,
    imageops::FilterType,
};

/// Longest side kept; a phone photo of a lab report stays legible.
pub const MAX_SIDE: u32 = 4096;
/// Refuse to decode anything bigger (decompression bombs).
pub const MAX_PIXELS: u64 = 64_000_000;
const JPEG_QUALITY: u8 = 85;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sniffed {
    Pdf,
    Jpeg,
    Png,
    Heic,
}

/// What the bytes are, from their leading magic numbers.
pub fn sniff(b: &[u8]) -> Option<Sniffed> {
    if b.starts_with(b"%PDF-") {
        return Some(Sniffed::Pdf);
    }
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(Sniffed::Jpeg);
    }
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(Sniffed::Png);
    }
    // ISO BMFF: a size, `ftyp`, then the major brand. HEIC from phones uses heic/heix
    // (or mif1/msf1 with an HEVC compatible brand).
    if b.len() >= 16 && &b[4..8] == b"ftyp" {
        let size =
            (u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize).clamp(16, b.len().min(256));
        let major: &[u8; 4] = b[8..12].try_into().expect("4 bytes");
        let (compatible, _) = b[16..size].as_chunks::<4>();
        let hevc =
            |x: &[u8; 4]| matches!(x, b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"hevx");
        if hevc(major) || compatible.iter().any(hevc) {
            return Some(Sniffed::Heic);
        }
    }
    None
}

#[derive(Debug, PartialEq, Eq)]
pub enum Rejected {
    /// Not a PDF, JPEG, PNG or HEIC.
    Unsupported,
    /// A PDF that doesn't look like one all the way through, or carries HTML.
    BadPdf(&'static str),
    /// The image didn't decode, or is too big to decode safely.
    BadImage(String),
}

impl std::fmt::Display for Rejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Rejected::Unsupported => {
                f.write_str("only PDF, JPEG, PNG and HEIC files can be uploaded")
            }
            Rejected::BadPdf(why) => write!(f, "this PDF can't be accepted: {why}"),
            Rejected::BadImage(why) => write!(f, "this image can't be read: {why}"),
        }
    }
}

/// Markup a browser would render if it ever sniffed the file as HTML or SVG.
const MARKUP: [&[u8]; 8] = [
    b"<html",
    b"<script",
    b"<body",
    b"<!doctype",
    b"<iframe",
    b"<svg",
    b"<head",
    b"<meta",
];

fn contains_ci(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

/// A PDF is kept as is, so it has to be a PDF: the header, a version, an end
/// marker near the end, and no HTML anywhere in its plain bytes (a polyglot).
pub fn check_pdf(b: &[u8]) -> Result<(), Rejected> {
    let version = b.get(5..8).unwrap_or_default();
    if !(version.len() == 3
        && version[0].is_ascii_digit()
        && version[1] == b'.'
        && version[2].is_ascii_digit())
    {
        return Err(Rejected::BadPdf("no PDF version in the header"));
    }
    let tail = &b[b.len().saturating_sub(1024)..];
    if !contains_ci(tail, b"%%EOF") {
        return Err(Rejected::BadPdf("no end-of-file marker"));
    }
    if MARKUP.iter().any(|m| contains_ci(b, m)) {
        return Err(Rejected::BadPdf("it contains HTML"));
    }
    Ok(())
}

fn limits() -> Limits {
    let mut l = Limits::default();
    l.max_image_width = Some(20_000);
    l.max_image_height = Some(20_000);
    l.max_alloc = Some(MAX_PIXELS * 4 + (64 << 20));
    l
}

fn decode_raster(b: &[u8]) -> Result<DynamicImage, Rejected> {
    let mut r = ImageReader::new(Cursor::new(b))
        .with_guessed_format()
        .map_err(|e| Rejected::BadImage(e.to_string()))?;
    r.limits(limits());
    let mut d = r
        .into_decoder()
        .map_err(|e| Rejected::BadImage(e.to_string()))?;
    let (w, h) = d.dimensions();
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(Rejected::BadImage("too many pixels".into()));
    }
    // The pixels may be stored sideways; EXIF says which way is up. Apply it, since
    // the EXIF is about to be dropped.
    let orientation = d
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(d).map_err(|e| Rejected::BadImage(e.to_string()))?;
    img.apply_orientation(orientation);
    Ok(img)
}

fn decode_heic(b: &[u8]) -> Result<DynamicImage, Rejected> {
    use libheif_rs::{ColorSpace, HeifContext, LibHeif, RgbChroma};
    let bad = |e: libheif_rs::HeifError| Rejected::BadImage(e.message);
    let ctx = HeifContext::read_from_bytes(b).map_err(bad)?;
    let handle = ctx.primary_image_handle().map_err(bad)?;
    if u64::from(handle.width()) * u64::from(handle.height()) > MAX_PIXELS {
        return Err(Rejected::BadImage("too many pixels".into()));
    }
    // libheif applies the file's rotation and mirroring (HEIF ignores EXIF orientation).
    let img = LibHeif::new()
        .decode(&handle, ColorSpace::Rgb(RgbChroma::Rgb), None)
        .map_err(bad)?;
    let p = img
        .planes()
        .interleaved
        .ok_or_else(|| Rejected::BadImage("no RGB plane".into()))?;
    let (w, h) = (p.width, p.height);
    let row = w as usize * 3;
    let mut px = Vec::with_capacity(row * h as usize);
    for y in 0..h as usize {
        px.extend_from_slice(&p.data[y * p.stride..y * p.stride + row]);
    }
    RgbImage::from_raw(w, h, px)
        .map(DynamicImage::ImageRgb8)
        .ok_or_else(|| Rejected::BadImage("short pixel data".into()))
}

/// Decode, turn upright, shrink to `MAX_SIDE`, and encode as a fresh JPEG with no metadata.
pub fn reencode(kind: Sniffed, b: &[u8]) -> Result<Vec<u8>, Rejected> {
    let img = match kind {
        Sniffed::Heic => decode_heic(b)?,
        Sniffed::Jpeg | Sniffed::Png => decode_raster(b)?,
        Sniffed::Pdf => return Err(Rejected::Unsupported),
    };
    let img = if img.width().max(img.height()) > MAX_SIDE {
        img.resize(MAX_SIDE, MAX_SIDE, FilterType::Lanczos3)
    } else {
        img
    };
    // Transparent PNGs go on white, not black.
    let rgb = match img {
        DynamicImage::ImageRgb8(i) => i,
        other if other.color().has_alpha() => {
            let rgba = other.to_rgba8();
            RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
                let p = rgba.get_pixel(x, y).0;
                let a = u16::from(p[3]);
                let mix = |c: u8| ((u16::from(c) * a + 255 * (255 - a)) / 255) as u8;
                image::Rgb([mix(p[0]), mix(p[1]), mix(p[2])])
            })
        }
        other => other.to_rgb8(),
    };
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
        .encode_image(&rgb)
        .map_err(|e| Rejected::BadImage(e.to_string()))?;
    Ok(out)
}

/// A checked upload, ready to store.
#[derive(Debug)]
pub struct Stored {
    pub bytes: Vec<u8>,
    pub pdf: bool,
}

/// Everything an upload goes through before it touches the disk.
pub fn accept(b: &[u8]) -> Result<Stored, Rejected> {
    match sniff(b).ok_or(Rejected::Unsupported)? {
        Sniffed::Pdf => {
            check_pdf(b)?;
            Ok(Stored {
                bytes: b.to_vec(),
                pdf: true,
            })
        }
        k => Ok(Stored {
            bytes: reencode(k, b)?,
            pdf: false,
        }),
    }
}

#[cfg(test)]
mod unit {
    use super::*;

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!(
            "{}/tests/data/uploads/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn sniffs_from_content() {
        assert_eq!(sniff(&fixture("ok.pdf")), Some(Sniffed::Pdf));
        assert_eq!(sniff(&fixture("gps.jpg")), Some(Sniffed::Jpeg));
        assert_eq!(sniff(&fixture("small.png")), Some(Sniffed::Png));
        assert_eq!(sniff(&fixture("iphone.heic")), Some(Sniffed::Heic));
        assert_eq!(sniff(b"<html><body>hi</body></html>"), None);
        assert_eq!(sniff(b"GIF89a......"), None);
        // An AVIF is ISO BMFF too, but not HEVC.
        assert_eq!(sniff(b"\0\0\0\x1cftypavif\0\0\0\0avifmif1miaf"), None);
    }

    #[test]
    fn a_polyglot_pdf_is_rejected() {
        assert_eq!(check_pdf(&fixture("ok.pdf")), Ok(()));
        assert_eq!(
            accept(&fixture("polyglot.pdf")).unwrap_err(),
            Rejected::BadPdf("it contains HTML")
        );
        assert_eq!(
            check_pdf(b"%PDF-1.4\nno end"),
            Err(Rejected::BadPdf("no end-of-file marker"))
        );
        assert_eq!(
            check_pdf(b"%PDF-x\n%%EOF"),
            Err(Rejected::BadPdf("no PDF version in the header"))
        );
        let mut sneaky = fixture("ok.pdf");
        sneaky.splice(20..20, b"<ScRiPt>".iter().copied());
        assert!(check_pdf(&sneaky).is_err(), "case doesn't matter");
    }

    fn has_exif(jpeg: &[u8]) -> bool {
        contains_ci(jpeg, b"Exif\0\0") || contains_ci(jpeg, b"iPhone")
    }

    #[test]
    fn exif_and_gps_are_gone_and_the_photo_is_upright() {
        let src = fixture("gps.jpg");
        assert!(has_exif(&src));
        let out = accept(&src).unwrap();
        assert!(!out.pdf && !has_exif(&out.bytes));
        let img = image::load_from_memory(&out.bytes).unwrap();
        // Stored 400 wide and 600 tall, with "rotate 90" in EXIF: upright it's landscape.
        assert_eq!((img.width(), img.height()), (600, 400));
        // The white square drawn in the stored top-left corner is now at the top right.
        let p = img.to_rgb8();
        assert!(
            p.get_pixel(570, 30).0.iter().all(|&c| c > 200),
            "{:?}",
            p.get_pixel(570, 30)
        );
        assert!(p.get_pixel(30, 30).0.iter().any(|&c| c < 200));
    }

    #[test]
    fn heic_decodes_and_loses_its_metadata() {
        let src = fixture("iphone.heic");
        assert!(contains_ci(&src, b"Exif"));
        let out = accept(&src).unwrap();
        assert!(!has_exif(&out.bytes));
        let img = image::load_from_memory(&out.bytes).unwrap();
        assert_eq!(img.width().max(img.height()), 600);
    }

    #[test]
    fn png_becomes_jpeg() {
        let out = accept(&fixture("small.png")).unwrap();
        assert_eq!(sniff(&out.bytes), Some(Sniffed::Jpeg));
        let img = image::load_from_memory(&out.bytes).unwrap();
        assert_eq!((img.width(), img.height()), (64, 48));
    }

    #[test]
    fn garbage_with_an_image_header_is_rejected() {
        let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0];
        b.extend_from_slice(&[0u8; 100]);
        assert!(matches!(accept(&b), Err(Rejected::BadImage(_))));
        assert!(matches!(
            accept(b"\0\0\0\x18ftypheic\0\0\0\0mif1heic"),
            Err(Rejected::BadImage(_))
        ));
    }
}
