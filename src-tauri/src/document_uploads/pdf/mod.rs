//! PDF-owned source and derived page-text storage.
//!
//! PDF.js extraction and rendering live in the frontend. Native PDF storage
//! and OCR belong here so the HTML and EPUB paths stay independent.

pub(super) mod index;
#[cfg(feature = "myna-ocr-linked")]
pub(crate) mod myna;
pub(super) mod narration;
pub(super) mod page_text;
mod source;
mod table_recovery;
pub(crate) mod visuals;

pub(crate) use index::{
    begin_pdf_recognition, discard_pdf_recognition, finalize_pdf_index, get_pdf_narration_segments,
    get_pdf_page_text_layer, pdf_has_ocr_text, pdf_reading_text, store_pdf_page_text,
    PdfFinalizeRequest, PdfPageReview, PdfPageTextReadRequest, PdfPageTextRequest,
    PdfPageTextResponse, PdfReadingText, PdfRecognitionRequest,
};
pub(crate) use narration::{
    collect_compounds, index_entry_complete, reading_continues, running_key, visual_line_join,
    LineJoin, PdfNarrationSegment, ReadingMargins, ReadingSeamEdges, ReadingStyles,
};
#[cfg(feature = "myna-ocr-linked")]
pub(crate) use page_text::{catalog_number, PageTextLayer};
pub(crate) use page_text::{
    heading_label_tail, navigation_entry, number_cell, page_number, predominantly_arabic,
    right_to_left, ContentsPage, ReadingBlock, TextStyleRun, STYLE_BOLD, STYLE_ITALIC,
    STYLE_SUPERSCRIPT,
};
#[cfg(feature = "native-tts-core")]
pub(crate) use source::restore_audiobook_pdf;
pub(crate) use source::{
    get_pdf_source_bytes, get_pdf_source_path, import_pdf_source, restore_transferred_pdf,
    SOURCE_FILE_NAME,
};
