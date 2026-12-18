use super::{save_error, save_zip, write_zip_entry, ZipExport};
use crate::document_uploads::pdf::ReadingBlock;
use crate::document_uploads::{
    escape_html_text, get_pdf_source_path, pdf_reading_text, with_document_reference_lock,
    PdfReadingText, MAX_PDF_UPLOAD_BYTES,
};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, Write};
use tauri::Runtime;

#[tauri::command]
pub async fn export_pdf_reading_copy<R: Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::WebviewWindow<R>,
    document_url: String,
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
            |file| write_copy(file, &text, &mut source),
        )
    })
    .await
    .map_err(save_error)?
}

fn write_copy<W: Write + Seek>(
    file: W,
    text: &PdfReadingText,
    source: &mut impl Read,
) -> Result<(), String> {
    let pages = text.pages.iter().zip(&text.layouts).map(|(page, layout)| {
        if let Some(layout) = layout {
            return layout.clone();
        }
        page.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| ReadingBlock::Paragraph(vec![line.to_owned()]))
            .collect()
    });
    write_reading_copy(file, &text.title, text.partial, pages, source)
}

pub(crate) fn write_reading_copy<W: Write + Seek>(
    file: W,
    title: &str,
    partial: bool,
    pages: impl IntoIterator<Item = Vec<ReadingBlock>>,
    source: &mut impl Read,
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
    write_html(&mut zip, title, &source_id, partial, pages).map_err(save_error)?;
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
    let mut continuation = None;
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
table {{ border-collapse: collapse }}
th, td {{ border: 1px solid GrayText; padding: 0.35em 0.6em; text-align: start }}
</style></head><body><main><h1 dir="auto">{title}</h1>
<p><a href="original.pdf" data-papercut-pdf-link="{source_id}:1">Open the source PDF</a></p>"#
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
    for (index, blocks) in pages.iter().enumerate() {
        let page = index + 1;
        let continuation_on_this_page = continuation.take();
        writeln!(
            writer,
            r#"<section id="page-{page}"><h2>Page {page}</h2>
<p><a href="original.pdf#page={page}" data-papercut-pdf-link="{source_id}:{page}">Open source page {page}</a></p>"#
        )?;
        if blocks.is_empty() {
            writeln!(writer, "<p>No text was recognized on this page.</p>")?;
        }
        for (block_index, block) in blocks.iter().enumerate() {
            if continuation_on_this_page == Some(block_index) {
                continue;
            }
            let ordinal = block_index + 1;
            let id = format!("page-{page}-block-{ordinal}");
            match block {
                ReadingBlock::Paragraph(lines) => {
                    let text = lines.join(" ");
                    write!(writer, r#"<p id="{id}" dir="auto">"#)?;
                    write_references(writer, &text, page, &notes)?;
                    if blocks[block_index + 1..].iter().all(bottom_furniture) {
                        if let Some(next_blocks) = pages.get(index + 1) {
                            let first = repeated_top_heading(blocks, next_blocks) as usize;
                            if let Some(ReadingBlock::Paragraph(next)) = next_blocks.get(first) {
                                let next = next.join(" ");
                                if continues_paragraph(&text, &next) {
                                    let next_page = page + 1;
                                    let next_ordinal = first + 1;
                                    write!(
                                        writer,
                                        r#" <span id="page-{next_page}-block-{next_ordinal}" dir="auto">"#
                                    )?;
                                    write_references(writer, &next, next_page, &notes)?;
                                    write!(writer, "</span>")?;
                                    continuation = Some(first);
                                }
                            }
                        }
                    }
                    writeln!(writer, "</p>")?;
                }
                ReadingBlock::Heading { text, secondary } => {
                    let tag = if *secondary { "h4" } else { "h3" };
                    writeln!(
                        writer,
                        r#"<{tag} id="{id}" dir="auto">{}</{tag}>"#,
                        escape_html_text(text)
                    )?
                }
                ReadingBlock::Figure { caption, jpeg } => writeln!(
                    writer,
                    r#"<figure id="{id}"><a href="original.pdf#page={page}" data-papercut-pdf-link="{source_id}:{page}"><img src="data:image/jpeg;base64,{}" alt="Figure from source page {page}"></a><figcaption dir="auto">{}</figcaption></figure>"#,
                    escape_html_text(jpeg),
                    escape_html_text(caption),
                )?,
                ReadingBlock::List(items) => {
                    writeln!(writer, r#"<ul id="{id}" dir="auto">"#)?;
                    for item in items {
                        writeln!(writer, "<li>{}</li>", escape_html_text(item))?;
                    }
                    writeln!(writer, "</ul>")?;
                }
                ReadingBlock::Footnote { text, .. } => writeln!(
                    writer,
                    r#"<aside id="{id}" role="doc-footnote" dir="auto">{}</aside>"#,
                    escape_html_text(text)
                )?,
                ReadingBlock::Table { rows, headers } => write_table(writer, &id, rows, *headers)?,
            }
        }
        writeln!(writer, "</section>")?;
    }
    writeln!(writer, "</main></body></html>")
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
                let candidates = notes.get(&number)?;
                let mut local = candidates
                    .iter()
                    .filter(|(candidate, _)| *candidate == page);
                let target = match (local.next(), local.next(), candidates.as_slice()) {
                    (Some(target), None, _) | (None, None, [target]) => *target,
                    _ => return None,
                };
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

fn continues_paragraph(previous: &str, next: &str) -> bool {
    previous
        .trim_end()
        .chars()
        .next_back()
        .is_some_and(char::is_alphabetic)
        && next.trim_start().starts_with(char::is_lowercase)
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
    fn archive_preserves_pdf_and_links_to_each_page_with_escaped_text() {
        let mut output = Cursor::new(Vec::new());
        let source = b"%PDF-1.7 fixture";
        let copy = PdfReadingText {
            title: "Example <title>".into(),
            partial: true,
            layouts: vec![None; 3],
            pages: vec![
                "Recognized <script> & مرحبا".into(),
                String::new(),
                "Last page".into(),
            ],
        };
        write_copy(&mut output, &copy, &mut source.as_slice()).unwrap();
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
