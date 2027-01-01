use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

pub const MAX_OCR_OUTPUT_BYTES: usize = 512 * 1024;
pub const OCR_PSM_MODE: &str = "4";

#[derive(Debug, Clone, PartialEq)]
pub struct OcrLine {
    pub text: String,
    pub confidence: f64,
    pub bbox: [i32; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct OcrOutput {
    pub lines: Vec<OcrLine>,
    pub raw_text: String,
    pub engine: String,
    pub language: String,
    pub processing_ms: u64,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum OcrExtractError {
    #[error("OCR engine is not available on this host")]
    EngineNotFound,
    #[error("OCR produced no readable text")]
    EmptyOutput,
    #[error("OCR output exceeds 512 KiB safety bound")]
    OutputTooLarge,
    #[error("OCR extraction failed: {0}")]
    Failed(String),
}

impl OcrExtractError {
    #[must_use]
    pub const fn error_key(&self) -> &'static str {
        match self {
            Self::EngineNotFound => "ocr_engine_not_found",
            Self::EmptyOutput => "ocr_empty_output",
            Self::OutputTooLarge => "ocr_output_too_large",
            Self::Failed(_) => "ocr_extraction_failed",
        }
    }
}

struct LineAccumulator {
    line_key: String,
    text: String,
    word_confidences: Vec<f64>,
    bbox: [i32; 4],
}

fn parse_word_row(row: &str) -> Option<(String, String, f64, [i32; 4])> {
    let fields: Vec<&str> = row.trim_end_matches(['\r', '\n']).split('\t').collect();
    if fields.len() < 12 || fields[0] == "level" {
        return None;
    }
    let level: i32 = fields[0].parse().ok()?;
    if level != 5 {
        return None;
    }
    let text = fields[11].trim();
    let conf: f64 = fields[10].parse().ok()?;
    if text.is_empty() || conf < 0.0 {
        return None;
    }
    let bbox = [
        fields[6].parse().unwrap_or(0),
        fields[7].parse().unwrap_or(0),
        fields[8].parse().unwrap_or(0),
        fields[9].parse().unwrap_or(0),
    ];
    let line_key = format!("{}_{}_{}", fields[1], fields[2], fields[4]);
    Some((line_key, text.to_owned(), conf, bbox))
}

#[must_use]
pub fn parse_tesseract_tsv(tsv_output: &str) -> Vec<OcrLine> {
    let mut accumulators: Vec<LineAccumulator> = Vec::new();

    for row in tsv_output.lines() {
        let Some((line_key, word_text, conf, word_bbox)) = parse_word_row(row) else {
            continue;
        };

        if let Some(current) = accumulators.last_mut()
            && current.line_key == line_key
        {
            current.text.push(' ');
            current.text.push_str(&word_text);
            current.word_confidences.push(conf);

            let right = (current.bbox[0] + current.bbox[2]).max(word_bbox[0] + word_bbox[2]);
            let bottom = (current.bbox[1] + current.bbox[3]).max(word_bbox[1] + word_bbox[3]);
            current.bbox[0] = current.bbox[0].min(word_bbox[0]);
            current.bbox[1] = current.bbox[1].min(word_bbox[1]);
            current.bbox[2] = right - current.bbox[0];
            current.bbox[3] = bottom - current.bbox[1];
        } else {
            accumulators.push(LineAccumulator {
                line_key,
                text: word_text,
                word_confidences: vec![conf],
                bbox: word_bbox,
            });
        }
    }

    accumulators
        .into_iter()
        .map(|acc| {
            let sum: f64 = acc.word_confidences.iter().sum();
            let count = u32::try_from(acc.word_confidences.len()).unwrap_or(1);
            OcrLine {
                text: acc.text,
                confidence: sum / f64::from(count),
                bbox: acc.bbox,
            }
        })
        .collect()
}

pub trait OcrEngine {
    fn extract(&self, image_paths: &[PathBuf]) -> Result<OcrOutput, OcrExtractError>;
}

#[derive(Debug, Default, Clone)]
pub struct SystemTesseractEngine;

impl SystemTesseractEngine {
    #[must_use]
    pub fn preferred_language() -> &'static str {
        let Ok(out) = Command::new("tesseract").arg("--list-langs").output() else {
            return "eng";
        };
        if !out.status.success() {
            return "eng";
        }
        let langs: HashSet<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .skip(1)
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty())
            .collect();
        if langs.contains("por") && langs.contains("eng") {
            "por+eng"
        } else if langs.contains("por") {
            "por"
        } else {
            "eng"
        }
    }
}

impl OcrEngine for SystemTesseractEngine {
    fn extract(&self, image_paths: &[PathBuf]) -> Result<OcrOutput, OcrExtractError> {
        let start = Instant::now();
        let lang = Self::preferred_language();
        let mut all_lines = Vec::new();

        for path in image_paths {
            let output = Command::new("tesseract")
                .arg(path)
                .args(["stdout", "-l", lang, "--psm", OCR_PSM_MODE, "tsv"])
                .output()
                .map_err(|err| {
                    if err.kind() == std::io::ErrorKind::NotFound {
                        OcrExtractError::EngineNotFound
                    } else {
                        OcrExtractError::Failed(err.to_string())
                    }
                })?;

            if !output.status.success() {
                let err_txt = String::from_utf8_lossy(&output.stderr);
                let preview: String = err_txt.chars().take(200).collect();
                return Err(OcrExtractError::Failed(preview));
            }
            let tsv = String::from_utf8_lossy(&output.stdout);
            all_lines.extend(parse_tesseract_tsv(&tsv));
        }

        let lines: Vec<OcrLine> = all_lines
            .into_iter()
            .filter(|l| !l.text.trim().is_empty())
            .collect();
        let raw_text = lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");

        if raw_text.trim().is_empty() {
            return Err(OcrExtractError::EmptyOutput);
        }
        if raw_text.len() > MAX_OCR_OUTPUT_BYTES {
            return Err(OcrExtractError::OutputTooLarge);
        }

        let processing_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
        Ok(OcrOutput {
            lines,
            raw_text,
            engine: "tesseract".to_owned(),
            language: lang.to_owned(),
            processing_ms,
        })
    }
}

#[derive(Debug, Clone)]
pub struct StubOcrEngine {
    pub output: OcrOutput,
}

impl OcrEngine for StubOcrEngine {
    fn extract(&self, _image_paths: &[PathBuf]) -> Result<OcrOutput, OcrExtractError> {
        if self.output.raw_text.trim().is_empty() {
            return Err(OcrExtractError::EmptyOutput);
        }
        Ok(self.output.clone())
    }
}
