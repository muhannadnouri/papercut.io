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

fn write_copy<W: Write + Seek>(
    file: W,
    text: &PdfReadingText,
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
    write_html(&mut zip, text).map_err(save_error)?;
    zip.finish().map_err(save_error)?;
    Ok(())
}

fn write_html(writer: &mut impl Write, copy: &PdfReadingText) -> std::io::Result<()> {
    let title = escape_html_text(&copy.title);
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
</style></head><body><main><h1 dir="auto">{title}</h1>
<p><a href="original.pdf">Open the source PDF</a></p>"#
    )?;
    if copy.partial {
        writeln!(
            writer,
            "<p>Some text may be missing or inaccurate. Check the source PDF.</p>"
        )?;
    }
    for (index, text) in copy.pages.iter().enumerate() {
        let page = index + 1;
        writeln!(
            writer,
            r#"<section id="page-{page}"><h2>Page {page}</h2>
<p><a href="original.pdf#page={page}">Open source page {page}</a></p>"#
        )?;
        if text.trim().is_empty() {
            writeln!(writer, "<p>No text was recognized on this page.</p>")?;
        }
        for paragraph in text
            .split('\n')
            .map(str::trim)
            .filter(|paragraph| !paragraph.is_empty())
        {
            writeln!(
                writer,
                r#"<p dir="auto">{}</p>"#,
                escape_html_text(paragraph)
            )?;
        }
        writeln!(writer, "</section>")?;
    }
    writeln!(writer, "</main></body></html>")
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
