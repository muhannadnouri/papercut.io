//! Portable translation export with a sanitized English reader and a verified original.
use super::html::parse_html_document;
use crate::document_uploads::{
    get_source_locked, open_asset_snapshot, original, read_asset_snapshot, upload_dir,
    validate_upload_id, with_document_reference_lock, ParsedDocumentAsset,
    UploadedDocumentSourceRequest,
};
use kuchikiki::NodeRef;
use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};
use std::io::{Seek, Write};
use tauri::Runtime;
use tauri_plugin_dialog::DialogExt;

const MARKED: &str = "[data-papercut-formatting-review]";
const MISMATCH: &str = "A review passage could not be matched to its original reader. Translate the document again before exporting.";

struct Pair {
    original_name: &'static str,
    original: Vec<u8>,
    english: String,
    assets: Vec<ParsedDocumentAsset>,
}

pub(super) fn export<R: Runtime>(app: &tauri::AppHandle<R>, id: &str) -> Result<bool, String> {
    validate_upload_id(id)?;
    let pair = load(app, id)?;
    let Some(destination) = app
        .dialog()
        .file()
        .set_title("Export translation and original")
        .set_file_name("translation-and-original.zip")
        .add_filter("ZIP archive", &["zip"])
        .blocking_save_file()
    else {
        return Ok(false);
    };
    if let Some(path) = destination.as_path() {
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
        {
            return Err("Choose a .zip filename for the exported pair.".into());
        }
        let directory = path.parent().ok_or("Invalid export destination.")?;
        let mut temp = tempfile::NamedTempFile::new_in(directory).map_err(io_error)?;
        write_zip(temp.as_file_mut(), &pair)?;
        temp.as_file().sync_all().map_err(io_error)?;
        temp.persist(path).map_err(|err| io_error(err.error))?;
    } else {
        // Document providers own the final write. Finalize the seekable ZIP before opening their handle.
        let directory = crate::library_transfer::transfer_cache_dir(app)?;
        let mut temp = tempfile::NamedTempFile::new_in(directory).map_err(io_error)?;
        write_zip(temp.as_file_mut(), &pair)?;
        crate::library_transfer::copy_temp_to_destination(app, temp.path(), destination)?;
    }
    Ok(true)
}

struct PairSnapshot {
    source_html: String,
    saved_html: String,
    original: PairOriginal,
    language: String,
    model: String,
    settings: String,
    assets: std::collections::HashMap<String, std::fs::File>,
}

enum PairOriginal {
    File(&'static str, String, original::Snapshot),
    TextReader,
    MarkdownReader,
}

fn load<R: Runtime>(app: &tauri::AppHandle<R>, id: &str) -> Result<Pair, String> {
    let snapshot = with_document_reference_lock(|| snapshot_pair(app, id))?;
    render_pair(snapshot)
}

/// Resolve a separately restored original by its saved URL when the foreign key is empty.
/// Review passages additionally require the exact reader generation used for translation.
/// The caller holds the reference lock while both readers and their assets are collected.
fn snapshot_pair<R: Runtime>(app: &tauri::AppHandle<R>, id: &str) -> Result<PairSnapshot, String> {
    let db = super::storage::open_translation_db(app)?;
    let (source_id, format, language, model, settings): (
        Option<String>,
        Option<String>,
        String,
        String,
        String,
    ) = db
        .query_row(
            "SELECT u.id, u.format, t.source_language, t.model_id, t.settings_json
            FROM translated_documents t LEFT JOIN uploaded_documents u ON u.id=t.source_document_id
                OR (t.source_document_id IS NULL AND u.url=t.source_document_url)
            WHERE t.id=?1 AND t.status='ready' AND t.target_language='en'",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()
        .map_err(|e| format!("Cannot read saved translation: {e}"))?
        .ok_or("The saved English translation was not found.")?;
    let source_id = source_id.ok_or(original::UNAVAILABLE)?;
    validate_upload_id(&source_id)?;
    let format = format.as_deref().ok_or(original::UNAVAILABLE)?;
    let reader = |id: &str| {
        get_source_locked(
            app,
            UploadedDocumentSourceRequest {
                document_url: format!("/uploads/{id}.html"),
            },
            false,
        )
    };
    let source = reader(&source_id)?;
    let saved = reader(id)?;
    let original = match format {
        "txt" => PairOriginal::TextReader,
        "markdown" => PairOriginal::MarkdownReader,
        "epub" | "html" => {
            let name = if format == "epub" {
                "original.epub"
            } else {
                "original.html"
            };
            let file = original::open(&upload_dir(app, &source_id)?, format)?;
            PairOriginal::File(name, source_id, file)
        }
        _ => return Err(original::UNAVAILABLE.into()),
    };
    let mut paths = source.asset_paths;
    paths.extend(saved.asset_paths);
    let review_source = saved
        .html
        .contains("data-papercut-formatting-review")
        .then_some(source.html.as_str());
    let assets = open_asset_snapshot(&saved.html, review_source, &paths)?;
    Ok(PairSnapshot {
        source_html: source.html,
        saved_html: saved.html,
        original,
        language,
        model,
        settings,
        assets,
    })
}

/// Verify and assemble the export from the captured generation after releasing the Library lock.
fn render_pair(snapshot: PairSnapshot) -> Result<Pair, String> {
    let PairSnapshot {
        source_html,
        saved_html,
        original,
        language,
        model,
        settings,
        assets,
    } = snapshot;
    let (original_name, original) = match original {
        PairOriginal::File(name, id, file) => (name, file.read(&id)?),
        // Markdown imports keep the sanitized reader. HTML preserves its structure and links.
        PairOriginal::MarkdownReader => {
            let doc = parse_html_document(&source_html);
            let encoding = parse_html_document(r#"<meta charset="utf-8">"#);
            first(&doc, "head").prepend(first(&encoding, "meta"));
            ("source-reading-copy.html", doc.to_string().into_bytes())
        }
        PairOriginal::TextReader => {
            let doc = parse_html_document(&source_html);
            let mut paragraphs = Vec::new();
            for paragraph in doc.select("body p").expect("static selector") {
                let mut text = String::new();
                for node in paragraph.as_node().descendants() {
                    if let Some(contents) = node.as_text() {
                        text.push_str(&contents.borrow());
                    } else if node
                        .as_element()
                        .is_some_and(|el| el.name.local.as_ref() == "br")
                    {
                        text.push('\n');
                    }
                }
                paragraphs.push(text);
            }
            (
                "source-reading-copy.txt",
                paragraphs.join("\n\n").into_bytes(),
            )
        }
    };
    let settings: serde_json::Value = serde_json::from_str(&settings)
        .map_err(|_| "The saved translation metadata is unreadable.")?;
    let translated = settings["translatedPassages"].as_u64();
    let retained = settings["retainedOriginals"].as_u64();
    let doc = parse_html_document(saved_html);
    if doc.select_first(MARKED).is_ok() {
        if settings["sourceReaderSha256"] != format!("{:x}", Sha256::digest(source_html.as_bytes()))
        {
            return Err(MISMATCH.into());
        }
        group_review_passages(&doc, &parse_html_document(source_html), &language)?;
    }
    add_export_note(&doc, &model, original_name, translated, retained);
    for image in doc
        .select("img[data-papercut-asset]")
        .expect("static selector")
    {
        let mut attrs = image.attributes.borrow_mut();
        let name = attrs.get("data-papercut-asset").unwrap();
        if !crate::document_uploads::is_reader_asset_file_name(name) {
            return Err("Invalid reader image name.".into());
        }
        let path = format!("assets/{name}");
        attrs.insert("src", path);
    }
    let english = doc.to_string();
    let assets = read_asset_snapshot(&english, assets)?;
    Ok(Pair {
        original_name,
        original,
        english,
        assets,
    })
}

fn first(doc: &NodeRef, selector: &str) -> NodeRef {
    doc.select_first(selector)
        .expect("static export skeleton")
        .as_node()
        .clone()
}

/// Report draft coverage separately from the warning about unverified meaning.
fn add_export_note(
    doc: &NodeRef,
    model: &str,
    original_name: &str,
    translated: Option<u64>,
    retained: Option<u64>,
) {
    let template = parse_html_document(
        r#"<head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
        <style>
            :root { color-scheme: light dark }
            body { max-width: 48rem; margin: 2rem auto; padding-inline: 1rem; font: 1.1rem/1.6 system-ui, sans-serif; overflow-wrap: anywhere }
            img { max-width: 100%; height: auto }
            .formatting-review, .translation-note { border: 1px solid currentColor; border-radius: .45rem; padding: .85rem 1.15rem; margin-block: 1.5rem }
            .formatting-review summary { cursor: pointer }
        </style></head>
        <body><aside class="translation-note" aria-label="Translation note" lang="en"><ul></ul><p></p><a>Open Original</a></aside>"#,
    );
    let note = first(&template, "aside");
    let model = if model == super::models::catalog::HY_MT3_ID {
        super::models::catalog::HY_MT3_NAME
    } else if model == super::models::catalog::Q8_ID {
        super::models::catalog::Q8_NAME
    } else if model == super::models::catalog::SMALL_ID {
        super::models::catalog::SMALL_NAME
    } else {
        model
    };
    let facts = first(&note, "ul");
    let add_fact = |fact: String| {
        let item = first(&parse_html_document("<ul><li></li></ul>"), "li");
        item.append(NodeRef::new_text(fact));
        facts.append(item);
    };
    if let Some((name, quantization)) = model
        .rsplit_once(' ')
        .filter(|(_, q)| matches!(*q, "Q4_K_M" | "Q8_0"))
    {
        add_fact(format!("Model: {name}"));
        add_fact(format!("Quantization: {quantization}"));
    } else {
        add_fact(format!("Model: {model}"));
    }
    if let Some(n) = translated {
        add_fact(format!("Passages translated: {n}"));
    }
    if let Some(n) = retained {
        add_fact(format!("Passages kept in the original language: {n}"));
    } else if doc
        .select_first("[data-papercut-translation-review='original']")
        .is_ok()
    {
        add_fact("Some passages remain in the original language.".into());
    }
    let mut text = String::from("This machine translation may attribute an action to the wrong person or change the meaning of a sentence. The passage count shows how much of the document has a draft. A complete draft can still contain untranslated words. Compare unclear passages with the original.");
    if original_name == "source-reading-copy.txt" {
        text.push_str(" The source text is a reading copy with normalized line breaks.");
    } else if original_name == "source-reading-copy.html" {
        text.push_str(" The Markdown source is included as an HTML reading copy.");
    }
    first(&note, "p").append(NodeRef::new_text(text));
    first(&note, "a")
        .as_element()
        .unwrap()
        .attributes
        .borrow_mut()
        .insert("href", original_name.into());
    first(doc, "head").prepend(first(&template, "meta"));
    first(doc, "head").append(first(&template, "meta[name=viewport]"));
    first(doc, "head").append(first(&template, "style"));
    first(doc, "body").prepend(note);
}

fn group_review_passages(doc: &NodeRef, source: &NodeRef, language: &str) -> Result<(), String> {
    let expected = doc.select(MARKED).expect("static selector").count();
    let mut pairs = Vec::with_capacity(expected);
    let mut pending = vec![(first(doc, "body"), first(source, "body"))];
    // Walk structural siblings in lockstep before inserting any wrappers. Inline
    // children of translated paragraphs may have a completely different shape.
    while let Some((target, original)) = pending.pop() {
        let (Some(t), Some(s)) = (target.as_element(), original.as_element()) else {
            continue;
        };
        if t.name != s.name {
            continue;
        }
        if t.attributes
            .borrow()
            .get("data-papercut-formatting-review")
            .is_some()
        {
            pairs.push((target, original));
            continue;
        }
        let targets = target.children();
        let originals = original.children();
        if targets.clone().count() == originals.clone().count() {
            pending.extend(targets.zip(originals));
        }
    }
    if pairs.len() != expected {
        return Err(MISMATCH.into());
    }
    for (target, original) in pairs {
        // Keep every link target in the primary reader unique. Source hyperlinks
        // can still jump to the corresponding anchors in that primary document.
        for node in original.inclusive_descendants() {
            if let Some(el) = node.as_element() {
                let mut attrs = el.attributes.borrow_mut();
                for key in ["id", "name", "data-papercut-section"] {
                    attrs.remove(key);
                }
            }
        }
        let template = parse_html_document("<div class='formatting-review'><strong>Formatting Needs Review</strong><details><summary>View Original</summary></details></div>");
        let group = first(&template, "div");
        if target
            .as_element()
            .unwrap()
            .attributes
            .borrow()
            .get("data-papercut-formatting-review")
            == Some("simplified")
        {
            let label = first(&group, "strong");
            label.first_child().unwrap().detach();
            label.append(NodeRef::new_text("Simplified Formatting"));
        }
        let details = first(&group, "details");
        if original
            .as_element()
            .unwrap()
            .attributes
            .borrow()
            .get("lang")
            .is_none()
        {
            original
                .as_element()
                .unwrap()
                .attributes
                .borrow_mut()
                .insert("lang", language.into());
        }
        target.insert_before(group.clone());
        details.insert_before(target);
        details.append(original);
    }
    Ok(())
}

fn write_zip<W: Write + Seek>(writer: W, pair: &Pair) -> Result<(), String> {
    let mut zip = zip::ZipWriter::new(writer);
    let mut add = |name: &str, bytes: &[u8]| -> Result<(), String> {
        zip.start_file(
            name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated),
        )
        .map_err(io_error)?;
        zip.write_all(bytes).map_err(io_error)
    };
    add(pair.original_name, &pair.original)?;
    add("english.html", pair.english.as_bytes())?;
    for asset in &pair.assets {
        add(&format!("assets/{}", asset.file_name), &asset.bytes)?;
    }
    zip.finish().map_err(io_error)?;
    Ok(())
}

fn io_error(err: impl std::fmt::Display) -> String {
    format!("Could not save the translation ZIP: {err}")
}

#[cfg(test)]
pub(super) fn exported_zip<R: Runtime>(app: &tauri::AppHandle<R>, id: &str) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    write_zip(&mut bytes, &load(app, id).unwrap()).unwrap();
    bytes.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translation::{
        commands::tests::{fixture, invoke},
        source::load_reader_snapshot,
        storage::persist_rendered,
    };
    use serde_json::json;
    use std::{
        fs,
        io::{Cursor, Read},
    };

    #[test]
    fn pasted_and_imported_text_save_reopen_and_export_the_same_readable_source() {
        let (_fixture, app, window) = fixture();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.txt");
        let text = "Un chat <b>\r\nprès du lac.\r\n\r\nIl dort.";
        fs::write(&path, text).unwrap();
        let imported = invoke(
            &window,
            "document_uploads_import_paths",
            json!({"request":{"paths":[path]}}),
        )
        .unwrap();
        let pasted = invoke(
            &window,
            "document_uploads_import_pasted_text",
            json!({"request":{"title":"Notes", "text":text}}),
        )
        .unwrap();
        for doc in [&imported["imported"][0], &pasted] {
            let url = doc["url"].as_str().unwrap();
            let source = load_reader_snapshot(app.handle(), url).unwrap();
            assert_eq!(source.format, "txt");
            let request = serde_json::from_value(json!({"documentUrl":url, "sourceLanguage":"fr","targetLanguage":"en","qualityMode":"balanced","modelId":"test"})).unwrap();
            let english = source
                .view_html
                .replace("Un chat", "A cat")
                .replace("près du lac.", "near the lake.")
                .replace("Il dort.", "It sleeps.");
            let saved = persist_rendered(
                app.handle(),
                &request,
                &source,
                "test",
                "Draft".into(),
                english,
                2,
                0,
                None,
            )
            .unwrap();
            let pair = load(app.handle(), &saved.id).unwrap();
            assert_eq!(pair.original_name, "source-reading-copy.txt");
            assert_eq!(pair.original, text.replace("\r\n", "\n").as_bytes());
            assert!(pair.english.contains("A cat &lt;b&gt;"));
            assert!(pair.english.contains("It sleeps."));
            assert!(pair.english.contains("href=\"source-reading-copy.txt\""));
        }
    }

    #[test]
    fn imported_pair_keeps_exact_bytes_provenance_review_sections_and_link_targets() {
        let (_fixture, app, window) = fixture();
        let input = tempfile::tempdir().unwrap();
        let path = input.path().join("test.html");
        let raw = br##"<!doctype html><html lang=fr><script>oldScript()</script><body><p>Avant.</p><section><blockquote id=phrase onclick='bad()'>Le <b>chat</b> <a id=ref href="#note">[1]</a>.</blockquote><p id=note>Une note.</p></section></body></html>"##;
        fs::write(&path, raw).unwrap();
        let import = || {
            invoke(
                &window,
                "document_uploads_import_paths",
                json!({"request":{"paths":[path]}}),
            )
            .unwrap()
        };
        let result = import();
        let url = result["imported"][0]["url"].as_str().unwrap();
        let source = load_reader_snapshot(app.handle(), url).unwrap();
        let request = serde_json::from_value(json!({
            "documentUrl":url, "sourceLanguage":"fr", "targetLanguage":"en", "qualityMode":"balanced",
            "modelId":"historic <model>"
        })).unwrap();
        let english = source
            .view_html
            .replace("Le <b>chat</b>", "The cat")
            .replace(
                "id=\"phrase\"",
                "id=\"phrase\" data-papercut-formatting-review=\"true\"",
            );
        let saved = persist_rendered(
            app.handle(),
            &request,
            &source,
            "test",
            "Saved".into(),
            english,
            2,
            1,
            None,
        )
        .unwrap();
        let pair = load(app.handle(), &saved.id).unwrap();
        let mut output = Cursor::new(Vec::new());
        write_zip(&mut output, &pair).unwrap();
        let mut zip = zip::ZipArchive::new(output).unwrap();
        assert_eq!(zip.len(), 2);
        let mut original = vec![];
        zip.by_name("original.html")
            .unwrap()
            .read_to_end(&mut original)
            .unwrap();
        assert_eq!(original, raw);
        let mut html = String::new();
        zip.by_name("english.html")
            .unwrap()
            .read_to_string(&mut html)
            .unwrap();
        assert!(!html.contains("oldScript()") && !html.contains("onclick"));
        let doc = parse_html_document(html);
        let note = first(&doc, "body > :first-child");
        assert!(note.text_contents().contains("historic <model>"));
        assert!(note.text_contents().contains("wrong person"));
        assert!(note.text_contents().contains("original language: 1"));
        assert_eq!(
            first(&note, "a")
                .as_element()
                .unwrap()
                .attributes
                .borrow()
                .get("href"),
            Some("original.html")
        );
        for id in ["phrase", "ref", "note"] {
            assert_eq!(doc.select(&format!("#{id}")).unwrap().count(), 1);
        }
        let group = first(&doc, ".formatting-review");
        assert_eq!(
            first(&group, "strong").text_contents(),
            "Formatting Needs Review"
        );
        assert!(first(&group, "blockquote")
            .text_contents()
            .contains("The cat"));
        assert_eq!(
            first(&group, "details summary").text_contents(),
            "View Original"
        );
        assert_eq!(first(&group, "details b").text_contents(), "chat");
        assert_eq!(group.select("a[href='#note']").unwrap().count(), 2);
        let dir = upload_dir(app.handle(), &source.document_id).unwrap();
        fs::remove_file(dir.join("original-import.bin")).unwrap();
        assert_eq!(
            load(app.handle(), &saved.id).err().unwrap(),
            original::UNAVAILABLE
        );
        // Deleting an upload nulls its foreign key. Its content-addressed URL still
        // identifies the exact import after the user restores the file.
        super::super::storage::open_translation_db(app.handle())
            .unwrap()
            .execute(
                "UPDATE translated_documents SET source_document_id=NULL WHERE id=?1",
                [&saved.id],
            )
            .unwrap();
        assert_eq!(import()["failures"], json!([]));
        assert_eq!(load(app.handle(), &saved.id).unwrap().original, raw);
        fs::write(dir.join("reader.html"), "<p>Changed source.</p>").unwrap();
        assert_eq!(load(app.handle(), &saved.id).err().unwrap(), MISMATCH);
    }

    fn save_illustrated_draft(
        app: &tauri::AppHandle<tauri::test::MockRuntime>,
        window: &tauri::WebviewWindow<tauri::test::MockRuntime>,
    ) -> (
        std::path::PathBuf,
        crate::translation::source::TranslationSourceDocument,
        crate::translation::types::TranslatedDocumentInfo,
    ) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../scripts/fixtures/epub/image-diagnostics.epub");
        let result = invoke(
            window,
            "document_uploads_import_paths",
            json!({"request":{"paths":[path]}}),
        )
        .unwrap();
        let url = result["imported"][0]["url"].as_str().unwrap();
        let source = load_reader_snapshot(app, url).unwrap();
        let request = serde_json::from_value(json!({
            "documentUrl":url, "sourceLanguage":"fr", "targetLanguage":"en", "qualityMode":"balanced",
            "modelId":super::super::models::catalog::HY_MT3_ID
        })).unwrap();
        let draft = parse_html_document(&source.view_html);
        let passage = draft
            .select("p")
            .unwrap()
            .find(|p| p.text_contents().contains("Search sentinel:"))
            .unwrap();
        passage
            .attributes
            .borrow_mut()
            .insert("data-papercut-formatting-review", "true".into());
        let draft = draft
            .to_string()
            .replace("Search sentinel:", "English draft wording:");
        let saved = persist_rendered(
            app,
            &request,
            &source,
            "test",
            "English".into(),
            draft,
            1,
            0,
            None,
        )
        .unwrap();
        (path, source, saved)
    }

    #[test]
    fn matching_legacy_draft_repairs_missing_images_and_preserves_local_conflicts() {
        let (_sender_dir, sender, window) = fixture();
        let (_, _, saved) = save_illustrated_draft(sender.handle(), &window);
        let (_recipient_dir, recipient, _) = fixture();
        crate::library_transfer::test_support::verify_draft_conflicts(
            sender.handle(),
            recipient.handle(),
            &saved.id,
        );
    }

    #[test]
    fn library_export_rejects_a_draft_replaced_after_capture() {
        let (_sender_dir, sender, window) = fixture();
        let (_, _, saved) = save_illustrated_draft(sender.handle(), &window);
        crate::library_transfer::test_support::verify_draft_export_snapshot(
            sender.handle(),
            &saved.id,
        );
    }

    #[test]
    fn draft_only_transfer_keeps_reader_images_and_provenance_without_source() {
        let (_sender_dir, sender, window) = fixture();
        let (_, source, mut saved) = save_illustrated_draft(sender.handle(), &window);
        let (_recipient_dir, recipient, recipient_window) = fixture();
        crate::library_transfer::test_support::transfer_documents(
            sender.handle(),
            recipient.handle(),
            &[&saved.id],
        );
        let uploads = crate::document_uploads::list_uploads(recipient.handle()).unwrap();
        assert_eq!(uploads.len(), 1);
        assert_eq!(uploads[0].id, saved.id);
        assert!(!upload_dir(recipient.handle(), &source.document_id)
            .unwrap()
            .exists());
        let reopened = load_reader_snapshot(recipient.handle(), &saved.document_url).unwrap();
        assert!(reopened.view_html.contains("English draft wording:"));
        assert_eq!(reopened.assets.len(), 3);
        assert_eq!(reopened.assets, source.assets);
        // The source URL remains available as provenance, while the absent source cannot be retried.
        saved.retryable_originals = None;
        assert_eq!(
            invoke(&recipient_window, "translation_list_documents", json!({})).unwrap(),
            json!([saved])
        );
        assert_eq!(
            load(recipient.handle(), &saved.id).err().unwrap(),
            original::UNAVAILABLE
        );
    }

    #[test]
    fn illustrated_epub_and_draft_reopen_and_export_after_library_transfer() {
        let (_sender_dir, app, window) = fixture();
        let (path, source, saved) = save_illustrated_draft(app.handle(), &window);
        let (_recipient_dir, recipient, recipient_window) = fixture();
        crate::library_transfer::test_support::transfer_documents(
            app.handle(),
            recipient.handle(),
            &[&source.document_id, &saved.id],
        );
        assert_eq!(
            invoke(&recipient_window, "translation_list_documents", json!({})).unwrap(),
            json!([saved]),
        );
        assert_eq!(source.assets.len(), 3);
        let reopened_source =
            load_reader_snapshot(recipient.handle(), &source.document_url).unwrap();
        assert_eq!(reopened_source.view_html, source.view_html);
        assert_eq!(reopened_source.assets, source.assets);
        let reopened_draft = load_reader_snapshot(recipient.handle(), &saved.document_url).unwrap();
        assert!(reopened_draft.view_html.contains("English draft wording:"));
        assert_eq!(reopened_draft.assets, source.assets);
        let pair = load(recipient.handle(), &saved.id).unwrap();
        let mut output = Cursor::new(Vec::new());
        write_zip(&mut output, &pair).unwrap();
        let mut zip = zip::ZipArchive::new(output).unwrap();
        let mut bytes = Vec::new();
        zip.by_name("original.epub")
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(bytes, fs::read(path).unwrap());
        let mut html = String::new();
        zip.by_name("english.html")
            .unwrap()
            .read_to_string(&mut html)
            .unwrap();
        let doc = parse_html_document(html);
        let review = first(&doc, ".formatting-review");
        assert!(first(&review, "p")
            .text_contents()
            .contains("English draft wording:"));
        assert!(first(&review, "details p")
            .text_contents()
            .contains("Search sentinel:"));
        assert!(doc.select_first("aside a[href='original.epub']").is_ok());
        let facts: Vec<_> = doc
            .select("aside li")
            .unwrap()
            .map(|li| li.text_contents())
            .collect();
        assert!(facts.contains(&"Model: Hy-MT3 7B".into()));
        assert!(facts.contains(&"Quantization: Q4_K_M".into()));
        assert_eq!(pair.assets.as_slice(), source.assets.as_slice());
        for img in doc.select("img[data-papercut-asset]").unwrap() {
            let attrs = img.attributes.borrow();
            let name = attrs.get("src").unwrap();
            let asset = pair
                .assets
                .iter()
                .find(|a| Some(a.file_name.as_str()) == name.strip_prefix("assets/"))
                .unwrap();
            bytes.clear();
            zip.by_name(name).unwrap().read_to_end(&mut bytes).unwrap();
            assert_eq!(bytes, asset.bytes);
        }
    }

    #[test]
    fn pairs_marked_paragraph_inside_an_unmarked_quote() {
        for (marker, label) in [
            ("true", "Formatting Needs Review"),
            ("simplified", "Simplified Formatting"),
        ] {
            let doc = parse_html_document(format!("<blockquote><p data-papercut-formatting-review='{marker}'>English</p></blockquote>"));
            let source = parse_html_document("<blockquote><p>Original</p></blockquote>");
            group_review_passages(&doc, &source, "fr").unwrap();
            let review = first(&doc, "blockquote > .formatting-review");
            assert_eq!(first(&review, "strong").text_contents(), label);
            assert_eq!(first(&review, "details p").text_contents(), "Original");
        }
    }

    #[test]
    fn mismatched_review_path_refuses_to_pair_an_unrelated_paragraph() {
        let doc = parse_html_document(
            "<section><p data-papercut-formatting-review='true'>English</p></section>",
        );
        assert_eq!(
            group_review_passages(&doc, &parse_html_document("<p>Other</p>"), "fr").unwrap_err(),
            MISMATCH
        );
    }
}
