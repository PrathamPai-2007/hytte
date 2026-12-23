//! Shelf conversions for non-technical users: "make under N MB" and "to PDF".
//! Pure functions over bytes/paths; the UI wiring lives elsewhere. No PDF library:
//! a PDF with one image per page is a few dozen lines of text and offsets.

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType, RgbImage};
use std::path::{Path, PathBuf};

/// Refuse images larger than this many pixels (RGBA decode is 4 bytes/px).
pub(crate) const MAX_PIXELS: u64 = 60_000_000;
const MIN_QUALITY: u8 = 45;
const START_QUALITY: u8 = 90;

/// What a conversion produced, for the result chip.
pub struct Converted {
    pub path: PathBuf,
    pub before: u64,
    pub after: u64,
}

pub fn fmt_size(b: u64) -> String {
    if b >= 1 << 20 {
        format!("{:.1} MB", b as f64 / (1u64 << 20) as f64)
    } else {
        format!("{} KB", b.div_ceil(1024))
    }
}

fn open(path: &Path) -> Result<DynamicImage, String> {
    let (w, h) = image::image_dimensions(path).map_err(|e| format!("Can't read image: {e}"))?;
    if w as u64 * h as u64 > MAX_PIXELS {
        return Err(format!("Image too large ({w}x{h})"));
    }
    image::open(path).map_err(|e| format!("Can't read image: {e}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageVersion {
    len: u64,
    modified: std::time::SystemTime,
}

fn image_version(path: &Path) -> Result<ImageVersion, String> {
    let meta = std::fs::metadata(path).map_err(|err| format!("Can't access image: {err}"))?;
    Ok(ImageVersion {
        len: meta.len(),
        modified: meta
            .modified()
            .map_err(|err| format!("Can't read image timestamp: {err}"))?,
    })
}

fn open_preview_source(path: &Path, version: ImageVersion) -> Result<DynamicImage, String> {
    let changed = || "Image changed. Reopen the preview before exporting.".to_owned();
    if image_version(path)? != version {
        return Err(changed());
    }
    let image = open(path)?;
    if image_version(path)? != version {
        return Err(changed());
    }
    Ok(image)
}

pub fn shelf_preview(path: &Path) -> Result<crate::ui_state::ShelfPreviewImage, String> {
    let version = image_version(path)?;
    let image = open_preview_source(path, version)?;
    let dimensions = (image.width(), image.height());
    let mut preview = if dimensions.0 > 1044 || dimensions.1 > 588 {
        image.thumbnail(1044, 588).into_rgba8()
    } else {
        image.into_rgba8()
    };
    let (w, h) = preview.dimensions();
    for pixel in preview.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        let premul = |value: u8| ((u16::from(value) * u16::from(a) + 127) / 255) as u8;
        pixel.0 = [premul(b), premul(g), premul(r), a];
    }
    Ok(crate::ui_state::ShelfPreviewImage {
        bitmap: crate::ui_state::ArtBitmap {
            w,
            h,
            bgra: preview.into_raw(),
        },
        dimensions,
        version: Some(version),
    })
}

/// Composite onto white so transparent PNGs do not turn black as JPEG.
fn flatten(img: &DynamicImage) -> RgbImage {
    // Opaque images convert directly; RGBA8 is read in place. Either way no
    // full-size RGBA copy is made (a 60 MP image would cost another 240 MB).
    if !img.color().has_alpha() {
        return img.to_rgb8();
    }
    match img {
        DynamicImage::ImageRgba8(rgba) => composite_white(rgba),
        _ => composite_white(&img.to_rgba8()),
    }
}

fn composite_white(rgba: &image::RgbaImage) -> RgbImage {
    let mut out = RgbImage::new(rgba.width(), rgba.height());
    for (o, p) in out.pixels_mut().zip(rgba.pixels()) {
        let a = p[3] as u32;
        for c in 0..3 {
            o[c] = ((p[c] as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
        }
    }
    out
}

fn jpeg(img: &RgbImage, q: u8) -> Vec<u8> {
    let mut buf = Vec::new();
    // Encoding into a Vec cannot fail for a valid RGB buffer.
    let _ = JpegEncoder::new_with_quality(&mut buf, q).encode(
        img.as_raw(),
        img.width(),
        img.height(),
        ExtendedColorType::Rgb8,
    );
    buf
}

/// Highest JPEG quality in `MIN_QUALITY..=START_QUALITY` that fits, by bisection (<= 6 encodes).
/// When even `MIN_QUALITY` is too big, returns that encode's size instead.
fn best_quality(img: &RgbImage, max: u64) -> Result<Vec<u8>, usize> {
    let top = jpeg(img, START_QUALITY);
    if top.len() as u64 <= max {
        return Ok(top);
    }
    let floor = jpeg(img, MIN_QUALITY);
    if floor.len() as u64 > max {
        return Err(floor.len());
    }
    let (mut lo, mut hi) = (MIN_QUALITY, START_QUALITY); // lo fits, hi does not
    let mut best = None;
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        let b = jpeg(img, mid);
        if b.len() as u64 <= max {
            lo = mid;
            best = Some(b);
        } else {
            hi = mid;
        }
    }
    // `best` is unset only if `lo` never moved off MIN_QUALITY, whose encode is `floor`.
    Ok(best.unwrap_or(floor))
}

/// Encode as JPEG no larger than `max` bytes: lower quality first, then shrink the image.
/// Takes the flattened image by value so callers can drop the decoded original first.
pub fn fit_jpeg(mut rgb: RgbImage, max: u64) -> Option<Vec<u8>> {
    for _ in 0..4 {
        let size = match best_quality(&rgb, max) {
            Ok(b) => return Some(b),
            Err(size) => size as f64,
        };
        // Even the lowest quality is too big: scale by the area ratio, with headroom.
        let f = (max as f64 / size).sqrt() * 0.95;
        let (w, h) = (
            ((rgb.width() as f64 * f) as u32).max(1),
            ((rgb.height() as f64 * f) as u32).max(1),
        );
        rgb = image::imageops::resize(&rgb, w, h, FilterType::Triangle);
    }
    None
}

/// "Make under N MB". Writes `<name>-<N>mb.jpg` beside the source (or in the output folder).
pub fn compress(
    src: &Path,
    max_mb: u64,
    dst: impl FnOnce(&str, &str) -> PathBuf,
) -> Result<Converted, String> {
    let before = std::fs::metadata(src).map_err(|e| e.to_string())?.len();
    let max = max_mb << 20;
    if before <= max {
        return Err(format!("Already under {max_mb} MB ({})", fmt_size(before)));
    }
    let img = open(src)?;
    let rgb = flatten(&img);
    drop(img); // only the RGB copy is needed from here: halves peak memory on big images
    let bytes = fit_jpeg(rgb, max).ok_or("Couldn't get it that small")?;
    let path = dst(&format!("-{max_mb}mb"), "jpg");
    std::fs::write(&path, &bytes).map_err(|e| format!("Write failed: {e}"))?;
    Ok(Converted {
        path,
        before,
        after: bytes.len() as u64,
    })
}

// ───────────────────────────── PDF ─────────────────────────────

pub struct PdfPage {
    pub w: u32,
    pub h: u32,
    /// DeviceRGB or DeviceGray.
    pub gray: bool,
    /// `true` = `data` is a JPEG (DCTDecode); `false` = zlib-compressed raw samples.
    pub dct: bool,
    pub data: Vec<u8>,
}

const A4: (f64, f64) = (595.0, 842.0);
const MARGIN: f64 = 24.0;

/// Page box (pt) and image placement (x, y, w, h) for an image of `w` x `h` px, fitted and centred.
fn place(w: u32, h: u32) -> ((f64, f64), (f64, f64, f64, f64)) {
    let page = if w > h { (A4.1, A4.0) } else { A4 };
    let s = ((page.0 - 2.0 * MARGIN) / w as f64).min((page.1 - 2.0 * MARGIN) / h as f64);
    let (iw, ih) = (w as f64 * s, h as f64 * s);
    (page, ((page.0 - iw) / 2.0, (page.1 - ih) / 2.0, iw, ih))
}

pub fn pdf_from_pages(pages: &[PdfPage]) -> Vec<u8> {
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offs: Vec<usize> = Vec::new(); // object n (1-based) starts at offs[n-1]
    let mut obj = |out: &mut Vec<u8>, body: &[u8]| {
        offs.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", offs.len()).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    // 1 = catalog, 2 = pages, then (page, content, image) per page.
    obj(&mut out, b"<< /Type /Catalog /Pages 2 0 R >>");
    let kids: String = (0..pages.len())
        .map(|i| format!("{} 0 R ", 3 + i * 3))
        .collect();
    obj(
        &mut out,
        format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()).as_bytes(),
    );
    for (i, p) in pages.iter().enumerate() {
        let (pg, (x, y, w, h)) = place(p.w, p.h);
        let n = 3 + i * 3;
        obj(
            &mut out,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /XObject << /Im0 {} 0 R >> >> /Contents {} 0 R >>",
                pg.0,
                pg.1,
                n + 2,
                n + 1
            )
            .as_bytes(),
        );
        let content = format!("q {w:.2} 0 0 {h:.2} {x:.2} {y:.2} cm /Im0 Do Q");
        obj(
            &mut out,
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            )
            .as_bytes(),
        );
        let mut img = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /{} /BitsPerComponent 8 /Filter /{} /Length {} >>\nstream\n",
            p.w,
            p.h,
            if p.gray { "DeviceGray" } else { "DeviceRGB" },
            if p.dct { "DCTDecode" } else { "FlateDecode" },
            p.data.len()
        )
        .into_bytes();
        img.extend_from_slice(&p.data);
        img.extend_from_slice(b"\nendstream");
        obj(&mut out, &img);
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offs.len() + 1).as_bytes());
    for o in &offs {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offs.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn page_for(src: &Path) -> Result<PdfPage, String> {
    let is_jpeg = src
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg"));
    if is_jpeg {
        // The header is enough: size and colour type, without decoding any pixels.
        let (w, h, gray) = jpeg_header(src)?;
        // Pass the original bytes through: no recompression, no quality loss.
        return Ok(PdfPage {
            w,
            h,
            gray,
            dct: true,
            data: std::fs::read(src).map_err(|e| e.to_string())?,
        });
    }
    let img = open(src)?;
    let (w, h) = (img.width(), img.height());
    let rgb = flatten(&img);
    drop(img);
    let raw = rgb.into_raw();
    Ok(PdfPage {
        w,
        h,
        gray: false,
        dct: false,
        data: miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6),
    })
}

/// Width, height and grayness of a JPEG from its header (same size limit as `open`).
fn jpeg_header(path: &Path) -> Result<(u32, u32, bool), String> {
    use image::ImageDecoder;
    let err = |e: image::ImageError| format!("Can't read image: {e}");
    // Format comes from the extension, as with `image::open`.
    let dec = image::ImageReader::open(path)
        .map_err(|e| format!("Can't read image: {e}"))?
        .into_decoder()
        .map_err(err)?;
    let (w, h) = dec.dimensions();
    if w as u64 * h as u64 > MAX_PIXELS {
        return Err(format!("Image too large ({w}x{h})"));
    }
    Ok((w, h, dec.color_type().channel_count() <= 2))
}

/// One page per image, in order. Output name comes from `dst`.
pub fn to_pdf(
    srcs: &[PathBuf],
    dst: impl FnOnce(&str, &str) -> PathBuf,
) -> Result<Converted, String> {
    if srcs.is_empty() {
        return Err("Nothing to convert".into());
    }
    let pages = srcs
        .iter()
        .map(|p| page_for(p))
        .collect::<Result<Vec<_>, _>>()?;
    let before: u64 = srcs
        .iter()
        .filter_map(|p| std::fs::metadata(p).ok())
        .map(|m| m.len())
        .sum();
    let bytes = pdf_from_pages(&pages);
    let path = dst("", "pdf");
    std::fs::write(&path, &bytes).map_err(|e| format!("Write failed: {e}"))?;
    Ok(Converted {
        path,
        before,
        after: bytes.len() as u64,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BatchOp {
    Pdf,
    Resize(u32),
    Compress(u64),
    Zip,
    CopyFiles,
}

pub const BATCH_BUTTONS: &[(&str, BatchOp)] = &[
    ("Combine PDF", BatchOp::Pdf),
    ("720 px", BatchOp::Resize(720)),
    ("1080 px", BatchOp::Resize(1080)),
    ("1920 px", BatchOp::Resize(1920)),
    ("Under 1 MB", BatchOp::Compress(1)),
    ("Under 2 MB", BatchOp::Compress(2)),
    ("Under 5 MB", BatchOp::Compress(5)),
    ("Create ZIP", BatchOp::Zip),
];

pub fn batch_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["png", "jpg", "jpeg", "webp", "bmp"]
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
}

fn create_output(dir: &Path, stem: &str, ext: &str) -> std::io::Result<(PathBuf, std::fs::File)> {
    for i in 0..10_000 {
        let base = if i == 0 {
            stem.to_owned()
        } else {
            format!("{stem}-{i}")
        };
        let name = if ext.is_empty() {
            base
        } else {
            format!("{base}.{ext}")
        };
        let path = dir.join(name);
        let file = match std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        return Ok((path, file));
    }
    Err(std::io::Error::other("No unused output filename"))
}

fn write_new(dir: &Path, stem: &str, ext: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Write;
    let (path, mut file) = create_output(dir, stem, ext)?;
    if let Err(error) = file.write_all(bytes) {
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

pub fn rotate_image(path: &Path) -> Result<PathBuf, String> {
    save_derived_png(path, "rotated", open(path)?.rotate90())
}

#[derive(Clone, Copy, Debug)]
pub struct CropPixels {
    pub source: (u32, u32),
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl CropPixels {
    pub fn full(source: (u32, u32)) -> Self {
        Self {
            source,
            left: 0,
            top: 0,
            right: source.0,
            bottom: source.1,
        }
    }

    pub fn size(self) -> (u32, u32) {
        (self.right - self.left, self.bottom - self.top)
    }

    pub fn rotate_clockwise(&mut self) {
        let (w, h) = self.source;
        *self = Self {
            source: (h, w),
            left: h - self.bottom,
            top: self.left,
            right: h - self.top,
            bottom: self.right,
        };
    }

    fn valid(self, dimensions: (u32, u32)) -> bool {
        self.source == dimensions
            && self.left < self.right
            && self.top < self.bottom
            && self.right <= dimensions.0
            && self.bottom <= dimensions.1
    }
}

pub fn export_edited_image(
    path: &Path,
    region: CropPixels,
    turns: u8,
    redactions: &[CropPixels],
    version: Option<ImageVersion>,
) -> Result<PathBuf, String> {
    let image = edited_image(path, region, turns, redactions, version)?;
    let suffix = if !redactions.is_empty() {
        "redacted"
    } else if region.size() != region.source {
        "cropped"
    } else {
        "rotated"
    };
    save_derived_png(path, suffix, image)
}

fn edited_image(
    path: &Path,
    region: CropPixels,
    turns: u8,
    redactions: &[CropPixels],
    version: Option<ImageVersion>,
) -> Result<DynamicImage, String> {
    let source = if let Some(version) = version {
        open_preview_source(path, version)?
    } else {
        open(path)?
    };
    let source = match turns {
        1 => source.rotate90(),
        2 => source.rotate180(),
        3 => source.rotate270(),
        _ => source,
    };
    if (source.width(), source.height()) != region.source {
        return Err(
            "Image dimensions changed. Reopen the preview and select the crop again.".into(),
        );
    }
    if !region.valid(region.source) || redactions.iter().any(|mark| !mark.valid(region.source)) {
        return Err("An edit is outside the image".into());
    }
    let source = if redactions.is_empty() {
        source
    } else {
        let mut pixels = source.into_rgba8();
        let stride = region.source.0 as usize;
        let rgba = pixels.as_flat_samples_mut().samples.as_chunks_mut::<4>().0;
        for mark in redactions {
            for y in mark.top..mark.bottom {
                let offset = y as usize * stride;
                rgba[offset + mark.left as usize..offset + mark.right as usize]
                    .fill([0, 0, 0, 255]);
            }
        }
        DynamicImage::ImageRgba8(pixels)
    };
    let (w, h) = region.size();
    if (w, h) == region.source {
        return Ok(source);
    }
    Ok(source.crop_imm(region.left, region.top, w, h))
}

pub fn edited_clipboard_bitmap(
    path: &Path,
    region: CropPixels,
    turns: u8,
    redactions: &[CropPixels],
    version: Option<ImageVersion>,
) -> Result<Vec<u8>, String> {
    let image = edited_image(path, region, turns, redactions, version)?.into_rgba8();
    let (width, height) = image.dimensions();
    let mut pixels = image.into_raw();
    // A top-down BITMAPV5HEADER with explicit BGRA channel masks preserves alpha.
    let mut bitmap = vec![0; 124];
    for (offset, value) in [
        (0, 124),
        (4, width),
        (8, (-(height as i32)) as u32),
        (12, (32 << 16) | 1),
        (16, 3),
        (20, pixels.len() as u32),
        (40, 0x00ff0000),
        (44, 0x0000ff00),
        (48, 0x000000ff),
        (52, 0xff000000),
        (56, 0x73524742),
        (108, 4),
    ] {
        bitmap[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    bitmap.append(&mut pixels);
    Ok(bitmap)
}

fn save_derived_png(path: &Path, suffix: &str, image: DynamicImage) -> Result<PathBuf, String> {
    let mut png = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|err| err.to_string())?;
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("Image");
    let dir = path.parent().ok_or("Missing output folder")?;
    write_new(dir, &format!("{stem}-{suffix}"), "png", png.get_ref()).map_err(|err| err.to_string())
}

#[cfg(windows)]
fn zip_paths(paths: &[PathBuf], dir: &Path) -> Result<PathBuf, String> {
    use std::os::windows::process::CommandExt;
    let mut command = std::process::Command::new(crate::net::system_tool("tar.exe"));
    command
        .args(["--format", "zip", "-cf", "-"])
        .creation_flags(0x0800_0000);
    let mut names = std::collections::HashSet::new();
    let destination = dir.canonicalize().map_err(|err| err.to_string())?;
    for path in paths {
        let path = path
            .canonicalize()
            .map_err(|err| format!("{}: {err}", path.display()))?;
        let name = path
            .file_name()
            .ok_or("Choose a file or folder below the drive root")?;
        let parent = path.parent().ok_or("Cannot archive a drive root")?;
        if !names.insert(name.to_string_lossy().to_lowercase()) {
            return Err(format!(
                "Two items have the same name: {}",
                name.to_string_lossy()
            ));
        }
        if destination.starts_with(&path) {
            return Err("Choose an output folder outside the selected items".into());
        }
        command.arg("-C").arg(parent).arg(Path::new(".").join(name));
    }
    let (archive, out) = create_output(dir, "Shelf files", "zip").map_err(|err| err.to_string())?;
    let result = command.stdout(out).output();
    drop(command);
    match result {
        Ok(output) if output.status.success() => Ok(archive),
        result => {
            let _ = std::fs::remove_file(&archive);
            Err(result.err().map_or_else(
                || "Windows could not create the archive".into(),
                |err| err.to_string(),
            ))
        }
    }
}

#[cfg(all(windows, test))]
#[test]
fn zip_export_keeps_order_and_never_overwrites() {
    let root = std::env::temp_dir().join(format!(
        "hytte-zip-{}-{}",
        std::process::id(),
        crate::timer::now_ms()
    ));
    let first = root.join("first");
    let second = root.join("second");
    let output = root.join("output");
    for dir in [&first, &second, &output] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let paths = [first.join("a.txt"), second.join("b.txt")];
    std::fs::write(&paths[0], "first").unwrap();
    std::fs::write(&paths[1], "second").unwrap();
    let archive = zip_paths(&paths, &output).unwrap();
    let listing = std::process::Command::new(crate::net::system_tool("tar.exe"))
        .arg("-tf")
        .arg(&archive)
        .output()
        .unwrap();
    assert!(listing.status.success());
    let names = String::from_utf8(listing.stdout).unwrap();
    assert_eq!(
        names
            .lines()
            .map(|name| name.trim_start_matches("./"))
            .collect::<Vec<_>>(),
        ["a.txt", "b.txt"]
    );
    assert_ne!(zip_paths(&paths, &output).unwrap(), archive);
    assert!(zip_paths(&[paths[0].clone(), second.join("missing.txt")], &output).is_err());
}

fn copy_files(paths: &[PathBuf], dir: &Path) -> crate::drop::DropResult {
    use std::fmt::Write;
    let mut report = format!("Destination: {}\n", dir.display());
    let mut copied = 0;
    for path in paths {
        let result = (|| -> std::io::Result<PathBuf> {
            let mut source = std::fs::File::open(path)?;
            if !source.metadata()?.is_file() {
                return Err(std::io::Error::other("Choose a file"));
            }
            let stem = path
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("file");
            let ext = path
                .extension()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            let (output, mut file) = create_output(dir, stem, ext)?;
            let result = std::io::copy(&mut source, &mut file)
                .and_then(|_| std::io::Write::flush(&mut file));
            drop(file);
            if let Err(error) = result {
                let _ = std::fs::remove_file(&output);
                return Err(error);
            }
            Ok(output)
        })();
        match result {
            Ok(output) => {
                copied += 1;
                let _ = writeln!(report, "Copied: {}", output.display());
            }
            Err(error) => {
                let _ = writeln!(report, "{}: {error}", path.display());
            }
        }
    }
    crate::drop::DropResult {
        summary: format!("Copied {copied} of {} files", paths.len()),
        open: (copied > 0).then(|| dir.to_path_buf()),
        copy: Some(report),
    }
}

pub fn batch(op: BatchOp, paths: &[PathBuf], dir: &Path) -> crate::drop::DropResult {
    if op == BatchOp::CopyFiles {
        return copy_files(paths, dir);
    }
    if op == BatchOp::Zip {
        #[cfg(windows)]
        let result = zip_paths(paths, dir);
        #[cfg(not(windows))]
        let result: Result<PathBuf, String> = Err("ZIP export is unavailable".into());
        return match result {
            Ok(path) => crate::drop::DropResult {
                summary: format!("ZIP created · {} items", paths.len()),
                open: Some(dir.to_path_buf()),
                copy: Some(path.display().to_string()),
            },
            Err(error) => crate::drop::DropResult {
                summary: error,
                open: None,
                copy: None,
            },
        };
    }
    let mut report = format!("Destination: {}\n", dir.display());
    let mut success = 0;
    let mut pages = Vec::new();
    let mut page_bytes = 0usize;
    for path in paths {
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("image");
        let result = (|| -> Result<String, String> {
            match op {
                BatchOp::Zip | BatchOp::CopyFiles => unreachable!("file exports are handled first"),
                BatchOp::Pdf => {
                    let page = page_for(path)?;
                    if page_bytes + page.data.len() > 128 * 1024 * 1024 {
                        return Err("Combined PDF exceeds its image data limit".into());
                    }
                    page_bytes += page.data.len();
                    pages.push(page);
                    Ok(format!("PDF page {}", pages.len()))
                }
                BatchOp::Resize(limit) => {
                    let image = open(path)?;
                    let resized = if image.width().max(image.height()) <= limit {
                        image
                    } else {
                        image.resize(limit, limit, FilterType::Triangle)
                    };
                    let mut data = std::io::Cursor::new(Vec::new());
                    resized
                        .write_to(&mut data, image::ImageFormat::Png)
                        .map_err(|err| err.to_string())?;
                    let file = write_new(dir, &format!("{stem}-{limit}px"), "png", data.get_ref())
                        .map_err(|err| err.to_string())?;
                    Ok(format!(
                        "{} × {} → {}",
                        resized.width(),
                        resized.height(),
                        file.display()
                    ))
                }
                BatchOp::Compress(mb) => {
                    let max = mb * 1024 * 1024;
                    let before = std::fs::metadata(path)
                        .map_err(|err| err.to_string())?
                        .len();
                    let image = open(path)?;
                    let (ext, bytes) = if before <= max {
                        (
                            path.extension()
                                .and_then(|ext| ext.to_str())
                                .unwrap_or("jpg"),
                            std::fs::read(path).map_err(|err| err.to_string())?,
                        )
                    } else {
                        (
                            "jpg",
                            fit_jpeg(flatten(&image), max)
                                .ok_or("Cannot reach the requested size")?,
                        )
                    };
                    let file = write_new(dir, &format!("{stem}-{mb}mb"), ext, &bytes)
                        .map_err(|err| err.to_string())?;
                    Ok(format!(
                        "{} → {} · {}",
                        fmt_size(before),
                        fmt_size(bytes.len() as u64),
                        file.display()
                    ))
                }
            }
        })();
        use std::fmt::Write;
        match result {
            Ok(detail) => {
                success += 1;
                let _ = writeln!(report, "{} · {detail}", path.display());
            }
            Err(error) => {
                let _ = writeln!(report, "{} · {error}", path.display());
            }
        }
    }
    let mut open = (success > 0).then(|| dir.to_path_buf());
    if !pages.is_empty() {
        use std::fmt::Write;
        match write_new(dir, "Shelf images", "pdf", &pdf_from_pages(&pages)) {
            Ok(path) => {
                let _ = writeln!(report, "Combined PDF: {}", path.display());
                open = Some(path);
            }
            Err(error) => {
                let _ = writeln!(report, "Could not save PDF: {error}");
                success = 0;
                open = None;
            }
        }
    }
    crate::drop::DropResult {
        summary: format!("{success} of {} images exported", paths.len()),
        copy: Some(report),
        open,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shelf_crop_preserves_pixels_and_saves_a_unique_copy() {
        let dir = std::env::temp_dir().join(format!("hytte-crop-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("source.png");
        let image =
            image::RgbaImage::from_fn(20, 10, |x, y| image::Rgba([x as u8, y as u8, 130, 128]));
        image.save(&source).unwrap();
        let region = CropPixels {
            source: (20, 10),
            left: 3,
            top: 4,
            right: 13,
            bottom: 7,
        };
        let version = Some(image_version(&source).unwrap());
        let cropped = export_edited_image(&source, region, 0, &[], version).unwrap();
        let output = image::open(&cropped).unwrap().into_rgba8();
        assert_eq!(output.dimensions(), (10, 3));
        assert_eq!(output.get_pixel(0, 0), image.get_pixel(3, 4));
        assert_eq!(output.get_pixel(9, 2), image.get_pixel(12, 6));
        let bitmap = edited_clipboard_bitmap(&source, region, 0, &[], version).unwrap();
        assert_eq!(&bitmap[0..4], &124u32.to_le_bytes());
        assert_eq!(&bitmap[4..8], &10u32.to_le_bytes());
        assert_eq!(&bitmap[8..12], &(-3i32).to_le_bytes());
        assert_eq!(&bitmap[52..56], &0xff000000u32.to_le_bytes());
        assert_eq!(bitmap.len(), 124 + 10 * 3 * 4);
        assert_eq!(&bitmap[124..128], &[130, 4, 3, 128]);
        assert_eq!(&bitmap[bitmap.len() - 4..], &[130, 6, 12, 128]);
        assert_eq!(image::open(&source).unwrap().into_rgba8(), image);
        let second = export_edited_image(&source, region, 0, &[], version).unwrap();
        assert_ne!(cropped, second);
        assert!(export_edited_image(
            &source,
            CropPixels {
                source: (21, 10),
                ..region
            },
            0,
            &[],
            version,
        )
        .is_err());
        let full_rotated = CropPixels::full((10, 20));
        let rotated = export_edited_image(&source, full_rotated, 1, &[], version).unwrap();
        let rotated_image = image::open(&rotated).unwrap().into_rgba8();
        assert_eq!(rotated_image, image::imageops::rotate90(&image));
        let rotated_crop = CropPixels {
            left: 2,
            top: 3,
            right: 6,
            bottom: 8,
            ..full_rotated
        };
        let rotated_bitmap =
            edited_clipboard_bitmap(&source, rotated_crop, 1, &[], version).unwrap();
        assert_eq!(&rotated_bitmap[124..128], &[130, 7, 3, 128]);
        assert_eq!(
            &rotated_bitmap[rotated_bitmap.len() - 4..],
            &[130, 4, 7, 128]
        );
        let mut redaction = region;
        redaction.rotate_clockwise();
        let marks = [redaction];
        let redacted = export_edited_image(&source, rotated_crop, 1, &marks, version).unwrap();
        let flattened = image::open(&redacted).unwrap().into_rgba8();
        let clipboard = edited_clipboard_bitmap(&source, rotated_crop, 1, &marks, version).unwrap();
        for (x, y, pixel) in flattened.enumerate_pixels() {
            let expected = if x >= 1 {
                [0, 0, 0, 255]
            } else {
                rotated_image.get_pixel(x + 2, y + 3).0
            };
            assert_eq!(pixel.0, expected);
            let [r, g, b, a] = expected;
            let offset = 124 + (y * flattened.width() + x) as usize * 4;
            assert_eq!(&clipboard[offset..offset + 4], &[b, g, r, a]);
        }
        assert_eq!(image::open(&source).unwrap().into_rgba8(), image);
        {
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .open(&source)
                .unwrap();
            file.write_all(b"changed").unwrap();
        }
        assert!(
            edited_clipboard_bitmap(&source, rotated_crop, 1, &marks, version)
                .unwrap_err()
                .contains("Image changed")
        );
        assert!(
            export_edited_image(&source, rotated_crop, 1, &marks, version)
                .unwrap_err()
                .contains("Image changed")
        );
        for path in [cropped, second, rotated, redacted, source] {
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn shelf_preview_keeps_source_dimensions_and_premultiplies_alpha() {
        let dir = std::env::temp_dir().join(format!("hytte-preview-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("image.png");
        image::RgbaImage::from_pixel(1200, 600, image::Rgba([200, 100, 50, 128]))
            .save(&source)
            .unwrap();
        let original = std::fs::read(&source).unwrap();
        let preview = shelf_preview(&source).unwrap();
        assert_eq!(preview.dimensions, (1200, 600));
        assert_eq!((preview.bitmap.w, preview.bitmap.h), (1044, 522));
        assert_eq!(&preview.bitmap.bgra[..4], &[25, 50, 100, 128]);
        assert_eq!(std::fs::read(&source).unwrap(), original);
        assert!(shelf_preview(&dir.join("missing.png")).is_err());
        std::fs::remove_file(source).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn batch_exports_unique_outputs_and_reports_unreadable_inputs() {
        let dir = std::env::temp_dir().join(format!("hytte-batch-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("source.png");
        let missing = dir.join("missing.png");
        DynamicImage::new_rgba8(20, 10).save(&source).unwrap();
        let rotated = rotate_image(&source).unwrap();
        assert_eq!(image::image_dimensions(&rotated).unwrap(), (10, 20));
        assert_eq!(image::image_dimensions(&source).unwrap(), (20, 10));
        let result = batch(BatchOp::Resize(10), &[source.clone(), missing], &dir);
        assert_eq!(result.summary, "1 of 2 images exported");
        assert!(result.copy.unwrap().contains("missing.png"));
        let first = dir.join("source-10px.png");
        assert_eq!(image::image_dimensions(&first).unwrap(), (10, 5));
        batch(BatchOp::Resize(10), std::slice::from_ref(&source), &dir);
        assert!(dir.join("source-10px-1.png").exists());
        let pdf = batch(BatchOp::Pdf, &[source.clone(), first], &dir)
            .open
            .unwrap();
        let data = std::fs::read(pdf).unwrap();
        assert!(data
            .windows(b"/Count 2".len())
            .any(|part| part == b"/Count 2"));
        let plain = dir.join("notes");
        std::fs::write(&plain, b"note").unwrap();
        let result = batch(BatchOp::CopyFiles, &[plain, dir.join("missing")], &dir);
        assert_eq!(result.summary, "Copied 1 of 2 files");
        assert_eq!(std::fs::read(dir.join("notes-1")).unwrap(), b"note");
        assert_eq!(std::fs::read(dir.join("notes")).unwrap(), b"note");
        assert_eq!(dir.parent(), Some(std::env::temp_dir().as_path()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Deterministic pseudo-noise: incompressible enough to need real work.
    fn noisy(w: u32, h: u32) -> DynamicImage {
        let mut x = 0x2545F491u32;
        DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |_, _| {
            let mut n = || {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                (x >> 24) as u8
            };
            image::Rgb([n(), n(), n()])
        }))
    }

    #[test]
    fn fits_under_the_limit_by_quality_then_scale() {
        let img = noisy(600, 600);
        let big = jpeg(&flatten(&img), START_QUALITY).len() as u64;
        // Reachable by quality alone.
        let b = fit_jpeg(flatten(&img), big * 3 / 4).expect("quality pass");
        assert!(b.len() as u64 <= big * 3 / 4);
        // Needs shrinking: far below what MIN_QUALITY can reach at full size.
        let tiny = 20_000;
        let b = fit_jpeg(flatten(&img), tiny).expect("scale pass");
        assert!(b.len() as u64 <= tiny);
        let d = image::load_from_memory(&b).unwrap();
        assert!(d.width() < 600, "image was scaled down");
    }

    #[test]
    fn compress_skips_small_files_and_never_overwrites() {
        let dir = std::env::temp_dir().join("hytte-convert");
        let _ = std::fs::create_dir_all(&dir);
        let src = dir.join("small.png");
        image::RgbaImage::from_pixel(8, 8, image::Rgba([1, 2, 3, 255]))
            .save(&src)
            .unwrap();
        let err = compress(&src, 5, |_, _| unreachable!()).err().unwrap();
        assert!(err.starts_with("Already under"), "{err}");
    }

    #[test]
    fn transparent_pixels_flatten_to_white() {
        let img = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            1,
            1,
            image::Rgba([0, 0, 0, 0]),
        ));
        assert_eq!(flatten(&img).get_pixel(0, 0).0, [255, 255, 255]);
    }

    #[test]
    fn pdf_structure_and_xref_offsets_resolve() {
        let page = |w, h| PdfPage {
            w,
            h,
            gray: false,
            dct: true,
            data: vec![1, 2, 3],
        };
        let pdf = pdf_from_pages(&[page(100, 200), page(300, 100)]);
        // Offsets are byte offsets; the header has non-UTF-8 bytes, so only slice the ASCII tail as text.
        assert!(
            pdf.starts_with(b"%PDF-")
                && pdf.ends_with(
                    b"%%EOF
"
                )
        );
        let find = |needle: &[u8]| {
            pdf.windows(needle.len())
                .rposition(|w| w == needle)
                .unwrap()
        };
        let tail = String::from_utf8_lossy(
            &pdf[find(
                b"xref
0 ",
            )..],
        )
        .into_owned();
        let sx: usize = tail
            .rsplit(
                "startxref
",
            )
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            sx,
            find(
                b"xref
0 "
            ),
            "startxref points at the table"
        );
        assert!(
            tail.starts_with(
                "xref
0 9
"
            ),
            "1 catalog + 1 pages + 2x3"
        );
        for (i, line) in tail.lines().skip(3).take(8).enumerate() {
            let off: usize = line[..10].parse().unwrap();
            assert!(
                pdf[off..].starts_with(format!("{} 0 obj", i + 1).as_bytes()),
                "object {}",
                i + 1
            );
        }
        assert!(pdf.windows(8).any(|w| w == b"/Count 2"));
    }

    #[test]
    fn pages_are_fitted_inside_the_margins() {
        let (pg, (x, y, w, h)) = place(4000, 1000); // landscape
        assert_eq!(pg, (842.0, 595.0));
        assert!(
            x >= MARGIN - 1e-9
                && y >= 0.0
                && x + w <= pg.0 - MARGIN + 1e-9
                && y + h <= pg.1 - MARGIN + 1e-9
        );
    }

    #[test]
    fn png_to_pdf_roundtrip() {
        let dir = std::env::temp_dir().join("hytte-convert-pdf");
        let _ = std::fs::create_dir_all(&dir);
        let src = dir.join("a.png");
        noisy(64, 64).save(&src).unwrap();
        let out = dir.join("a.pdf");
        let c = to_pdf(&[src], |_, _| out.clone()).unwrap();
        let bytes = std::fs::read(&c.path).unwrap();
        assert!(bytes.starts_with(b"%PDF-") && c.after == bytes.len() as u64);
    }

    #[test]
    fn jpeg_pages_pass_through_from_the_header() {
        let dir = std::env::temp_dir().join("hytte-convert-jpg");
        let _ = std::fs::create_dir_all(&dir);
        let src = dir.join("a.jpg");
        noisy(64, 32).save(&src).unwrap();
        let p = page_for(&src).unwrap();
        assert_eq!((p.w, p.h, p.gray, p.dct), (64, 32, false, true));
        assert_eq!(
            p.data,
            std::fs::read(&src).unwrap(),
            "original bytes, not re-encoded"
        );
        let bad = dir.join("not-a.jpg");
        std::fs::write(&bad, b"definitely not a jpeg").unwrap();
        assert!(page_for(&bad).is_err());
    }
}
