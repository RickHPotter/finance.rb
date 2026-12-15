use image::ImageReader;
use image::imageops::FilterType;
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use uuid::Uuid;

use crate::access_key::AccessKey;
use crate::source_key::{GOIAS_HOST, GOIAS_PATH};

pub const MAX_OCR_FILE_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_OCR_PIXELS: u64 = 25_000_000;
pub const MAX_PDF_PAGES: usize = 3;
pub const TARGET_DPI_WIDTH: u32 = 2400;
pub const MAX_PDF_TEXT_BYTES: usize = 512 * 1024;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PreprocessError {
    #[error("uploaded file is missing")]
    FileMissing,
    #[error("file exceeds maximum allowed size of 10 MiB")]
    FileTooLarge,
    #[error("unsupported or unreadable image format")]
    UnreadableImage,
    #[error("image dimensions exceed maximum 25,000,000 pixels")]
    ImageTooLarge,
    #[error("PDF exceeds maximum of 3 pages")]
    PdfTooManyPages,
    #[error("PDF text or rendering tool unavailable")]
    PdfToolUnavailable,
}

impl PreprocessError {
    #[must_use]
    pub const fn error_key(&self) -> &'static str {
        match self {
            Self::FileMissing => "ocr_file_missing",
            Self::FileTooLarge => "ocr_file_too_large",
            Self::UnreadableImage => "ocr_unreadable_image",
            Self::ImageTooLarge => "ocr_image_too_large",
            Self::PdfTooManyPages => "ocr_pdf_too_many_pages",
            Self::PdfToolUnavailable => "ocr_pdf_unavailable",
        }
    }
}

fn goias_qr_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let host = regex::escape(GOIAS_HOST);
        let path = regex::escape(GOIAS_PATH);
        Regex::new(&format!(
            r"https://{host}{path}\?p=\d{{44}}\|[\d|A-Fa-f]{{1,180}}"
        ))
        .expect("valid goias qr regex")
    })
}

fn key_scan_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?:\d\s*){44}").expect("valid 44-digit regex"))
}

/// Scans selectable text from up to 3 pages of a PDF for a Goiás QR URL or
/// valid 44-digit NF-e/NFC-e access key. Returns `Ok(None)` when the PDF
/// contains no selectable text (triggering the OCR image fallback).
pub fn extract_pdf_source_text(pdf_path: &Path) -> Result<Option<String>, PreprocessError> {
    let meta = fs::metadata(pdf_path).map_err(|_| PreprocessError::FileMissing)?;
    if meta.len() > MAX_OCR_FILE_BYTES {
        return Err(PreprocessError::FileTooLarge);
    }

    let out = Command::new("pdftotext")
        .args(["-f", "1", "-l", "3", "-enc", "UTF-8"])
        .arg(pdf_path)
        .arg("-")
        .output()
        .map_err(|_| PreprocessError::PdfToolUnavailable)?;

    if !out.status.success() || out.stdout.len() > MAX_PDF_TEXT_BYTES {
        return Err(PreprocessError::UnreadableImage);
    }

    let text = String::from_utf8_lossy(&out.stdout);
    if text.trim().is_empty() {
        return Ok(None);
    }

    let collapsed: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if let Some(m) = goias_qr_regex().find(&collapsed) {
        return Ok(Some(m.as_str().to_owned()));
    }

    for candidate in key_scan_regex().find_iter(&text) {
        let digits: String = candidate
            .as_str()
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        if let Ok(key) = AccessKey::parse(&digits) {
            return Ok(Some(key.as_str().to_owned()));
        }
    }

    Ok(None)
}

fn normalize_raster_image(input_path: &Path, output_path: &Path) -> Result<(), PreprocessError> {
    let reader = ImageReader::open(input_path)
        .map_err(|_| PreprocessError::UnreadableImage)?
        .with_guessed_format()
        .map_err(|_| PreprocessError::UnreadableImage)?;

    let (orig_width, orig_height) = reader
        .into_dimensions()
        .map_err(|_| PreprocessError::UnreadableImage)?;
    if u64::from(orig_width) * u64::from(orig_height) > MAX_OCR_PIXELS {
        return Err(PreprocessError::ImageTooLarge);
    }

    let decoded = ImageReader::open(input_path)
        .map_err(|_| PreprocessError::UnreadableImage)?
        .with_guessed_format()
        .map_err(|_| PreprocessError::UnreadableImage)?
        .decode()
        .map_err(|_| PreprocessError::UnreadableImage)?;

    let gray = decoded.grayscale();
    let final_img = if gray.width() > TARGET_DPI_WIDTH {
        let scaled_height = (u64::from(gray.height()) * u64::from(TARGET_DPI_WIDTH)
            / u64::from(gray.width()))
        .max(1);
        let h_u32 = u32::try_from(scaled_height).unwrap_or(gray.height());
        gray.resize(TARGET_DPI_WIDTH, h_u32, FilterType::Triangle)
    } else {
        gray
    };

    final_img
        .save(output_path)
        .map_err(|_| PreprocessError::UnreadableImage)?;
    Ok(())
}

fn preprocess_pdf_pages(pdf_path: &Path, output_dir: &Path) -> Result<Vec<PathBuf>, PreprocessError> {
    let tag = Uuid::new_v4().simple().to_string();
    let prefix = output_dir.join(format!("ocr_pdf_{tag}"));
    let last_page = (MAX_PDF_PAGES + 1).to_string();

    let status = Command::new("pdftoppm")
        .args(["-png", "-r", "250", "-f", "1", "-l", &last_page])
        .arg(pdf_path)
        .arg(&prefix)
        .status()
        .map_err(|_| PreprocessError::PdfToolUnavailable)?;
    if !status.success() {
        return Err(PreprocessError::UnreadableImage);
    }

    let mut rendered: Vec<PathBuf> = fs::read_dir(output_dir)
        .map_err(|_| PreprocessError::UnreadableImage)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            let is_prefix = p
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&format!("ocr_pdf_{tag}")));
            let is_png = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
            is_prefix && is_png
        })
        .collect();
    rendered.sort();

    if rendered.is_empty() {
        return Err(PreprocessError::UnreadableImage);
    }
    if rendered.len() > MAX_PDF_PAGES {
        for p in &rendered {
            let _ = fs::remove_file(p);
        }
        return Err(PreprocessError::PdfTooManyPages);
    }

    let mut normalized = Vec::with_capacity(rendered.len());
    for (idx, page_path) in rendered.iter().enumerate() {
        let out_path = output_dir.join(format!("ocr_page_{tag}_{idx}.png"));
        normalize_raster_image(page_path, &out_path)?;
        let _ = fs::remove_file(page_path);
        normalized.push(out_path);
    }
    Ok(normalized)
}

pub fn preprocess_ocr_file(
    input_path: &Path,
    output_dir: &Path,
) -> Result<Vec<PathBuf>, PreprocessError> {
    let meta = fs::metadata(input_path).map_err(|_| PreprocessError::FileMissing)?;
    if meta.len() > MAX_OCR_FILE_BYTES {
        return Err(PreprocessError::FileTooLarge);
    }
    fs::create_dir_all(output_dir).map_err(|_| PreprocessError::UnreadableImage)?;

    let is_pdf = input_path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"));

    if is_pdf {
        return preprocess_pdf_pages(input_path, output_dir);
    }

    let out_path = output_dir.join(format!("ocr_pre_{}.png", Uuid::new_v4().simple()));
    normalize_raster_image(input_path, &out_path)?;
    Ok(vec![out_path])
}
