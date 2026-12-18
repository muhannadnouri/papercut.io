use super::{save_error, save_zip, write_zip_entry, ZipExport};
use crate::document_uploads::{
    escape_html_text, get_pdf_source_path, pdf_reading_text, with_document_reference_lock,
    PdfReadingText, MAX_PDF_UPLOAD_BYTES,
};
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

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub(crate) enum ReadingBlock {
    Paragraph(Vec<String>),
    Heading {
        text: String,
        secondary: bool,
    },
    Figure {
        caption: String,
        jpeg: String,
    },
    List(Vec<String>),
    Footnote {
        number: u16,
        text: String,
    },
    Table {
        rows: Vec<Vec<Option<String>>>,
        headers: usize,
    },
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
    let bytes = write_zip_entry(
        &mut zip,
        "original.pdf",
        &mut source.take(MAX_PDF_UPLOAD_BYTES + 1),
    )?;
    if bytes == 0 || bytes > MAX_PDF_UPLOAD_BYTES {
        return Err("The PDF source is missing or exceeds the export size limit.".into());
    }
    zip.start_file(
        "reading.html",
        zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated),
    )
    .map_err(save_error)?;
    write_html(&mut zip, title, partial, pages).map_err(save_error)?;
    zip.finish().map_err(save_error)?;
    Ok(())
}

fn write_html(
    writer: &mut impl Write,
    title: &str,
    partial: bool,
    pages: impl IntoIterator<Item = Vec<ReadingBlock>>,
) -> std::io::Result<()> {
    let title = escape_html_text(title);
    writeln!(
        writer,
        r#"<!doctype html>
<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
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
<p><a href="original.pdf">Open the source PDF</a></p>"#
    )?;
    if partial {
        writeln!(
            writer,
            "<p>Some text may be missing or inaccurate. Check the source PDF.</p>"
        )?;
    }
    for (index, blocks) in pages.into_iter().enumerate() {
        let page = index + 1;
        let footnotes: Vec<_> = blocks
            .iter()
            .filter_map(|block| match block {
                ReadingBlock::Footnote { number, .. } => Some(*number),
                _ => None,
            })
            .collect();
        writeln!(
            writer,
            r#"<section id="page-{page}"><h2>Page {page}</h2>
<p><a href="original.pdf#page={page}">Open source page {page}</a></p>"#
        )?;
        if blocks.is_empty() {
            writeln!(writer, "<p>No text was recognized on this page.</p>")?;
        }
        for block in blocks {
            match block {
                ReadingBlock::Paragraph(lines) => {
                    let text = lines.join(" ");
                    write!(writer, r#"<p dir="auto">"#)?;
                    write_references(writer, &text, page, &footnotes)?;
                    writeln!(writer, "</p>")?;
                }
                ReadingBlock::Heading { text, secondary } => {
                    let tag = if secondary { "h4" } else { "h3" };
                    writeln!(
                        writer,
                        r#"<{tag} dir="auto">{}</{tag}>"#,
                        escape_html_text(&text)
                    )?
                }
                ReadingBlock::Figure { caption, jpeg } => writeln!(
                    writer,
                    r#"<figure><a href="original.pdf#page={page}"><img src="data:image/jpeg;base64,{}" alt="Figure from source page {page}"></a><figcaption dir="auto">{}</figcaption></figure>"#,
                    escape_html_text(&jpeg),
                    escape_html_text(&caption),
                )?,
                ReadingBlock::List(items) => {
                    writeln!(writer, r#"<ul dir="auto">"#)?;
                    for item in items {
                        writeln!(writer, "<li>{}</li>", escape_html_text(&item))?;
                    }
                    writeln!(writer, "</ul>")?;
                }
                ReadingBlock::Footnote { number, text } => writeln!(
                    writer,
                    r#"<aside id="page-{page}-note-{number}" role="doc-footnote" dir="auto">{}</aside>"#,
                    escape_html_text(&text)
                )?,
                ReadingBlock::Table { rows, headers } => write_table(writer, rows, headers)?,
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
    notes: &[u16],
) -> std::io::Result<()> {
    while let Some((prefix, tail)) = text.split_once('[') {
        write!(writer, "{}", escape_html_text(prefix))?;
        if let Some((label, number, rest)) = tail.split_once(']').and_then(|(label, rest)| {
            let number = label.parse::<u16>().ok()?;
            (notes.contains(&number) && label.bytes().all(|c| c.is_ascii_digit()))
                .then_some((label, number, rest))
        }) {
            write!(
                writer,
                r##"<a href="#page-{page}-note-{number}" role="doc-noteref">[{label}]</a>"##
            )?;
            text = rest;
        } else {
            write!(writer, "[")?;
            text = tail;
        }
    }
    write!(writer, "{}", escape_html_text(text))
}

fn write_table(
    writer: &mut impl Write,
    rows: Vec<Vec<Option<String>>>,
    headers: usize,
) -> std::io::Result<()> {
    let spans =
        if headers == 2 && rows.len() > 2 && rows.iter().all(|row| row.len() == rows[0].len()) {
            two_tier_headers(&rows[0], &rows[1])
        } else {
            None
        };
    writeln!(writer, r#"<div class="table-scroll"><table dir="auto">"#)?;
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
}
