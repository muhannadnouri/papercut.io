use super::{save_error, save_zip, write_zip_entry, ZipExport};
use crate::document_uploads::pdf::{
    collect_compounds, heading_label_tail, page_number, predominantly_arabic, reading_continues,
    visual_line_join, ContentsPage, LineJoin, PdfPageReview, ReadingBlock, ReadingSeamEdges,
    ReadingStyles, TextStyleRun, STYLE_BOLD, STYLE_ITALIC, STYLE_SUPERSCRIPT,
};
use crate::document_uploads::{
    escape_html_text, get_pdf_source_path, pdf_reading_text, with_document_reference_lock,
    PdfReadingText, MAX_PDF_UPLOAD_BYTES, MAX_UPLOAD_BYTES,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, Write};
use tauri::Runtime;

#[derive(Clone, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct ReadingCopyOptions {
    #[serde(skip)]
    text_sources: Vec<&'static str>,
    continuous: bool,
    show_source_page_links: bool,
    navigation: PdfNavigation,
    selected_pages: Option<Vec<usize>>,
    skipped_images: Option<HashMap<usize, String>>,
}

impl Default for ReadingCopyOptions {
    fn default() -> Self {
        Self {
            text_sources: Vec::new(),
            continuous: false,
            show_source_page_links: false,
            navigation: PdfNavigation::default(),
            selected_pages: None,
            skipped_images: None,
        }
    }
}

#[derive(Clone, Default, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct PdfNavigation {
    labels: Vec<String>,
    outline: Vec<OutlineEntry>,
    notes: Vec<NativeNote>,
}

#[derive(Clone, serde::Deserialize)]
struct OutlineEntry {
    title: String,
    page: usize,
    depth: usize,
}

#[derive(Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativeNote {
    page: usize,
    number: u16,
    target_page: usize,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    exceeds_import_limit: bool,
}

/// Capture the committed text and open the matching source under one lock.
/// Release it before showing the platform picker, which can stay open indefinitely.
/// Page selection affects only the HTML. The archive always includes the full PDF.
#[tauri::command]
pub async fn export_pdf_reading_copy<R: Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::WebviewWindow<R>,
    document_url: String,
    options: Option<ReadingCopyOptions>,
) -> Result<Option<ExportResult>, String> {
    if window.label() != "main" {
        return Err("Export requires the main reader window.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let options = options.unwrap_or_default();
        let (text, mut source) = with_document_reference_lock(|| {
            let text = pdf_reading_text(&app, &document_url, |count| {
                page_mask(&options, count).map_err(save_error)
            })?;
            let path = get_pdf_source_path(&app, &document_url)?;
            let file = File::open(path).map_err(save_error)?;
            Ok((text, file))
        })?;
        let mut html_size = 0;
        let saved = save_zip(
            &app,
            ZipExport {
                title: "Export PDF Reading Copy",
                file_name: "pdf-reading-copy.zip",
            },
            |file| {
                html_size = write_copy(file, text, &mut source, options)?;
                Ok(())
            },
        )?;
        Ok(saved.then_some(ExportResult {
            exceeds_import_limit: html_size > MAX_UPLOAD_BYTES,
        }))
    })
    .await
    .map_err(save_error)?
}

fn write_copy<W: Write + Seek>(
    file: W,
    text: PdfReadingText,
    source: &mut impl Read,
    mut options: ReadingCopyOptions,
) -> Result<u64, String> {
    options.text_sources = text.text_sources;
    let mut pages: Vec<_> = text
        .pages
        .iter()
        .zip(text.layouts)
        .map(|(page, layout)| {
            if let Some(layout) = layout {
                return layout;
            }
            page.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(|line| ReadingBlock::Paragraph(vec![line.to_owned()]))
                .collect()
        })
        .collect();
    let labels = remove_running_furniture(&mut pages, &text.edges);
    write_copy_with_metadata(
        file,
        &text.title,
        text.partial,
        pages,
        source,
        &labels,
        &text.review_pages,
        &text.styles,
        &text.seam_edges,
        options,
    )
}

#[cfg(test)]
pub(crate) fn write_reading_copy<W: Write + Seek>(
    file: W,
    title: &str,
    partial: bool,
    pages: impl IntoIterator<Item = Vec<ReadingBlock>>,
    source: &mut impl Read,
) -> Result<(), String> {
    write_copy_with_metadata(
        file,
        title,
        partial,
        pages,
        source,
        &[],
        &[],
        &[],
        &[],
        ReadingCopyOptions {
            show_source_page_links: true,
            ..Default::default()
        },
    )
    .map(|_| ())
}

fn write_copy_with_metadata<W: Write + Seek>(
    file: W,
    title: &str,
    partial: bool,
    pages: impl IntoIterator<Item = Vec<ReadingBlock>>,
    source: &mut impl Read,
    labels: &[Option<u32>],
    review_pages: &[PdfPageReview],
    styles: &[ReadingStyles],
    seam_edges: &[ReadingSeamEdges],
    options: ReadingCopyOptions,
) -> Result<u64, String> {
    let mut zip = zip::ZipWriter::new(file);
    let mut source = HashedSource {
        source,
        digest: Sha256::new(),
    };
    let bytes = write_zip_entry(
        &mut zip,
        "original.pdf",
        &mut (&mut source).take(MAX_PDF_UPLOAD_BYTES + 1),
    )?;
    if bytes == 0 || bytes > MAX_PDF_UPLOAD_BYTES {
        return Err("The PDF source is missing or exceeds the export size limit.".into());
    }
    let source_id = format!("{:x}", source.digest.finalize());
    zip.start_file(
        "reading.html",
        zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated),
    )
    .map_err(save_error)?;
    let mut html = CountBytes {
        writer: &mut zip,
        bytes: 0,
    };
    write_html(
        &mut html,
        title,
        &source_id,
        partial,
        pages,
        labels,
        review_pages,
        styles,
        seam_edges,
        options,
    )
    .map_err(save_error)?;
    let bytes = html.bytes;
    zip.finish().map_err(save_error)?;
    Ok(bytes)
}

struct CountBytes<W> {
    writer: W,
    bytes: u64,
}

impl<W: Write> Write for CountBytes<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let written = self.writer.write(buf)?;
        self.bytes += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.writer.flush()
    }
}

struct HashedSource<'a, R> {
    source: &'a mut R,
    digest: Sha256,
}

impl<R: Read> Read for HashedSource<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let n = self.source.read(buffer)?;
        self.digest.update(&buffer[..n]);
        Ok(n)
    }
}

fn page_mask(options: &ReadingCopyOptions, count: usize) -> std::io::Result<Vec<bool>> {
    let invalid = || {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Invalid PDF page selection or page images",
        )
    };
    let Some(selected) = &options.selected_pages else {
        if options.skipped_images.is_some() {
            return Err(invalid());
        }
        return Ok(vec![true; count]);
    };
    if selected.is_empty() || selected.len() > count {
        return Err(invalid());
    }
    let mut included = vec![false; count];
    for &page in selected {
        if page == 0 || page > count || included[page - 1] {
            return Err(invalid());
        }
        included[page - 1] = true;
    }
    Ok(included)
}

fn selection(options: &ReadingCopyOptions, count: usize) -> std::io::Result<Vec<bool>> {
    let included = page_mask(options, count)?;
    let invalid = || {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Invalid PDF page selection or page images",
        )
    };
    if let Some(images) = &options.skipped_images {
        if images.len() != included.iter().filter(|&&keep| !keep).count() {
            return Err(invalid());
        }
        let mut bytes = 0usize;
        for (&page, jpeg) in images {
            bytes = bytes.saturating_add(jpeg.len());
            let unselected_page = (1..=count).contains(&page) && !included[page - 1];
            if !unselected_page || bytes > 64 * 1024 * 1024 {
                return Err(invalid());
            }
            let data = STANDARD.decode(jpeg).map_err(|_| invalid())?;
            let reader = image::ImageReader::with_format(
                std::io::Cursor::new(data),
                image::ImageFormat::Jpeg,
            );
            let (width, height) = reader.into_dimensions().map_err(|_| invalid())?;
            if width == 0
                || height == 0
                || width > 4096
                || height > 4096
                || u64::from(width) * u64::from(height) > 9_000_000
            {
                return Err(invalid());
            }
        }
    }
    Ok(included)
}

mod html;
mod navigation;
mod notes;
#[cfg(test)]
mod tests;

use html::write_html;
use navigation::*;
use notes::*;
