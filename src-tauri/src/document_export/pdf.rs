use super::{save_error, save_zip, write_zip_entry, ZipExport};
use crate::document_uploads::pdf::{
    collect_compounds, heading_label_tail, reading_continues, visual_line_join, LineJoin,
    ReadingBlock, ReadingSeamEdges, ReadingStyles, TextStyleRun, STYLE_BOLD, STYLE_ITALIC,
    STYLE_SUPERSCRIPT,
};
use crate::document_uploads::{
    escape_html_text, get_pdf_source_path, pdf_reading_text, with_document_reference_lock,
    PdfReadingText, MAX_PDF_UPLOAD_BYTES,
};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, Write};
use tauri::Runtime;

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct ReadingCopyOptions {
    continuous: bool,
    show_source_page_links: bool,
}

impl Default for ReadingCopyOptions {
    fn default() -> Self {
        Self {
            continuous: false,
            show_source_page_links: true,
        }
    }
}

#[tauri::command]
pub async fn export_pdf_reading_copy<R: Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::WebviewWindow<R>,
    document_url: String,
    options: Option<ReadingCopyOptions>,
) -> Result<bool, String> {
    if window.label() != "main" {
        return Err("Export requires the main reader window.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let (text, mut source) = with_document_reference_lock(|| {
            let text = pdf_reading_text(&app, &document_url)?;
            let path = get_pdf_source_path(&app, &document_url)?;
            let file = File::open(path).map_err(save_error)?;
            Ok((text, file))
        })?;
        save_zip(
            &app,
            ZipExport {
                title: "Export PDF Reading Copy",
                file_name: "pdf-reading-copy.zip",
            },
            |file| write_copy(file, &text, &mut source, options.unwrap_or_default()),
        )
    })
    .await
    .map_err(save_error)?
}

fn write_copy<W: Write + Seek>(
    file: W,
    text: &PdfReadingText,
    source: &mut impl Read,
    options: ReadingCopyOptions,
) -> Result<(), String> {
    let mut pages: Vec<_> = text
        .pages
        .iter()
        .zip(&text.layouts)
        .map(|(page, layout)| {
            if let Some(layout) = layout {
                return layout.clone();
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
        if value.len() > 7
            || !value
                .chars()
                .all(|ch| ch.is_ascii_digit() || ch.is_whitespace())
        {
            return None;
        }
        value
            .split_whitespace()
            .collect::<String>()
            .parse::<u32>()
            .ok()
            .filter(|&n| n > 0)
    };
    let mut counts = HashMap::new();
    for edge in edges {
        for line in edge.iter().map(|line| line.trim()).collect::<HashSet<_>>() {
            if line.chars().count() >= 4 {
                *counts.entry(line).or_insert(0usize) += 1;
            }
        }
    }
    let candidates: Vec<Option<u32>> = edges
        .iter()
        .map(|edge| {
            let mut numbers = edge.iter().filter_map(|line| number(line));
            let first = numbers.next()?;
            numbers.next().is_none().then_some(first)
        })
        .collect();
    let labels: Vec<_> = candidates
        .iter()
        .enumerate()
        .map(|(i, value)| {
            value.filter(|&n| {
                let start = i.saturating_sub(3);
                let end = (i + 4).min(candidates.len());
                (start..end).any(|j| {
                    j != i
                        && candidates[j]
                            .is_some_and(|other| other as i64 - j as i64 == n as i64 - i as i64)
                })
            })
        })
        .collect();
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
        ReadingCopyOptions::default(),
    )
}

fn write_copy_with_metadata<W: Write + Seek>(
    file: W,
    title: &str,
    partial: bool,
    pages: impl IntoIterator<Item = Vec<ReadingBlock>>,
    source: &mut impl Read,
    labels: &[Option<u32>],
    review_pages: &[bool],
    styles: &[ReadingStyles],
    seam_edges: &[ReadingSeamEdges],
    options: ReadingCopyOptions,
) -> Result<(), String> {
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
    write_html(
        &mut zip,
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
    zip.finish().map_err(save_error)?;
    Ok(())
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

fn write_html(
    writer: &mut impl Write,
    title: &str,
    source_id: &str,
    partial: bool,
    pages: impl IntoIterator<Item = Vec<ReadingBlock>>,
    labels: &[Option<u32>],
    review_pages: &[bool],
    styles: &[ReadingStyles],
    seam_edges: &[ReadingSeamEdges],
    options: ReadingCopyOptions,
) -> std::io::Result<()> {
    let title = escape_html_text(title);
    let mut pages: Vec<_> = pages.into_iter().collect();
    mark_cross_page_notes(&mut pages);
    let mut notes = HashMap::<u16, Vec<(usize, usize)>>::new();
    for (index, blocks) in pages.iter().enumerate() {
        for (block_index, block) in blocks.iter().enumerate() {
            if let ReadingBlock::Footnote { number, .. } = block {
                notes
                    .entry(*number)
                    .or_default()
                    .push((index + 1, block_index + 1));
            }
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
    for pair in observed.windows(2) {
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
        if outlines[index] {
            continue;
        }
        for block in blocks {
            if let ReadingBlock::Heading {
                text,
                secondary: false,
            } = block
            {
                headings
                    .entry(heading_key(text))
                    .and_modify(|page| *page = None)
                    .or_insert(Some(index + 1));
            }
        }
    }
    let mut continuations = vec![None; pages.len()];
    writeln!(
        writer,
        r#"<!doctype html>
<html lang="und"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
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
.contents {{ list-style: none; padding: 0 }}
.contents li {{ display: flex; justify-content: space-between; gap: 1em }}
.page-preview img {{ width: auto; max-height: 36em }}
.review {{ border-inline-start: 3px solid GrayText; padding-inline-start: 1em }}
table {{ border-collapse: collapse }}
th, td {{ border: 1px solid GrayText; padding: 0.35em 0.6em; text-align: start }}
</style></head><body><main><h1 dir="auto">{title}</h1>
<p><a href="original.pdf" data-papercut-pdf-link="{source_id}:1">Open Source PDF</a></p>"#
    )?;
    if partial {
        writeln!(
            writer,
            "<p>Some text may be missing or inaccurate. Check the source PDF.</p>"
        )?;
    }
    if pages.iter().flatten().any(|block| {
        matches!(block, ReadingBlock::Paragraph(lines)
        if lines.iter().any(|line| line.contains(['∫', '∑', '√', '∂', '≈', '≤', '≥', '≠']) || (line.contains('=') && line.contains(['×', '÷', '−']))))
    }) {
        writeln!(
            writer,
            "<p>Check mathematical notation against the source PDF.</p>"
        )?;
    }
    let contents_pages: Vec<_> = pages
        .iter()
        .enumerate()
        .filter(|(_, blocks)| {
            blocks
                .iter()
                .any(|block| matches!(block, ReadingBlock::Contents(_)))
        })
        .map(|(index, _)| index + 1)
        .collect();
    if !contents_pages.is_empty() || outlines.iter().any(|&outline| outline) {
        writeln!(writer, "<nav aria-label=\"Reading copy navigation\"><ul>")?;
        for page in contents_pages {
            writeln!(
                writer,
                r##"<li><a href="#page-{page}">Contents (Page {page})</a></li>"##
            )?;
        }
        for (index, &outline) in outlines.iter().enumerate() {
            if outline {
                let page = index + 1;
                writeln!(
                    writer,
                    r##"<li><a href="#page-{page}">Outline (PDF Page {page})</a></li>"##
                )?;
            }
        }
        writeln!(writer, "</ul></nav>")?;
    }
    let empty_styles = ReadingStyles::new();
    for (index, blocks) in pages.iter().enumerate() {
        let page = index + 1;
        let continuation_on_this_page = continuations[index];
        if options.continuous {
            if continuation_on_this_page.is_none() {
                writeln!(writer, r#"<span id="page-{page}"></span>"#)?;
                if options.show_source_page_links {
                    write_source_page_link(writer, source_id, page)?;
                }
            }
        } else {
            let printed = labels
                .get(index)
                .copied()
                .flatten()
                .map_or(String::new(), |number| {
                    format!(r#" <span class="printed-page">· Printed Page {number}</span>"#)
                });
            writeln!(
                writer,
                r#"<section id="page-{page}"><h2 class="page-heading">PDF Page {page}{printed}</h2>"#
            )?;
            if options.show_source_page_links {
                write_source_page_link(writer, source_id, page)?;
            }
        }
        if review_pages.get(index) == Some(&true)
            || blocks
                .iter()
                .any(|block| matches!(block, ReadingBlock::PagePreview { art: true, .. }))
        {
            if options.continuous {
                writeln!(
                    writer,
                    r#"<p class="review">Check PDF page {page} against the source. Text or visual details may be inaccurate.</p>"#
                )?;
            } else {
                writeln!(
                    writer,
                    r#"<p class="review">Check this page against the source PDF. Text or visual details may be inaccurate.</p>"#
                )?;
            }
        }
        if blocks.is_empty() {
            if options.continuous {
                writeln!(writer, "<p>No text was recognized on PDF page {page}.</p>")?;
            } else {
                writeln!(writer, "<p>No text was recognized on this page.</p>")?;
            }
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
                    "<details><summary>Recognized Text (Check Against Source)</summary>"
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
                    write!(writer, r#"<p id="{id}" dir="auto">"#)?;
                    for (segment_page, segment_block, separator, text, runs) in &segments {
                        let source_page = segment_page + 1;
                        if *segment_page != index {
                            write!(writer, "{separator}")?;
                            if options.continuous {
                                write!(writer, r#"<span id="page-{source_page}"></span>"#)?;
                            }
                            write!(
                                writer,
                                r#"<span id="page-{source_page}-block-{}" dir="auto">"#,
                                segment_block + 1
                            )?;
                        }
                        write_styled(writer, text, runs, source_page, &notes)?;
                        if *segment_page != index {
                            write!(writer, "</span>")?;
                        }
                    }
                    writeln!(writer, "</p>")?;
                    if options.continuous && options.show_source_page_links {
                        for (segment_page, _, _, _, _) in segments.iter().skip(1) {
                            write_source_page_link(writer, source_id, segment_page + 1)?;
                        }
                    }
                }
                ReadingBlock::Heading { text, secondary } => {
                    let tag = match (options.continuous, *secondary) {
                        (true, false) => "h2",
                        (true, true) | (false, false) => "h3",
                        (false, true) => "h4",
                    };
                    write!(writer, r#"<{tag} id="{id}" dir="auto">"#)?;
                    write_outline_link(writer, text, outlines[index], &headings)?;
                    writeln!(writer, "</{tag}>")?;
                }
                ReadingBlock::Figure { caption, jpeg } => {
                    write!(writer, r#"<figure id="{id}">"#)?;
                    write_source_image(
                        writer,
                        source_id,
                        page,
                        jpeg,
                        "Figure from source page",
                        options.show_source_page_links,
                    )?;
                    if !caption.is_empty() {
                        write!(
                            writer,
                            r#"<figcaption dir="auto">{}</figcaption>"#,
                            escape_html_text(caption)
                        )?;
                    }
                    writeln!(writer, "</figure>")?;
                }
                ReadingBlock::List(items) => {
                    writeln!(writer, r#"<ul id="{id}" dir="auto">"#)?;
                    for item in items {
                        write!(writer, "<li>")?;
                        write_outline_link(writer, item, outlines[index], &headings)?;
                        writeln!(writer, "</li>")?;
                    }
                    writeln!(writer, "</ul>")?;
                }
                ReadingBlock::Contents(entries) => {
                    writeln!(writer, r#"<ul class="contents" id="{id}" dir="auto">"#)?;
                    for (label, number) in entries {
                        let target = printed_pages
                            .get(number)
                            .copied()
                            .flatten()
                            .or_else(|| headings.get(&heading_key(label)).copied().flatten());
                        let label = escape_html_text(label);
                        if let Some(target) = target {
                            writeln!(
                                writer,
                                r##"<li><a href="#page-{target}">{label}</a><span>{number}</span></li>"##
                            )?;
                        } else {
                            writeln!(writer, "<li><span>{label}</span><span>{number}</span></li>")?;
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
                        "Source page preview",
                        options.show_source_page_links,
                    )?;
                    writeln!(writer, "</figure>")?;
                }
                ReadingBlock::Footnote { text, .. } => writeln!(
                    writer,
                    r#"<aside id="{id}" role="doc-footnote" dir="auto">{}</aside>"#,
                    escape_html_text(text)
                )?,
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
) -> std::io::Result<()> {
    if link {
        write!(
            writer,
            r#"<a href="original.pdf#page={page}" data-papercut-pdf-link="{source_id}:{page}">"#
        )?;
    }
    write!(
        writer,
        r#"<img src="data:image/jpeg;base64,{}" alt="{alt} {page}">"#,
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
) -> std::io::Result<()> {
    writeln!(
        writer,
        r#"<p class="page-links"><a href="original.pdf#page={page}" data-papercut-pdf-link="{source_id}:{page}">Open Source Page {page}</a></p>"#
    )
}

fn note_target(
    number: u16,
    page: usize,
    notes: &HashMap<u16, Vec<(usize, usize)>>,
) -> Option<(usize, usize)> {
    let candidates = notes.get(&number)?;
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

fn write_styled(
    writer: &mut impl Write,
    text: &str,
    runs: &[TextStyleRun],
    page: usize,
    notes: &HashMap<u16, Vec<(usize, usize)>>,
) -> std::io::Result<()> {
    let mut offset = 0;
    for run in runs {
        write_references(writer, &text[offset..run.start], page, notes)?;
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
            .then(|| value.trim().parse::<u16>().ok())
            .flatten()
            .and_then(|number| note_target(number, page, notes));
        if let Some((note_page, note_block)) = target {
            write!(
                writer,
                r##"<a href="#page-{note_page}-block-{note_block}" role="doc-noteref">{}</a>"##,
                escape_html_text(value)
            )?;
        } else {
            write_references(writer, value, page, notes)?;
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
    write_references(writer, &text[offset..], page, notes)
}

fn write_references(
    writer: &mut impl Write,
    mut text: &str,
    page: usize,
    notes: &HashMap<u16, Vec<(usize, usize)>>,
) -> std::io::Result<()> {
    while let Some((prefix, tail)) = text.split_once('[') {
        write!(writer, "{}", escape_html_text(prefix))?;
        if let Some((label, (note_page, note_block), rest)) =
            tail.split_once(']').and_then(|(label, rest)| {
                let number = label.parse::<u16>().ok()?;
                if !label.bytes().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                let target = note_target(number, page, notes)?;
                Some((label, target, rest))
            })
        {
            write!(
                writer,
                r##"<a href="#page-{note_page}-block-{note_block}" role="doc-noteref">[{label}]</a>"##
            )?;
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
            matches!(lines.as_slice(), [line] if line.trim().parse::<u32>().is_ok())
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
                .filter(|ch| ch.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        })
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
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
    fn links_contents_only_with_unambiguous_page_or_heading_evidence() {
        let mut html = Vec::new();
        let pages = vec![
            vec![ReadingBlock::Contents(vec![
                ("First".into(), 11),
                ("Ambiguous".into(), 20),
                ("Unknown".into(), 50),
                ("II. A Chapter Title".into(), 80),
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
        assert!(html.contains(">Open Source Page 2</a>"));
        assert!(html.contains("<span>Ambiguous</span><span>20</span>"));
        assert!(html.contains("<span>Unknown</span><span>50</span>"));
        assert!(html.contains(r##"<a href="#page-2">II. A Chapter Title</a>"##));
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
        assert!(html.contains(r##"<strong><em>Café</em></strong><sup><a href="#page-1-block-2" role="doc-noteref">7</a></sup>"##));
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
                assert_eq!(
                    html.matches("data-papercut-pdf-link=").count(),
                    if show_source_page_links { 5 } else { 1 }
                );
                assert_eq!(html.matches("through the valley and across").count(), 1);
            }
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
        write_copy(
            &mut output,
            &copy,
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
        assert!(html.contains("Example &lt;title&gt;"));
        assert!(html.contains("Recognized &lt;script&gt; &amp; مرحبا"));
        assert!(html.contains("Some text may be missing"));
        assert!(html.contains("No text was recognized"));
        for page in 1..=3 {
            assert!(html.contains(&format!("href=\"original.pdf#page={page}\"")));
        }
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
        assert!(result.contains("Check mathematical notation"));
        let safe = crate::document_uploads::sanitize_html(&result);
        let sha = format!("{:x}", Sha256::digest(source));
        assert!(safe.contains(&format!("href=\"#papercut-pdf-{sha}:2\"")));
        assert_eq!(safe, crate::document_uploads::sanitize_html(&safe));
        let wrong =
            format!(r#"<a href="other.pdf#page=2" data-papercut-pdf-link="{sha}:2">Wrong</a>"#);
        assert!(!crate::document_uploads::sanitize_html(&wrong).contains("href="));
    }
}
