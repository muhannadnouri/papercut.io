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
    continuous: bool,
    show_source_page_links: bool,
    navigation: PdfNavigation,
    selected_pages: Option<Vec<usize>>,
    skipped_images: Option<HashMap<usize, String>>,
}

impl Default for ReadingCopyOptions {
    fn default() -> Self {
        Self {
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
    options: ReadingCopyOptions,
) -> Result<u64, String> {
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

/// Suppress only repeated edge text and verified printed page numbers. Keep a
/// printed label only when it agrees with a neighboring page's numbering.
fn remove_running_furniture(
    pages: &mut [Vec<ReadingBlock>],
    edges: &[Vec<String>],
) -> Vec<Option<u32>> {
    let number = |text: &str| {
        let value = text.trim();
        if value.chars().count() > 7 {
            return None;
        }
        page_number(value).filter(|&n| n > 0)
    };
    let mut counts = HashMap::new();
    for edge in edges {
        for line in edge.iter().map(|line| line.trim()).collect::<HashSet<_>>() {
            if line.chars().count() >= 4 {
                *counts.entry(line).or_insert(0usize) += 1;
            }
        }
    }
    let candidates: Vec<HashSet<u32>> = edges
        .iter()
        .map(|edge| edge.iter().filter_map(|line| number(line)).collect())
        .collect();
    let mut labels: Vec<_> = candidates
        .iter()
        .enumerate()
        .map(|(i, values)| {
            let mut supported = values.iter().copied().filter(|&n| {
                let mut neighbors =
                    (i.saturating_sub(6)..(i + 7).min(candidates.len())).filter(|&j| {
                        j != i
                            && candidates[j]
                                .iter()
                                .any(|&other| other as i64 - j as i64 == n as i64 - i as i64)
                    });
                neighbors
                    .clone()
                    .any(|j| i.abs_diff(j) <= 3 && (values.len() == 1 || candidates[j].len() == 1))
                    || neighbors.nth(1).is_some()
            });
            let first = supported.next()?;
            supported.next().is_none().then_some(first)
        })
        .collect();
    // A recurring digit error can form a locally consistent but false run.
    // Discard conflicting labels inside a much stronger numbering sequence,
    // while allowing genuine resets before or after that sequence.
    let mut sequences: HashMap<i64, (usize, usize, usize)> = HashMap::new();
    for (index, label) in labels.iter().enumerate() {
        if let Some(number) = label {
            let entry = sequences
                .entry(*number as i64 - index as i64)
                .or_insert((0, index, index));
            entry.0 += 1;
            entry.2 = index;
        }
    }
    if let Some((&dominant, &(count, first, last))) = sequences
        .iter()
        .max_by_key(|(_, (count, _, _))| *count)
        .filter(|(dominant, (count, _, _))| {
            sequences
                .iter()
                .all(|(offset, (other, _, _))| offset == *dominant || other < count)
        })
    {
        for (index, label) in labels.iter_mut().enumerate().take(last).skip(first + 1) {
            if let Some(number) = label {
                let offset = *number as i64 - index as i64;
                if offset != dominant && count >= 4 * sequences[&offset].0 {
                    *label = None;
                }
            }
        }
    }
    for (i, (blocks, edge)) in pages.iter_mut().zip(edges).enumerate() {
        let furniture = |line: &str| {
            edge.iter().any(|candidate| candidate.trim() == line.trim())
                && (counts.get(line.trim()).copied().unwrap_or(0) >= 3
                    || labels[i].is_some_and(|label| number(line) == Some(label)))
        };
        let count = blocks.len();
        for (position, block) in blocks.iter_mut().enumerate() {
            if position >= 3 && position + 3 < count {
                continue;
            }
            match block {
                ReadingBlock::Paragraph(lines) => {
                    while lines.first().is_some_and(|line| furniture(line)) {
                        lines.remove(0);
                    }
                    while lines.last().is_some_and(|line| furniture(line)) {
                        lines.pop();
                    }
                }
                ReadingBlock::Heading { text, .. } if furniture(text) => {
                    *block = ReadingBlock::Paragraph(Vec::new());
                }
                _ => {}
            }
        }
        blocks.retain(|block| !matches!(block, ReadingBlock::Paragraph(lines) if lines.is_empty()));
    }
    labels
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
            if page == 0 || page > count || included[page - 1] || bytes > 64 * 1024 * 1024 {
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

fn contents_target(
    label: &str,
    destination: &ContentsPage,
    printed_pages: &HashMap<u32, Option<usize>>,
    headings: &HashMap<String, Option<usize>>,
    pages: &[Vec<ReadingBlock>],
) -> (Option<usize>, bool) {
    let arabic_title = predominantly_arabic(label.chars());
    let number = match destination {
        ContentsPage::Number(number) => Some(*number),
        ContentsPage::Uncertain(token) if arabic_title => page_number(token),
        ContentsPage::Uncertain(_) => None,
    };
    let printed = number.and_then(|number| printed_pages.get(&number).copied().flatten());
    let heading = headings.get(&heading_key(label)).copied().flatten();
    let target = if arabic_title {
        heading.or_else(|| {
            printed.filter(|&page| {
                pages
                    .get(page - 1)
                    .is_some_and(|blocks| arabic_title_on_page(label, blocks))
            })
        })
    } else {
        printed.or(heading)
    };
    let uncertain = target.is_none()
        || matches!(destination, ContentsPage::Uncertain(_))
        || (arabic_title && (printed.is_none() || printed != target));
    (target, uncertain)
}

fn page_list(
    writer: &mut impl Write,
    label: &str,
    pages: &[usize],
    source_id: &str,
) -> std::io::Result<()> {
    if pages.is_empty() {
        return Ok(());
    }
    write!(writer, "<li>{label} ({})<ul>", pages.len())?;
    for page in pages {
        write!(
            writer,
            r##"<li><a href="#page-{page}">PDF Page {page}</a> · <a href="original.pdf#page={page}" data-papercut-pdf-link="{source_id}:{page}">Open Source Page {page}</a></li>"##
        )?;
    }
    writeln!(writer, "</ul></li>")
}

fn write_html(
    writer: &mut impl Write,
    title: &str,
    source_id: &str,
    partial: bool,
    pages: impl IntoIterator<Item = Vec<ReadingBlock>>,
    labels: &[Option<u32>],
    review_pages: &[PdfPageReview],
    styles: &[ReadingStyles],
    seam_edges: &[ReadingSeamEdges],
    options: ReadingCopyOptions,
) -> std::io::Result<()> {
    let title = escape_html_text(title);
    let mut pages: Vec<_> = pages.into_iter().collect();
    let included = selection(&options, pages.len())?;
    let arabic = predominantly_arabic(
        pages
            .iter()
            .zip(&included)
            .filter_map(|(page, &keep)| keep.then_some(page))
            .flatten()
            .filter_map(|block| match block {
                ReadingBlock::Paragraph(lines) | ReadingBlock::List(lines) => {
                    Some(lines.as_slice())
                }
                ReadingBlock::Heading { text, .. } => Some(std::slice::from_ref(text)),
                _ => None,
            })
            .flatten()
            .flat_map(|text| text.chars()),
    );
    let (language, direction, english) = if arabic {
        ("und-Arab", r#" dir="rtl""#, r#" lang="en" dir="ltr""#)
    } else {
        ("und", "", "")
    };
    mark_cross_page_notes(&mut pages);
    let mut notes = NoteIndex {
        excluded: included
            .iter()
            .enumerate()
            .filter_map(|(index, keep)| (!keep).then_some(index + 1))
            .collect(),
        ..Default::default()
    };
    for (index, blocks) in pages.iter().enumerate() {
        for (block_index, block) in blocks.iter().enumerate() {
            if let ReadingBlock::Footnote { number, .. } = block {
                notes
                    .blocks
                    .entry(*number)
                    .or_default()
                    .push((index + 1, block_index + 1));
            }
        }
    }
    for note in options.navigation.notes.iter().take(4000) {
        if (1..=pages.len()).contains(&note.page) && (1..=pages.len()).contains(&note.target_page) {
            notes
                .native
                .entry((note.page, note.number))
                .and_modify(|page| {
                    if *page != Some(note.target_page) {
                        *page = None;
                    }
                })
                .or_insert(Some(note.target_page));
        }
    }
    let mut compounds = HashSet::new();
    for block in pages.iter().flatten() {
        if let ReadingBlock::Paragraph(lines) = block {
            for line in lines {
                collect_compounds(line, &mut compounds);
            }
        }
    }
    let empty_styles = ReadingStyles::new();
    let mut backlinks: HashMap<(usize, usize), Vec<String>> = HashMap::new();
    if !notes.blocks.is_empty() {
        for (index, blocks) in pages.iter().enumerate() {
            if !included[index] {
                continue;
            }
            for (block_index, block) in blocks.iter().enumerate() {
                if let ReadingBlock::Paragraph(lines) = block {
                    let (text, runs) = join_styled_lines(
                        lines,
                        &compounds,
                        styles.get(index).unwrap_or(&empty_styles),
                    );
                    for (target, id) in write_styled(
                        &mut std::io::sink(),
                        &text,
                        &runs,
                        index + 1,
                        block_index + 1,
                        &notes,
                    )? {
                        backlinks.entry(target).or_default().push(id);
                    }
                }
            }
        }
    }
    // PDF page labels are author-supplied. Use the OCR-derived labels only
    // when the PDF has no usable label metadata.
    let native_labels = &options.navigation.labels;
    let valid_labels = native_labels.len() == pages.len()
        && native_labels
            .iter()
            .all(|label| label.chars().count() <= 100)
        && native_labels
            .iter()
            .enumerate()
            .any(|(index, label)| label != &(index + 1).to_string());
    let labels = if valid_labels {
        native_labels
            .iter()
            .map(|label| page_number(label))
            .collect::<Vec<_>>()
    } else {
        labels.to_vec()
    };
    let mut printed_pages = HashMap::new();
    for (index, label) in labels.iter().enumerate() {
        if let Some(label) = label {
            printed_pages
                .entry(*label)
                .and_modify(|page| *page = None)
                .or_insert(Some(index + 1));
        }
    }
    let observed: Vec<_> = labels
        .iter()
        .enumerate()
        .filter_map(|(index, label)| label.map(|number| (index, number)))
        .collect();
    for pair in observed.windows(2).filter(|_| !valid_labels) {
        let [(start, number), (end, last)] = pair else {
            continue;
        };
        let distance = end - start;
        if distance <= 4 && number.checked_add(distance as u32) == Some(*last) {
            for offset in 1..distance {
                printed_pages
                    .entry(number + offset as u32)
                    .and_modify(|page| *page = None)
                    .or_insert(Some(start + offset + 1));
            }
        }
    }
    let outlines: Vec<_> = pages.iter().map(|blocks| is_outline_page(blocks)).collect();
    let mut headings = HashMap::new();
    for (index, blocks) in pages.iter().enumerate() {
        if outlines[index]
            || blocks
                .iter()
                .any(|block| matches!(block, ReadingBlock::Contents(_)))
        {
            continue;
        }
        for block in blocks {
            if let ReadingBlock::Heading { text, secondary } = block {
                if *secondary && !predominantly_arabic(text.chars()) {
                    continue;
                }
                headings
                    .entry(heading_key(text))
                    .and_modify(|page| *page = None)
                    .or_insert(Some(index + 1));
            }
        }
    }
    let selected_count = included.iter().filter(|&&keep| keep).count();
    let mut flagged = Vec::new();
    let mut geometry = Vec::new();
    let mut image_pages = Vec::new();
    let mut preview_pages = Vec::new();
    let mut omitted = Vec::new();
    let mut empty = Vec::new();
    let mut mathematical = Vec::new();
    let mut uncertain_pages = Vec::new();
    let mut uncertain_count = 0;
    for (index, blocks) in pages.iter().enumerate() {
        let page = index + 1;
        if !included[index] {
            if options.skipped_images.is_some() {
                image_pages.push(page);
            } else {
                omitted.push(page);
            }
            continue;
        }
        match review_pages.get(index) {
            Some(PdfPageReview::Blank) => continue,
            Some(PdfPageReview::Flagged) => flagged.push(page),
            Some(PdfPageReview::MissingGeometry) => geometry.push(page),
            _ => {}
        }
        if blocks.is_empty() || matches!(blocks.as_slice(), [ReadingBlock::PagePreview { .. }]) {
            empty.push(page);
        }
        if blocks
            .iter()
            .any(|block| matches!(block, ReadingBlock::PagePreview { .. }))
        {
            preview_pages.push(page);
        }
        if blocks.iter().any(|block| matches!(block, ReadingBlock::Paragraph(lines)
            if lines.iter().any(|line| line.contains(['∫', '∑', '√', '∂', '≈', '≤', '≥', '≠']) || (line.contains('=') && line.contains(['×', '÷', '−']))))) {
            mathematical.push(page);
        }
        let uncertain = blocks
            .iter()
            .filter_map(|block| match block {
                ReadingBlock::Contents(entries) => Some(entries),
                _ => None,
            })
            .flatten()
            .filter(|(label, destination)| {
                contents_target(label, destination, &printed_pages, &headings, &pages).1
            })
            .count();
        if uncertain > 0 {
            uncertain_pages.push(page);
            uncertain_count += uncertain;
        }
    }
    let mut continuations = vec![None; pages.len()];
    writeln!(
        writer,
        r#"<!doctype html>
<html lang="{language}"{direction}><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
html {{ color-scheme: light dark }}
body {{ max-width: 44em; margin: auto; padding: 1.25em; line-height: 1.6; font-family: system-ui, sans-serif }}
section {{ border-top: 1px solid GrayText; margin-top: 1.5em }}
p {{ overflow-wrap: anywhere }}
.table-scroll {{ overflow-x: auto }}
figure {{ margin-inline: 0 }}
figure img {{ max-width: 100%; height: auto }}
.page-heading {{ font-size: 1rem; font-weight: 600; margin: 0.8em 0 0.2em }}
.printed-page {{ font-weight: 400 }}
.page-links {{ font-size: 0.875rem; margin: 0 0 1em }}
.page-header {{ display: flex; align-items: baseline; flex-wrap: wrap; gap: 0 1em }}
.page-header .page-links {{ margin: 0 }}
.export-note {{ border: 1px solid currentColor; border-radius: .45rem; padding: .85rem 1.15rem; margin-block: 1.5rem }}
.export-note h2 {{ font-size: 1.2rem; margin-block-start: 0 }}
.export-note summary {{ cursor: pointer }}
.export-page-note {{ font-size: .875em; border-inline-start: 3px solid GrayText; padding-inline-start: .75em }}
.contents {{ list-style: none; padding: 0 }}
.contents li {{ display: flex; justify-content: space-between; gap: 1em }}
.uncertain-page {{ text-decoration: underline dotted; unicode-bidi: isolate }}
.contents-note {{ font-size: 0.875em }}
.contents li > :last-child {{ flex-shrink: 0; unicode-bidi: isolate }}
[role="doc-footnote"] {{ border-block-start: 1px solid GrayText; margin-block: 1.25em; padding-block-start: 0.5em; font-size: 0.9em }}
[role="doc-backlink"] {{ display: inline-flex; align-items: center; justify-content: center; min-inline-size: 24px; min-block-size: 24px; margin-inline-start: 0.25em }}
:is([role="doc-footnote"], [role="doc-noteref"]):target {{ outline: 2px solid Highlight; outline-offset: 0.2em }}
[lang="und-Arab"] {{ line-height: 1.9; font-family: "Noto Naskh Arabic", "Noto Sans Arabic", system-ui, sans-serif }}
[lang="und-Arab"] :is(h1,h2,h3,h4) {{ line-height: 1.5 }}
.page-preview img {{ width: auto; max-height: 36em }}
table {{ border-collapse: collapse }}
th, td {{ border: 1px solid GrayText; padding: 0.35em 0.6em; text-align: start }}
</style></head><body><main><h1 dir="auto">{title}</h1>
<aside class="export-note" role="doc-notice" aria-label="Reading Copy Information" translate="no"{english}><h2 id="reading-copy-information">Reading Copy Information</h2>
<p>Generated by Papercut</p>"#
    )?;
    if partial || !flagged.is_empty() || !geometry.is_empty() || !empty.is_empty() {
        writeln!(
            writer,
            "<p>This reading copy may contain errors or missing content.</p>"
        )?;
    }
    writeln!(
        writer,
        "<ul><li>Pages selected for conversion: {selected_count} of {}</li>",
        pages.len()
    )?;
    for (label, list) in [
        ("Pages to review", &flagged),
        ("Pages with unavailable layout details", &geometry),
        ("Pages included as images", &image_pages),
        ("Pages with source previews", &preview_pages),
        ("Pages omitted", &omitted),
        ("Pages with no recognized text", &empty),
        ("Pages with mathematical notation to check", &mathematical),
    ] {
        if !list.is_empty() {
            writeln!(writer, "<li>{label}: {}</li>", list.len())?;
        }
    }
    if uncertain_count > 0 {
        writeln!(
            writer,
            "<li>Unverified contents entries: {uncertain_count}</li>"
        )?;
    }
    writeln!(writer, "</ul>")?;
    if options
        .skipped_images
        .as_ref()
        .is_some_and(|images| !images.is_empty())
    {
        writeln!(writer, "<p>Unselected pages are included as images. Their text cannot be searched, translated or read aloud.</p>")?;
    }
    if !mathematical.is_empty() {
        writeln!(
            writer,
            "<p>Mathematical notation may contain recognition errors.</p>"
        )?;
    }
    if uncertain_count > 0 {
        writeln!(writer, "<p>Dotted page numbers could not be verified.</p>")?;
    }
    writeln!(
        writer,
        r##"<p><a href="original.pdf" data-papercut-pdf-link="{source_id}:1">Open Source PDF</a> · <a href="#reading-copy-start">Start Reading</a></p>"##
    )?;
    if [
        &flagged,
        &geometry,
        &image_pages,
        &preview_pages,
        &omitted,
        &empty,
        &mathematical,
        &uncertain_pages,
    ]
    .iter()
    .any(|list| !list.is_empty())
    {
        writeln!(writer, "<details><summary>View Page Details</summary><ul>")?;
        for (label, list) in [
            ("Pages to review", &flagged),
            ("Pages with unavailable layout details", &geometry),
            ("Pages included as images", &image_pages),
            ("Pages with source previews", &preview_pages),
            ("Pages omitted", &omitted),
            ("No text recognized", &empty),
            ("Mathematical notation to check", &mathematical),
            ("Unverified contents entries", &uncertain_pages),
        ] {
            page_list(writer, label, list, source_id)?;
        }
        writeln!(writer, "</ul></details>")?;
    }
    writeln!(writer, "</aside>")?;
    let contents_pages: Vec<_> = pages
        .iter()
        .enumerate()
        .filter(|(index, blocks)| {
            included[*index]
                && blocks
                    .iter()
                    .any(|block| matches!(block, ReadingBlock::Contents(_)))
        })
        .map(|(index, _)| index + 1)
        .collect();
    let native_outline: Vec<_> = options
        .navigation
        .outline
        .iter()
        .take(2000)
        .filter(|entry| {
            (1..=pages.len()).contains(&entry.page)
                && (included[entry.page - 1] || options.skipped_images.is_some())
                && !entry.title.trim().is_empty()
                && entry.title.chars().count() <= 500
                && entry.depth <= 12
        })
        .collect();
    if !contents_pages.is_empty()
        || outlines
            .iter()
            .zip(&included)
            .any(|(&outline, &keep)| outline && keep)
        || !native_outline.is_empty()
    {
        writeln!(
            writer,
            "<nav{english} aria-label=\"Reading copy navigation\"><ul>"
        )?;
        for page in contents_pages {
            writeln!(
                writer,
                r##"<li><a href="#page-{page}">Contents (PDF Page {page})</a></li>"##
            )?;
        }
        for (index, &outline) in outlines.iter().enumerate() {
            if outline && included[index] {
                let page = index + 1;
                writeln!(
                    writer,
                    r##"<li><a href="#page-{page}">Outline (PDF Page {page})</a></li>"##
                )?;
            }
        }
        if !native_outline.is_empty() {
            writeln!(writer, "<li>PDF Bookmarks<ul>")?;
            let mut depth = 0;
            for (index, entry) in native_outline.iter().enumerate() {
                let next_depth = if index == 0 {
                    0
                } else {
                    entry.depth.min(depth + 1)
                };
                if index > 0 {
                    if next_depth > depth {
                        write!(writer, "<ul>")?;
                    } else {
                        write!(writer, "</li>")?;
                        for _ in next_depth..depth {
                            write!(writer, "</ul></li>")?;
                        }
                    }
                }
                depth = next_depth;
                let title = escape_html_text(&entry.title);
                let page = entry.page;
                write!(
                    writer,
                    r##"<li><a href="#page-{page}" dir="auto">{title}</a>"##
                )?;
            }
            write!(writer, "</li>")?;
            for _ in 0..depth {
                write!(writer, "</ul></li>")?;
            }
            writeln!(writer, "</ul></li>")?;
        }
        writeln!(writer, "</ul></nav>")?;
    }
    writeln!(writer, r#"<span id="reading-copy-start"></span>"#)?;
    for (index, blocks) in pages.iter().enumerate() {
        let page = index + 1;
        if !included[index] && options.skipped_images.is_none() {
            if index == 0 || included[index - 1] {
                let end = index + included[index..].iter().take_while(|&&keep| !keep).count();
                for omitted_page in page..=end {
                    writeln!(writer, r#"<span id="page-{omitted_page}"></span>"#)?;
                }
                let label = if page == end {
                    format!("PDF page {page} omitted from reading copy.")
                } else {
                    format!("PDF pages {page}–{end} omitted from reading copy.")
                };
                writeln!(
                    writer,
                    r#"<p class="export-page-note"{english}>{label}</p>"#
                )?;
            }
            continue;
        }
        if included[index] && review_pages.get(index) == Some(&PdfPageReview::Blank) {
            writeln!(writer, r#"<span id="page-{page}"></span>"#)?;
            continue;
        }
        let continuation_on_this_page = continuations[index];
        if options.continuous {
            if continuation_on_this_page.is_none() {
                writeln!(writer, r#"<span id="page-{page}"></span>"#)?;
                if options.show_source_page_links {
                    write_source_page_link(writer, source_id, page, english)?;
                }
            }
        } else {
            let printed_label = if valid_labels {
                native_labels
                    .get(index)
                    .filter(|label| !label.trim().is_empty())
                    .cloned()
            } else {
                labels
                    .get(index)
                    .copied()
                    .flatten()
                    .map(|number| number.to_string())
            };
            let printed = printed_label.map_or(String::new(), |label| {
                format!(
                    r#" <span class="printed-page">· Printed Page {}</span>"#,
                    escape_html_text(&label)
                )
            });
            writeln!(
                writer,
                r#"<section id="page-{page}"><div class="page-header"><h2 class="page-heading"{english}>PDF Page {page}{printed}</h2>"#
            )?;
            if options.show_source_page_links {
                write_source_page_link(writer, source_id, page, english)?;
            }
        }
        if !options.continuous {
            writeln!(writer, "</div>")?;
        }
        if !included[index] {
            let jpeg = &options.skipped_images.as_ref().expect("validated images")[&page];
            writeln!(
                writer,
                r#"<figure class="preserved-page" id="page-{page}-image">"#
            )?;
            write_source_image(
                writer,
                source_id,
                page,
                jpeg,
                "Image of PDF page",
                options.show_source_page_links,
                None,
            )?;
            writeln!(
                writer,
                r#"<figcaption class="export-page-note"{english}>PDF page {page} included as an image.</figcaption></figure>"#
            )?;
            if !options.continuous {
                writeln!(writer, "</section>")?;
            }
            continue;
        }
        if blocks.is_empty() {
            writeln!(
                writer,
                r#"<p class="export-page-note"{english}>No text recognized on PDF page {page}.</p>"#
            )?;
        }
        let art_page = blocks
            .iter()
            .any(|block| matches!(block, ReadingBlock::PagePreview { art: true, .. }));
        let mut art_text_open = false;
        for (block_index, block) in blocks.iter().enumerate() {
            if continuation_on_this_page == Some(block_index) {
                continue;
            }
            let ordinal = block_index + 1;
            let id = format!("page-{page}-block-{ordinal}");
            if art_page && !art_text_open && !matches!(block, ReadingBlock::PagePreview { .. }) {
                writeln!(
                    writer,
                    "<details><summary{english}>Recognized Text</summary>"
                )?;
                art_text_open = true;
            }
            match block {
                ReadingBlock::Paragraph(lines) => {
                    let mut segments = Vec::new();
                    let mut current_page = index;
                    let mut current_block = block_index;
                    let mut current_lines = lines;
                    let mut separator = "";
                    loop {
                        let (mut text, mut runs) = join_styled_lines(
                            current_lines,
                            &compounds,
                            styles.get(current_page).unwrap_or(&empty_styles),
                        );
                        let next = if !art_page
                            && included.get(current_page + 1) == Some(&true)
                            && pages[current_page][current_block + 1..]
                                .iter()
                                .all(bottom_furniture)
                        {
                            pages.get(current_page + 1).and_then(|next_blocks| {
                                let first = repeated_top_heading(&pages[current_page], next_blocks)
                                    as usize;
                                let ReadingBlock::Paragraph(next_lines) = next_blocks.get(first)?
                                else {
                                    return None;
                                };
                                let at_edges = seam_edges
                                    .get(current_page)
                                    .zip(seam_edges.get(current_page + 1))
                                    .is_some_and(|(left, right)| {
                                        current_lines
                                            .last()
                                            .is_some_and(|line| left.bottom.contains(line.trim()))
                                            && next_lines
                                                .first()
                                                .is_some_and(|line| right.top.contains(line.trim()))
                                    });
                                let (next_text, _) =
                                    join_styled_lines(next_lines, &compounds, &empty_styles);
                                // A superscript reference can follow a sentence-ending period.
                                let previous = runs
                                    .last()
                                    .filter(|run| {
                                        run.end == text.len() && run.flags & STYLE_SUPERSCRIPT != 0
                                    })
                                    .map_or(text.as_str(), |run| &text[..run.start]);
                                reading_continues(previous, &next_text, at_edges)
                                    .then_some((first, next_lines, next_text))
                            })
                        } else {
                            None
                        };
                        let next_separator = next.as_ref().map(|(_, _, next_text)| {
                            let separator = line_separator(&mut text, next_text, &compounds);
                            clip_runs(&mut runs, text.len());
                            separator
                        });
                        segments.push((current_page, current_block, separator, text, runs));
                        let Some((first, next_lines, _)) = next else {
                            break;
                        };
                        current_page += 1;
                        current_block = first;
                        current_lines = next_lines;
                        continuations[current_page] = Some(first);
                        separator = next_separator.unwrap_or(" ");
                    }
                    let attributes = text_attributes(
                        segments.iter().flat_map(|(_, _, _, text, _)| text.chars()),
                    );
                    write!(writer, r#"<p id="{id}" {attributes}>"#)?;
                    for (segment_page, segment_block, separator, text, runs) in &segments {
                        let source_page = segment_page + 1;
                        if *segment_page != index {
                            write!(writer, "{separator}")?;
                            if options.continuous {
                                write!(writer, r#"<span id="page-{source_page}"></span>"#)?;
                            }
                            write!(
                                writer,
                                r#"<span id="page-{source_page}-block-{}" {}>"#,
                                segment_block + 1,
                                text_attributes(text.chars())
                            )?;
                        }
                        write_styled(writer, text, runs, source_page, segment_block + 1, &notes)?;
                        if *segment_page != index {
                            write!(writer, "</span>")?;
                        }
                    }
                    writeln!(writer, "</p>")?;
                    if options.continuous && options.show_source_page_links {
                        for (segment_page, _, _, _, _) in segments.iter().skip(1) {
                            write_source_page_link(writer, source_id, segment_page + 1, english)?;
                        }
                    }
                }
                ReadingBlock::Heading { text, secondary } => {
                    let tag = match (options.continuous, *secondary) {
                        (true, false) => "h2",
                        (true, true) | (false, false) => "h3",
                        (false, true) => "h4",
                    };
                    write!(
                        writer,
                        r#"<{tag} id="{id}" {}>"#,
                        text_attributes(text.chars())
                    )?;
                    write_outline_link(writer, text, outlines[index], &headings)?;
                    writeln!(writer, "</{tag}>")?;
                }
                ReadingBlock::Figure {
                    caption,
                    jpeg,
                    page_width_percent,
                } => {
                    write!(writer, r#"<figure id="{id}">"#)?;
                    write_source_image(
                        writer,
                        source_id,
                        page,
                        jpeg,
                        "Figure from PDF page",
                        options.show_source_page_links,
                        *page_width_percent,
                    )?;
                    if !caption.is_empty() {
                        write!(
                            writer,
                            r#"<figcaption {}>{}</figcaption>"#,
                            text_attributes(caption.chars()),
                            escape_html_text(caption)
                        )?;
                    }
                    writeln!(writer, "</figure>")?;
                }
                ReadingBlock::List(items) => {
                    writeln!(
                        writer,
                        r#"<ul id="{id}" {}>"#,
                        text_attributes(items.iter().flat_map(|item| item.chars()))
                    )?;
                    for item in items {
                        write!(writer, "<li>")?;
                        write_outline_link(writer, item, outlines[index], &headings)?;
                        writeln!(writer, "</li>")?;
                    }
                    writeln!(writer, "</ul>")?;
                }
                ReadingBlock::Contents(entries) => {
                    let attributes =
                        text_attributes(entries.iter().flat_map(|(label, _)| label.chars()));
                    writeln!(writer, r#"<ul class="contents" id="{id}" {attributes}>"#)?;
                    for (label, destination) in entries {
                        let (target, check_number) =
                            contents_target(label, destination, &printed_pages, &headings, &pages);
                        let label = escape_html_text(label);
                        if let Some(target) = target {
                            write!(writer, r##"<li><a href="#page-{target}">{label}</a>"##)?;
                        } else {
                            write!(writer, "<li><span>{label}</span>")?;
                        }
                        match destination {
                            ContentsPage::Number(number) if !check_number => {
                                writeln!(writer, "<span>{number}</span></li>")?
                            }
                            ContentsPage::Number(number) => writeln!(
                                writer,
                                r#"<span class="uncertain-page" title="Unverified page number">{number}</span></li>"#
                            )?,
                            ContentsPage::Uncertain(token) => writeln!(
                                writer,
                                r#"<span class="uncertain-page" title="Unverified page number">{}</span></li>"#,
                                escape_html_text(token)
                            )?,
                        }
                    }
                    writeln!(writer, "</ul>")?;
                }
                ReadingBlock::PagePreview { jpeg, .. } => {
                    write!(writer, r#"<figure class="page-preview" id="{id}">"#)?;
                    write_source_image(
                        writer,
                        source_id,
                        page,
                        jpeg,
                        "Image of PDF page",
                        options.show_source_page_links,
                        None,
                    )?;
                    writeln!(writer, "</figure>")?;
                }
                ReadingBlock::Footnote { text, number } => {
                    write!(
                        writer,
                        r#"<aside id="{id}" role="doc-footnote" {}>{}"#,
                        text_attributes(text.chars()),
                        escape_html_text(text)
                    )?;
                    if let Some(references) = backlinks.get(&(page, ordinal)) {
                        for (index, reference) in references.iter().enumerate() {
                            let label = if references.len() == 1 {
                                format!("Back to Reference for Note {number}")
                            } else {
                                format!("Back to Reference {} for Note {number}", index + 1)
                            };
                            let ordinal = if references.len() == 1 {
                                String::new()
                            } else {
                                format!("<sup>{}</sup>", index + 1)
                            };
                            write!(
                                writer,
                                r##" <a href="#{reference}" role="doc-backlink" aria-label="{label}" title="{label}"{english}>↩{ordinal}</a>"##
                            )?;
                        }
                    }
                    writeln!(writer, "</aside>")?;
                }
                ReadingBlock::Table { rows, headers } => write_table(writer, &id, rows, *headers)?,
            }
        }
        if art_text_open {
            writeln!(writer, "</details>")?;
        }
        if !options.continuous {
            writeln!(writer, "</section>")?;
        }
    }
    writeln!(writer, "</main></body></html>")
}

fn write_source_image(
    writer: &mut impl Write,
    source_id: &str,
    page: usize,
    jpeg: &str,
    alt: &str,
    link: bool,
    page_width_percent: Option<u8>,
) -> std::io::Result<()> {
    if link {
        write!(
            writer,
            r#"<a href="original.pdf#page={page}" data-papercut-pdf-link="{source_id}:{page}" aria-label="Open Source Page {page}">"#
        )?;
    }
    let size = page_width_percent
        .map(|percent| format!(r#" style="width:{percent}%""#))
        .unwrap_or_default();
    write!(
        writer,
        r#"<img src="data:image/jpeg;base64,{}" alt="{alt} {page}"{size}>"#,
        escape_html_text(jpeg)
    )?;
    if link {
        write!(writer, "</a>")?;
    }
    Ok(())
}

fn write_source_page_link(
    writer: &mut impl Write,
    source_id: &str,
    page: usize,
    english: &str,
) -> std::io::Result<()> {
    writeln!(
        writer,
        r#"<p class="page-links"{english}><a href="original.pdf#page={page}" data-papercut-pdf-link="{source_id}:{page}">Open Source Page {page}</a></p>"#
    )
}

fn text_attributes(text: impl Iterator<Item = char>) -> &'static str {
    if predominantly_arabic(text) {
        r#"dir="rtl" lang="und-Arab""#
    } else {
        r#"dir="auto""#
    }
}

#[derive(Default)]
struct NoteIndex {
    blocks: HashMap<u16, Vec<(usize, usize)>>,
    native: HashMap<(usize, u16), Option<usize>>,
    excluded: HashSet<usize>,
}

fn note_target(number: u16, page: usize, notes: &NoteIndex) -> Option<(usize, usize)> {
    let result = resolve_note_target(number, page, notes)?;
    (!notes.excluded.contains(&result.0)).then_some(result)
}

fn resolve_note_target(number: u16, page: usize, notes: &NoteIndex) -> Option<(usize, usize)> {
    let candidates = notes.blocks.get(&number)?;
    if let Some(target_page) = notes.native.get(&(page, number)) {
        let target_page = (*target_page)?;
        let mut matches = candidates.iter().filter(|(page, _)| *page == target_page);
        let target = matches.next()?;
        return matches.next().is_none().then_some(*target);
    }
    let mut local = candidates
        .iter()
        .filter(|(candidate, _)| *candidate == page);
    match (local.next(), local.next()) {
        (Some(target), None) => Some(*target),
        (Some(_), Some(_)) => None,
        (None, _) => {
            let mut adjacent = candidates
                .iter()
                .filter(|(candidate, _)| page.checked_add(1) == Some(*candidate));
            match (adjacent.next(), adjacent.next(), candidates.as_slice()) {
                (Some(target), None, _) | (None, None, [target]) => Some(*target),
                _ => None,
            }
        }
    }
}

type NoteReferences = Vec<((usize, usize), String)>;

fn write_note_reference(
    writer: &mut impl Write,
    value: &str,
    target: (usize, usize),
    page: usize,
    block: usize,
    references: &mut NoteReferences,
) -> std::io::Result<()> {
    let id = format!("page-{page}-block-{block}-ref-{}", references.len() + 1);
    let (note_page, note_block) = target;
    write!(
        writer,
        r##"<a id="{id}" href="#page-{note_page}-block-{note_block}" role="doc-noteref">{}</a>"##,
        escape_html_text(value)
    )?;
    references.push((target, id));
    Ok(())
}

fn write_styled(
    writer: &mut impl Write,
    text: &str,
    runs: &[TextStyleRun],
    page: usize,
    block: usize,
    notes: &NoteIndex,
) -> std::io::Result<NoteReferences> {
    let mut references = Vec::new();
    let mut offset = 0;
    for run in runs {
        write_references(
            writer,
            &text[offset..run.start],
            page,
            block,
            notes,
            &mut references,
        )?;
        let value = &text[run.start..run.end];
        if run.flags & STYLE_BOLD != 0 {
            write!(writer, "<strong>")?;
        }
        if run.flags & STYLE_ITALIC != 0 {
            write!(writer, "<em>")?;
        }
        if run.flags & STYLE_SUPERSCRIPT != 0 {
            write!(writer, "<sup>")?;
        }
        let target = (run.flags & STYLE_SUPERSCRIPT != 0)
            .then(|| page_number(value.trim()).and_then(|n| u16::try_from(n).ok()))
            .flatten()
            .and_then(|number| note_target(number, page, notes));
        if let Some(target) = target {
            write_note_reference(writer, value, target, page, block, &mut references)?;
        } else {
            write_references(writer, value, page, block, notes, &mut references)?;
        }
        if run.flags & STYLE_SUPERSCRIPT != 0 {
            write!(writer, "</sup>")?;
        }
        if run.flags & STYLE_ITALIC != 0 {
            write!(writer, "</em>")?;
        }
        if run.flags & STYLE_BOLD != 0 {
            write!(writer, "</strong>")?;
        }
        offset = run.end;
    }
    write_references(writer, &text[offset..], page, block, notes, &mut references)?;
    Ok(references)
}

fn write_references(
    writer: &mut impl Write,
    mut text: &str,
    page: usize,
    block: usize,
    notes: &NoteIndex,
    references: &mut NoteReferences,
) -> std::io::Result<()> {
    while let Some((prefix, tail)) = text.split_once('[') {
        write!(writer, "{}", escape_html_text(prefix))?;
        if let Some((label, target, rest)) = tail.split_once(']').and_then(|(label, rest)| {
            if label.chars().any(char::is_whitespace) {
                return None;
            }
            let number = u16::try_from(page_number(label)?).ok()?;
            let target = note_target(number, page, notes)?;
            Some((label, target, rest))
        }) {
            let marker = &text[prefix.len()..prefix.len() + label.len() + 2];
            write_note_reference(writer, marker, target, page, block, references)?;
            text = rest;
        } else {
            write!(writer, "[")?;
            text = tail;
        }
    }
    write!(writer, "{}", escape_html_text(text))
}

fn repeated_top_heading(previous: &[ReadingBlock], next: &[ReadingBlock]) -> bool {
    matches!((previous.first(), next.first()),
        (Some(ReadingBlock::Heading { text: first, .. }), Some(ReadingBlock::Heading { text: second, .. }))
        if first == second)
}

fn bottom_furniture(block: &ReadingBlock) -> bool {
    match block {
        ReadingBlock::Footnote { .. } => true,
        ReadingBlock::Paragraph(lines) => {
            matches!(lines.as_slice(), [line] if page_number(line).is_some())
        }
        _ => false,
    }
}

fn mark_cross_page_notes(pages: &mut [Vec<ReadingBlock>]) {
    for page in 1..pages.len() {
        let (previous, remaining) = pages.split_at_mut(page);
        let previous = &previous[page - 1];
        let blocks = &mut remaining[0];
        for block in blocks.iter_mut().rev().take(3) {
            let ReadingBlock::Paragraph(lines) = block else {
                continue;
            };
            let [text] = lines.as_slice() else { continue };
            let Some((label, body)) = text
                .strip_prefix('[')
                .and_then(|value| value.split_once(']'))
            else {
                continue;
            };
            if !(1..=3).contains(&label.len())
                || !label.bytes().all(|c| c.is_ascii_digit())
                || !body.starts_with(char::is_whitespace)
                || body.split_whitespace().count() < 3
            {
                continue;
            }
            let reference = &text[..label.len() + 2];
            if previous.iter().any(|block| match block {
                ReadingBlock::Paragraph(lines) => lines
                    .iter()
                    .any(|line| !line.starts_with(reference) && line.contains(reference)),
                _ => false,
            }) {
                *block = ReadingBlock::Footnote {
                    number: label.parse().expect("at most three ASCII digits"),
                    text: text.clone(),
                };
            }
        }
    }
}

/// Outline pages are short, dense lists of headings or bullets, with very
/// little continuous prose. Ordinary section headings remain document content.
fn is_outline_page(blocks: &[ReadingBlock]) -> bool {
    let mut headings = 0;
    let mut numbered = 0;
    let mut items = 0;
    let mut prose = 0;
    for block in blocks {
        match block {
            ReadingBlock::Heading { text, .. } => {
                headings += 1;
                if heading_label_tail(text).is_some() {
                    numbered += 1;
                }
            }
            ReadingBlock::List(entries) => items += entries.len(),
            ReadingBlock::Paragraph(lines) => {
                prose += lines
                    .iter()
                    .map(|line| line.split_whitespace().count())
                    .sum::<usize>()
            }
            _ => {}
        }
    }
    prose <= 50 && ((headings >= 2 && items >= 5) || (headings >= 5 && numbered >= 3))
}

fn write_outline_link(
    writer: &mut impl Write,
    text: &str,
    outline: bool,
    headings: &HashMap<String, Option<usize>>,
) -> std::io::Result<()> {
    if outline {
        if let Some(Some(page)) = headings.get(&heading_key(text)) {
            return write!(
                writer,
                r##"<a href="#page-{page}">{}</a>"##,
                escape_html_text(text)
            );
        }
    }
    write!(writer, "{}", escape_html_text(text))
}

/// A unique, exact chapter title supplies a destination when its printed
/// page number is absent. Ignore Roman chapter prefixes and punctuation.
fn heading_key(text: &str) -> String {
    let text = text.trim();
    let text = heading_label_tail(text)
        .or_else(|| {
            let (prefix, rest) = text.split_once(char::is_whitespace)?;
            // Printed chapter numbers may omit their period. Only recognize
            // unpunctuated Roman numerals in uppercase display headings.
            let letters = rest.chars().filter(|ch| ch.is_alphabetic());
            (prefix.chars().all(|ch| "IVXLCDM".contains(ch))
                && letters.clone().count() >= 4
                && letters.clone().all(|ch| ch.is_uppercase()))
            .then_some(rest.trim())
        })
        .unwrap_or(text);
    text.split_whitespace()
        .map(|word| {
            word.chars()
                .filter(|ch| ch.is_alphanumeric() && *ch != 'ـ')
                .map(|ch| match ch {
                    'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
                    'ى' | 'ی' => 'ي',
                    _ => ch,
                })
                .flat_map(char::to_lowercase)
                .collect::<String>()
        })
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Small Arabic digits sometimes resemble unrelated glyphs even across OCR
/// crops. A numeric destination also needs corroborating title text.
fn arabic_title_on_page(title: &str, blocks: &[ReadingBlock]) -> bool {
    if blocks
        .iter()
        .any(|block| matches!(block, ReadingBlock::Contents(_)))
    {
        return false;
    }
    let title = heading_key(title);
    let words: HashSet<_> = title
        .split_whitespace()
        .filter(|word| word.chars().count() >= 4 && predominantly_arabic(word.chars()))
        .collect();
    if words.len() < 3 {
        return false;
    }
    blocks.iter().any(|block| {
        let text = match block {
            ReadingBlock::Heading { text, .. } => heading_key(text),
            ReadingBlock::Paragraph(lines) => heading_key(&lines.join(" ")),
            _ => return false,
        };
        let tokens: HashSet<_> = text.split_whitespace().collect();
        let matches = words.iter().filter(|word| tokens.contains(**word)).count();
        matches >= 3 && matches * 4 >= words.len() * 3
    })
}

fn line_separator(text: &mut String, next: &str, compounds: &HashSet<String>) -> &'static str {
    match visual_line_join(text, next, compounds) {
        LineJoin::Space => " ",
        LineJoin::RemoveHyphen => {
            text.pop();
            ""
        }
        LineJoin::Joined => {
            if text.ends_with('\u{ad}') {
                text.pop();
            }
            ""
        }
    }
}

#[cfg(test)]
fn join_lines(lines: &[String], compounds: &HashSet<String>) -> String {
    join_styled_lines(lines, compounds, &ReadingStyles::new()).0
}

fn clip_runs(runs: &mut Vec<TextStyleRun>, length: usize) {
    runs.retain_mut(|run| {
        run.end = run.end.min(length);
        run.start < run.end
    });
}

fn join_styled_lines(
    lines: &[String],
    compounds: &HashSet<String>,
    styles: &ReadingStyles,
) -> (String, Vec<TextStyleRun>) {
    let mut text = String::new();
    let mut runs = Vec::new();
    for line in lines
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
    {
        if !text.is_empty() {
            let separator = line_separator(&mut text, line, compounds);
            clip_runs(&mut runs, text.len());
            text.push_str(separator);
        }
        let offset = text.len();
        if let Some(known) = styles.get(line) {
            runs.extend(known.iter().cloned().map(|mut run| {
                run.start += offset;
                run.end += offset;
                run
            }));
        }
        text.push_str(line);
    }
    (text, runs)
}

fn write_table(
    writer: &mut impl Write,
    id: &str,
    rows: &[Vec<Option<String>>],
    headers: usize,
) -> std::io::Result<()> {
    let spans =
        if headers == 2 && rows.len() > 2 && rows.iter().all(|row| row.len() == rows[0].len()) {
            two_tier_headers(&rows[0], &rows[1])
        } else {
            None
        };
    writeln!(
        writer,
        r#"<div class="table-scroll"><table id="{id}" dir="auto">"#
    )?;
    for (index, cells) in rows.into_iter().enumerate() {
        if index == 0 && headers > 0 {
            writeln!(writer, "<thead>")?;
        }
        if index == headers {
            if headers > 0 {
                writeln!(writer, "</thead>")?;
            }
            writeln!(writer, "<tbody>")?;
        }
        writeln!(writer, "<tr>")?;
        for (column, cell) in cells.into_iter().enumerate() {
            let text = escape_html_text(cell.as_deref().unwrap_or(""));
            let (rowspan, colspan) = spans.as_ref().map_or((1, 1), |values| values[column]);
            if index == 0 && colspan == 0 || index == 1 && rowspan == 2 {
                continue;
            }
            if index == 0 && rowspan == 2 {
                writeln!(writer, r#"<th scope="col" rowspan="2">{text}</th>"#)?;
            } else if index == 0 && colspan > 1 {
                writeln!(
                    writer,
                    r#"<th scope="colgroup" colspan="{colspan}">{text}</th>"#
                )?;
            } else if index < headers {
                writeln!(writer, r#"<th scope="col">{text}</th>"#)?;
            } else {
                writeln!(writer, "<td>{text}</td>")?;
            }
        }
        writeln!(writer, "</tr>")?;
    }
    writeln!(writer, "</tbody></table></div>")
}

fn two_tier_headers(
    top: &[Option<String>],
    lower: &[Option<String>],
) -> Option<Vec<(usize, usize)>> {
    if top.len() != lower.len() {
        return None;
    }
    let mut spans = vec![(1, 1); top.len()];
    let mut group: Option<usize> = None;
    for (i, (above, below)) in top.iter().zip(lower).enumerate() {
        match (above, below) {
            (Some(_), Some(_)) => group = Some(i),
            (Some(_), None) => {
                spans[i].0 = 2;
                group = None;
            }
            (None, Some(_)) => {
                spans[group?].1 += 1;
                spans[i].1 = 0;
            }
            (None, None) => return None,
        }
    }
    Some(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn rebuilds_wrapped_words_and_preserves_observed_compounds() {
        let mut compounds = HashSet::new();
        collect_compounds("A well-known example", &mut compounds);
        let lines = ["A docu-", "ment has a well-", "known title."].map(str::to_owned);
        assert_eq!(
            join_lines(&lines, &compounds),
            "A document has a well-known title."
        );
        let mut text = "A docu-".to_owned();
        assert_eq!(line_separator(&mut text, "ment", &compounds), "");
        assert_eq!(text, "A docu");
    }

    #[test]
    fn removes_repeated_edge_furniture_and_keeps_sequential_print_labels() {
        let mut pages = (10..13)
            .map(|number| {
                vec![
                    ReadingBlock::Paragraph(vec![
                        "Long Running Header Listing Multiple Authors And Contributors To The Volume".into(),
                        "Body text remains.".into(),
                    ]),
                    ReadingBlock::Paragraph(vec![number.to_string()]),
                ]
            })
            .collect::<Vec<_>>();
        let edges = (10..13)
            .map(|number| {
                vec![
                    "Long Running Header Listing Multiple Authors And Contributors To The Volume"
                        .into(),
                    number.to_string(),
                ]
            })
            .collect::<Vec<_>>();
        let labels = remove_running_furniture(&mut pages, &edges);
        assert_eq!(labels, vec![Some(10), Some(11), Some(12)]);
        assert!(pages
            .iter()
            .all(|page| page == &[ReadingBlock::Paragraph(vec!["Body text remains.".into()])]));
    }

    #[test]
    fn rejects_conflicting_print_number_runs_inside_a_stable_sequence() {
        let numbers = [1, 2, 3, 4, 20, 21, 7, 8, 9, 10, 1, 2];
        let edges: Vec<_> = numbers
            .iter()
            .map(|number| vec![number.to_string()])
            .collect();
        let mut pages: Vec<_> = edges
            .iter()
            .map(|lines| vec![ReadingBlock::Paragraph(lines.clone())])
            .collect();
        let labels = remove_running_furniture(&mut pages, &edges);
        assert_eq!(&labels[4..6], &[None, None]);
        assert_eq!(&labels[6..10], &[Some(7), Some(8), Some(9), Some(10)]);
        assert_eq!(&labels[10..], &[Some(1), Some(2)]);
        assert_eq!(pages[4], vec![ReadingBlock::Paragraph(vec!["20".into()])]);
    }

    #[test]
    fn arabic_numbers_and_direction_preserve_verified_destinations() {
        let mut pages = vec![
            vec![ReadingBlock::Contents(vec![
                (
                    "تاريخ العلوم العربية الحديثة".into(),
                    ContentsPage::Number(12),
                ),
                ("النتائج النهائية للدراسة".into(), ContentsPage::Number(13)),
                (
                    "عنوان غير مؤكد".into(),
                    ContentsPage::Uncertain("YV".into()),
                ),
            ])],
            vec![ReadingBlock::Paragraph(vec![
                "PDF تاريخ العلوم العربية الحديثة.".into(),
                "٩".into(),
                "١٢".into(),
            ])],
            vec![ReadingBlock::Paragraph(vec![
                "وهذا نص عربي آخر.".into(),
                "۱۳".into(),
            ])],
        ];
        let labels = remove_running_furniture(
            &mut pages,
            &[vec![], vec!["٩".into(), "١٢".into()], vec!["۱۳".into()]],
        );
        assert!(
            matches!(&pages[1][0], ReadingBlock::Paragraph(lines) if lines.last().is_some_and(|line| line == "٩"))
        );
        assert_eq!(labels, vec![None, Some(12), Some(13)]);
        let mut html = Vec::new();
        write_html(
            &mut html,
            "كتاب",
            "source",
            false,
            pages,
            &labels,
            &[],
            &[],
            &[],
            ReadingCopyOptions::default(),
        )
        .unwrap();
        let html = String::from_utf8(html).unwrap();
        assert!(html.contains(r#"<html lang="und-Arab" dir="rtl">"#));
        assert!(
            html.contains(r#"<p id="page-2-block-1" dir="rtl" lang="und-Arab">PDF تاريخ العلوم"#)
        );
        assert!(html.contains(r##"<a href="#page-2">تاريخ العلوم العربية الحديثة</a>"##));
        assert!(
            html.contains(r#"<span>النتائج النهائية للدراسة</span><span class="uncertain-page""#)
        );
        assert!(html.contains(r#"<span>عنوان غير مؤكد</span><span class="uncertain-page""#));
        assert!(html.contains(r#"<h2 class="page-heading" lang="en" dir="ltr">PDF Page 2"#));
        assert!(!html.contains("١٢</p>"));
        assert_eq!(page_number("١ ۲٣"), Some(123));
        assert_eq!(page_number("١٢Y"), None);
        assert_eq!(page_number("٥٠٠٠٠٠٠٠٠٠"), None);
        let legacy: ReadingBlock =
            serde_json::from_str(r#"{"kind":"contents","value":[["Title",12]]}"#).unwrap();
        assert_eq!(
            legacy,
            ReadingBlock::Contents(vec![("Title".into(), ContentsPage::Number(12))])
        );
    }

    #[test]
    fn links_contents_only_with_unambiguous_page_or_heading_evidence() {
        let mut html = Vec::new();
        let pages = vec![
            vec![ReadingBlock::Contents(vec![
                ("First".into(), ContentsPage::Number(11)),
                ("Ambiguous".into(), ContentsPage::Number(20)),
                ("Unknown".into(), ContentsPage::Number(50)),
                ("II. A Chapter Title".into(), ContentsPage::Number(80)),
            ])],
            vec![ReadingBlock::Heading {
                text: "A Chapter Title".into(),
                secondary: false,
            }],
            vec![],
            vec![],
            vec![],
            vec![],
        ];
        write_html(
            &mut html,
            "Manual",
            "source",
            false,
            pages,
            &[None, Some(10), None, Some(12), Some(20), Some(20)],
            &[],
            &[],
            &[],
            ReadingCopyOptions::default(),
        )
        .unwrap();
        let html = String::from_utf8(html).unwrap();
        assert!(html.contains(r##"<a href="#page-3">First</a>"##));
        assert!(html.contains(r#"<h2 class="page-heading">PDF Page 2 <span class="printed-page">· Printed Page 10</span></h2>"#));
        assert!(!html.contains("class=\"page-links\""));
        assert!(html.contains(r#"<span>Ambiguous</span><span class="uncertain-page" title="Unverified page number">20</span>"#));
        assert!(html.contains(r#"<span>Unknown</span><span class="uncertain-page" title="Unverified page number">50</span>"#));
        assert!(html.contains(r##"<a href="#page-2">II. A Chapter Title</a>"##));
    }

    #[test]
    fn selection_preserves_page_anchors_without_joining_or_linking_omitted_text() {
        let pages = vec![
            vec![ReadingBlock::Paragraph(vec![
                "The work [1] continued".into()
            ])],
            vec![
                ReadingBlock::Paragraph(vec!["نص عربي ".repeat(30)]),
                ReadingBlock::Footnote {
                    number: 1,
                    text: "Excluded note.".into(),
                },
            ],
            vec![ReadingBlock::Paragraph(vec!["after the interval.".into()])],
        ];
        let mut image = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut image)
            .encode_image(&image::RgbImage::new(16, 16))
            .unwrap();
        for continuous in [false, true] {
            for include_images in [false, true] {
                let options = ReadingCopyOptions {
                    continuous,
                    navigation: PdfNavigation {
                        outline: vec![OutlineEntry {
                            title: "Skipped chapter".into(),
                            page: 2,
                            depth: 0,
                        }],
                        ..Default::default()
                    },
                    selected_pages: Some(vec![1, 3]),
                    skipped_images: include_images
                        .then(|| HashMap::from([(2, STANDARD.encode(&image))])),
                    ..Default::default()
                };
                let mut bytes = Vec::new();
                write_html(
                    &mut bytes,
                    "Example",
                    "source",
                    false,
                    pages.clone(),
                    &[],
                    &[
                        PdfPageReview::Flagged,
                        PdfPageReview::Unflagged,
                        PdfPageReview::MissingGeometry,
                    ],
                    &[],
                    &[],
                    options,
                )
                .unwrap();
                let html = String::from_utf8(bytes).unwrap();
                for page in 1..=3 {
                    assert_eq!(html.matches(&format!(r#"id="page-{page}""#)).count(), 1);
                }
                assert!(!html.contains("Excluded note."));
                assert!(html.contains(r#"<html lang="und">"#));
                assert_eq!(html.contains("Skipped chapter"), include_images);
                assert!(!html.contains(r##"href="#page-2-block-1" role="doc-noteref""##));
                assert!(html.contains("Pages selected for conversion: 2 of 3"));
                assert!(html.contains("Pages to review: 1"));
                assert!(html.contains("Pages with unavailable layout details: 1"));
                assert_eq!(html.contains("included as an image."), include_images);
                assert_eq!(html.contains("omitted from reading copy."), !include_images);
                assert!(html.contains("continued</p>"));
                assert!(html.contains("after the interval."));
            }
        }
        for pages in [vec![], vec![0], vec![1, 1], vec![4]] {
            assert!(selection(
                &ReadingCopyOptions {
                    selected_pages: Some(pages),
                    ..Default::default()
                },
                3
            )
            .is_err());
        }
        assert!(selection(
            &ReadingCopyOptions {
                selected_pages: Some(vec![1, 3]),
                skipped_images: Some(HashMap::from([(2, "bad image".into())])),
                ..Default::default()
            },
            3
        )
        .is_err());
    }

    #[test]
    fn native_navigation_disambiguates_notes_and_preserves_reference_return_links() {
        let pages = vec![
            vec![
                ReadingBlock::Paragraph(vec!["One [7] and another [7].".into()]),
                ReadingBlock::Footnote {
                    number: 7,
                    text: "Unrelated note".into(),
                },
            ],
            vec![ReadingBlock::Footnote {
                number: 7,
                text: "Linked note".into(),
            }],
        ];
        for continuous in [false, true] {
            let mut html = Vec::new();
            write_html(
                &mut html,
                "Manual",
                "source",
                false,
                pages.clone(),
                &[],
                &[],
                &[],
                &[],
                ReadingCopyOptions {
                    continuous,
                    navigation: PdfNavigation {
                        labels: vec!["iv".into(), "12".into()],
                        outline: vec![
                            OutlineEntry {
                                title: "First <chapter>".into(),
                                page: 1,
                                depth: 0,
                            },
                            OutlineEntry {
                                title: "Second".into(),
                                page: 2,
                                depth: 1,
                            },
                        ],
                        notes: vec![NativeNote {
                            page: 1,
                            number: 7,
                            target_page: 2,
                        }],
                    },
                    ..Default::default()
                },
            )
            .unwrap();
            let html = String::from_utf8(html).unwrap();
            assert_eq!(
                html.matches(r##"href="#page-2-block-1" role="doc-noteref""##)
                    .count(),
                2
            );
            for index in 1..=2 {
                let id = format!("page-1-block-1-ref-{index}");
                assert!(html.contains(&format!(r#"id="{id}""#)));
                assert!(html.contains(&format!(r##"href="#{id}" role="doc-backlink""##)));
            }
            assert!(html.contains("First &lt;chapter&gt;"));
            assert!(html.contains(r##"<ul><li><a href="#page-2""##));
            assert_eq!(html.contains("Printed Page iv"), !continuous);
            assert!(!html.contains(r##"href="#page-1-block-2" role="doc-noteref""##));
        }
    }

    #[test]
    fn preserves_native_emphasis_and_links_superscript_notes() {
        let mut html = Vec::new();
        let line = "Café7".to_owned();
        let styles = ReadingStyles::from([(
            line.clone(),
            vec![
                TextStyleRun {
                    start: 0,
                    end: 5,
                    flags: STYLE_BOLD | STYLE_ITALIC,
                },
                TextStyleRun {
                    start: 5,
                    end: 6,
                    flags: STYLE_SUPERSCRIPT,
                },
            ],
        )]);
        write_html(
            &mut html,
            "Manual",
            "source",
            false,
            [vec![
                ReadingBlock::Paragraph(vec![line]),
                ReadingBlock::Footnote {
                    number: 7,
                    text: "7 Note".into(),
                },
            ]],
            &[],
            &[],
            &[styles],
            &[],
            ReadingCopyOptions::default(),
        )
        .unwrap();
        let html = String::from_utf8(html).unwrap();
        assert!(html.contains(r##"<strong><em>Café</em></strong><sup><a id="page-1-block-1-ref-1" href="#page-1-block-2" role="doc-noteref">7</a></sup>"##));
        let imported = crate::document_uploads::sanitize_html(&html);
        assert!(imported.contains("<strong><em>Café</em></strong><sup>"));
        assert!(imported.contains(r##"href="#page-1-block-2""##));
        assert!(imported.contains(r#"role="doc-footnote""#));
    }

    #[test]
    fn links_numberless_outlines_to_unique_destination_headings() {
        let heading = |text: &str| ReadingBlock::Heading {
            text: text.into(),
            secondary: false,
        };
        let mut html = Vec::new();
        write_html(
            &mut html,
            "Manual",
            "source",
            false,
            [
                vec![
                    heading("Outline"),
                    heading("I. Start"),
                    heading("II. Work"),
                    heading("III. End"),
                    heading("IV. Review"),
                ],
                vec![
                    heading("I START"),
                    ReadingBlock::Paragraph(vec!["The body begins here.".into()]),
                ],
            ],
            &[],
            &[],
            &[],
            &[],
            ReadingCopyOptions::default(),
        )
        .unwrap();
        let html = String::from_utf8(html).unwrap();
        assert!(html.contains(r##"<a href="#page-2">I. Start</a>"##));
    }

    #[test]
    fn both_export_options_keep_a_three_page_sentence_and_source_navigation() {
        let paragraph = |text: &str| ReadingBlock::Paragraph(vec![text.into()]);
        let pages = vec![
            vec![paragraph("The expedition followed the river,")],
            vec![paragraph("through the valley and across")],
            vec![
                paragraph("the bridge before returning."),
                ReadingBlock::Figure {
                    caption: "A bridge".into(),
                    jpeg: "/9j/example".into(),
                    page_width_percent: Some(15),
                },
            ],
        ];
        let seams = [
            ReadingSeamEdges {
                bottom: HashSet::from(["The expedition followed the river,".into()]),
                ..Default::default()
            },
            ReadingSeamEdges {
                top: HashSet::from(["through the valley and across".into()]),
                bottom: HashSet::from(["through the valley and across".into()]),
            },
            ReadingSeamEdges {
                top: HashSet::from(["the bridge before returning.".into()]),
                ..Default::default()
            },
        ];
        for continuous in [false, true] {
            for show_source_page_links in [false, true] {
                let mut html = Vec::new();
                write_html(
                    &mut html,
                    "Manual",
                    "source",
                    false,
                    pages.clone(),
                    &[],
                    &[],
                    &[],
                    &seams,
                    ReadingCopyOptions {
                        continuous,
                        show_source_page_links,
                        ..Default::default()
                    },
                )
                .unwrap();
                let html = String::from_utf8(html).unwrap();
                let paragraph = html
                    .split("The expedition")
                    .nth(1)
                    .unwrap()
                    .split("</p>")
                    .next()
                    .unwrap();
                assert!(paragraph.contains("through the valley and across"));
                assert!(paragraph.contains("the bridge before returning."));
                for page in 1..=3 {
                    assert_eq!(html.matches(&format!(r#"id="page-{page}""#)).count(), 1);
                }
                assert_eq!(html.contains("PDF Page 2</h2>"), !continuous);
                assert_eq!(html.contains("Open Source Page 2"), show_source_page_links);
                assert!(html.contains("Open Source PDF"));
                assert!(html.contains("data:image/jpeg;base64,/9j/example"));
                assert!(html.contains(r#"style="width:15%""#));
                assert_eq!(
                    html.matches("data-papercut-pdf-link=").count(),
                    if show_source_page_links { 5 } else { 1 }
                );
                assert_eq!(html.matches("through the valley and across").count(), 1);
            }
        }
    }

    #[test]
    fn blank_pages_keep_anchors_and_unrecognized_pages_keep_source_images() {
        for continuous in [false, true] {
            let mut html = Vec::new();
            write_html(
                &mut html,
                "Manual",
                "source",
                true,
                [
                    vec![ReadingBlock::Paragraph(vec!["Body text.".into()])],
                    vec![],
                    vec![ReadingBlock::PagePreview {
                        jpeg: "/9j/example".into(),
                        art: true,
                    }],
                ],
                &[],
                &[
                    PdfPageReview::Unflagged,
                    PdfPageReview::Blank,
                    PdfPageReview::Flagged,
                ],
                &[],
                &[],
                ReadingCopyOptions {
                    continuous,
                    ..Default::default()
                },
            )
            .unwrap();
            let html = String::from_utf8(html).unwrap();
            assert!(html.contains(r#"<span id="page-2"></span>"#));
            assert!(!html.contains("No text recognized on PDF page 2"));
            assert!(html.contains("Pages with no recognized text: 1"));
            assert!(html.contains(r#"<figure class="page-preview" id="page-3-block-1">"#));
        }
    }

    #[test]
    fn superscript_after_a_completed_sentence_does_not_join_the_next_page() {
        let text = "The work was complete.7".to_owned();
        let next = "A separate paragraph begins.".to_owned();
        let styles = ReadingStyles::from([(
            text.clone(),
            vec![TextStyleRun {
                start: text.len() - 1,
                end: text.len(),
                flags: STYLE_SUPERSCRIPT,
            }],
        )]);
        let seams = [
            ReadingSeamEdges {
                bottom: HashSet::from([text.clone()]),
                ..Default::default()
            },
            ReadingSeamEdges {
                top: HashSet::from([next.clone()]),
                ..Default::default()
            },
        ];
        let mut html = Vec::new();
        write_html(
            &mut html,
            "Manual",
            "source",
            false,
            [
                vec![ReadingBlock::Paragraph(vec![text])],
                vec![ReadingBlock::Paragraph(vec![next])],
            ],
            &[],
            &[],
            &[styles],
            &seams,
            ReadingCopyOptions {
                continuous: true,
                show_source_page_links: false,
                ..Default::default()
            },
        )
        .unwrap();
        let html = String::from_utf8(html).unwrap();
        assert!(html.contains("complete.<sup>7</sup></p>"));
        assert!(html.contains(r#"<p id="page-2-block-1" dir="auto">A separate paragraph"#));
        let safe = crate::document_uploads::sanitize_html(&html);
        assert!(safe.contains(r#"id="page-2""#));
    }

    #[test]
    fn archive_preserves_pdf_and_links_to_each_page_with_escaped_text() {
        let mut output = Cursor::new(Vec::new());
        let source = b"%PDF-1.7 fixture";
        let copy = PdfReadingText {
            title: "Example <title>".into(),
            partial: true,
            layouts: vec![None; 3],
            edges: vec![],
            review_pages: vec![],
            styles: vec![],
            seam_edges: vec![],
            pages: vec![
                "Recognized <script> & مرحبا".into(),
                String::new(),
                "Last page".into(),
            ],
        };
        let html_bytes = write_copy(
            &mut output,
            copy,
            &mut source.as_slice(),
            ReadingCopyOptions::default(),
        )
        .unwrap();
        let mut zip = zip::ZipArchive::new(output).unwrap();
        assert_eq!(zip.len(), 2);
        let mut original = Vec::new();
        zip.by_name("original.pdf")
            .unwrap()
            .read_to_end(&mut original)
            .unwrap();
        assert_eq!(original, source);
        let mut html = String::new();
        zip.by_name("reading.html")
            .unwrap()
            .read_to_string(&mut html)
            .unwrap();
        assert_eq!(html_bytes, html.len() as u64);
        assert!(html.contains("Example &lt;title&gt;"));
        assert!(html.contains("Recognized &lt;script&gt; &amp; مرحبا"));
        assert!(html.contains("This reading copy may contain errors or missing content."));
        assert!(html.contains("No text recognized"));
        for page in 1..=3 {
            assert!(html.contains(&format!("id=\"page-{page}\"")));
        }
        assert!(!html.contains("class=\"page-links\""));
    }

    #[test]
    fn keeps_cross_page_paragraphs_notes_and_source_links_after_import() {
        let page = |text: &str| ReadingBlock::Paragraph(vec![text.into()]);
        let running_head = || ReadingBlock::Heading {
            text: "Operations".into(),
            secondary: false,
        };
        let mut zip = Cursor::new(Vec::new());
        let source = b"%PDF-1.7 seam fixture";
        write_reading_copy(
            &mut zip,
            "Operations",
            false,
            [
                vec![
                    running_head(),
                    page("The team [1] inspected the line and agreed"),
                    page("1"),
                ],
                vec![
                    running_head(),
                    page("to keep it in service."),
                    page("w × h = V"),
                    page("[1] Keep the log."),
                    page("2"),
                ],
            ],
            &mut source.as_slice(),
        )
        .unwrap();
        let mut result = String::new();
        zip::ZipArchive::new(zip)
            .unwrap()
            .by_name("reading.html")
            .unwrap()
            .read_to_string(&mut result)
            .unwrap();
        assert!(result.contains(r#"inspected the line and agreed <span id="page-2-block-2" dir="auto">to keep it in service.</span></p>"#));
        assert!(result.contains(r##"href="#page-2-block-4" role="doc-noteref">[1]</a>"##));
        assert!(result.contains(r#"id="page-2-block-4" role="doc-footnote""#));
        assert!(result.contains("Mathematical notation may contain recognition errors."));
        let safe = crate::document_uploads::sanitize_html(&result);
        let sha = format!("{:x}", Sha256::digest(source));
        assert!(safe.contains(&format!("href=\"#papercut-pdf-{sha}:2\"")));
        assert_eq!(safe, crate::document_uploads::sanitize_html(&safe));
        let wrong =
            format!(r#"<a href="other.pdf#page=2" data-papercut-pdf-link="{sha}:2">Wrong</a>"#);
        assert!(!crate::document_uploads::sanitize_html(&wrong).contains("href="));
    }
}
