pub mod comparator;
pub mod extractor;
pub mod parser;
pub mod preprocessor;

pub use comparator::{
    ComparisonStatus, FieldComparison, SourceComparisonReport, compare_structured_and_ocr,
};
pub use extractor::{
    MAX_OCR_OUTPUT_BYTES, OcrEngine, OcrExtractError, OcrLine, OcrOutput, StubOcrEngine,
    SystemTesseractEngine, parse_tesseract_tsv,
};
pub use parser::{
    ConfidenceLevel, OcrFieldConfidences, OcrItemSnapshot, OcrParsedItem, OcrReceiptDraft,
    parse_brazilian_price_cents, parse_ocr_receipt,
};
pub use preprocessor::{
    MAX_OCR_FILE_BYTES, MAX_OCR_PIXELS, MAX_PDF_PAGES, PreprocessError,
    extract_pdf_source_text, preprocess_ocr_file,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draft::{FiscalDraft, FiscalDraftItem};
    use std::path::Path;
    use uuid::Uuid;

    #[test]
    fn parses_tsv_lines_and_brazilian_receipt_with_confidences_and_comparison() {
        let tsv = "\
level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
5\t1\t1\t1\t1\t1\t10\t10\t100\t12\t92.0\tSUPERMERCADO\n\
5\t1\t1\t1\t1\t2\t120\t10\t80\t12\t90.0\tEXEMPLO\n\
5\t1\t2\t1\t1\t1\t10\t40\t60\t12\t88.0\t1 ARROZ 5KG\n\
5\t1\t2\t1\t1\t2\t80\t40\t30\t12\t88.0\t24,90\n\
5\t1\t2\t1\t2\t1\t10\t60\t70\t12\t55.0\tFEIJAO\n\
5\t1\t2\t1\t2\t2\t90\t60\t30\t12\t55.0\t8,50\n\
5\t1\t3\t1\t1\t1\t10\t90\t50\t12\t95.0\tVALOR\n\
5\t1\t3\t1\t1\t2\t70\t90\t40\t12\t95.0\tTOTAL\n\
5\t1\t3\t1\t1\t3\t120\t90\t50\t12\t95.0\t33,40\n\
5\t1\t3\t1\t2\t1\t10\t110\t90\t12\t91.0\t15/11/2026\n\
5\t1\t3\t1\t2\t2\t110\t110\t60\t12\t91.0\t14:32:00\n";

        let lines = parse_tesseract_tsv(tsv);
        let output = OcrOutput {
            lines,
            raw_text: "stub".to_owned(),
            engine: "tesseract".to_owned(),
            language: "eng".to_owned(),
            processing_ms: 12,
        };
        let draft = parse_ocr_receipt(&output);
        assert_eq!(draft.issuer.as_deref(), Some("SUPERMERCADO EXEMPLO"));
        assert_eq!(draft.total_cents, Some(3340));
        assert_eq!(draft.issued_at.as_deref(), Some("2026-11-15T14:32:00"));
        assert_eq!(draft.items.len(), 2);
        assert_eq!(draft.items[0].price_cents, 2490);
        assert_eq!(draft.items[0].confidence, ConfidenceLevel::High);
        assert_eq!(draft.items[1].confidence, ConfidenceLevel::Low);

        let structured = FiscalDraft {
            access_key: None,
            issuer: Some("SUPERMERCADO EXEMPLO LTDA".to_owned()),
            issued_at: None,
            total_cents: 4000,
            items: vec![
                FiscalDraftItem {
                    description: "A".to_owned(),
                    price_cents: 2000,
                    confidence: None,
                },
                FiscalDraftItem {
                    description: "B".to_owned(),
                    price_cents: 2000,
                    confidence: None,
                },
            ],
            source: "xml".to_owned(),
            fiscal_details: None,
            discount_cents: 0,
            freight_cents: 0,
        };
        let (_merged, report) = compare_structured_and_ocr(&structured, &draft);
        assert!(report.review_required);
    }

    #[test]
    fn evaluates_ocr_pipeline_on_naruto_08_fixtures() {
        let fixtures_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../spec/fixtures/files/ocr_naruto_08");
        let work_dir = std::env::temp_dir().join(format!("ocr_eval_{}", Uuid::new_v4()));

        // 1. Clear cupom image yields expected issuer, total & items
        let pre = preprocess_ocr_file(&fixtures_dir.join("clear_cupom.jpg"), &work_dir)
            .expect("preprocess clear_cupom");
        let engine = SystemTesseractEngine;
        let out = engine.extract(&pre).expect("ocr clear_cupom");
        let parsed = parse_ocr_receipt(&out);
        assert_eq!(parsed.issuer.as_deref(), Some("SUPERMERCADO EXEMPLO LTDA"));
        assert_eq!(parsed.total_cents, Some(8529));
        assert!(parsed.items.len() >= 4);

        // 2. Unreadable receipt fails cleanly with EmptyOutput
        let bad_pre = preprocess_ocr_file(&fixtures_dir.join("unreadable.jpg"), &work_dir)
            .expect("preprocess unreadable");
        let bad_res = engine.extract(&bad_pre);
        assert!(matches!(bad_res, Err(OcrExtractError::EmptyOutput)));

        // 3. Image-only scanned DANFE PDF has no selectable key and renders via pdftoppm
        let pdf_path = fixtures_dir.join("scanned_danfe.pdf");
        assert_eq!(
            extract_pdf_source_text(&pdf_path).expect("pdf text scan"),
            None
        );
        let pdf_pages = preprocess_ocr_file(&pdf_path, &work_dir).expect("pdf rasterize");
        assert_eq!(pdf_pages.len(), 1);
        let pdf_ocr = engine.extract(&pdf_pages).expect("ocr scanned danfe");
        let pdf_draft = parse_ocr_receipt(&pdf_ocr);
        assert_eq!(pdf_draft.total_cents, Some(373_880));

        let _ = std::fs::remove_dir_all(&work_dir);
    }
}
