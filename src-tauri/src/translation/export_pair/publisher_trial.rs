//! Offline article replay using the same importer, saved reader and ZIP writer as desktop.
use super::*;
use crate::document_uploads::{import_html_with_parser, prepare_html_document};
use crate::translation::{
    commands::tests::fixture, html::publisher_markup, source::load_reader_snapshot,
    storage::persist_rendered,
};
use std::{
    fs,
    io::{Cursor, Read},
};
use tauri::Url;

fn links(html: &str) -> Vec<(String, Option<String>)> {
    parse_html_document(html)
        .select("a")
        .unwrap()
        .map(|a| {
            (
                a.text_contents(),
                a.attributes.borrow().get("href").map(str::to_owned),
            )
        })
        .collect()
}

#[test]
#[ignore = "requires the two frozen complete publisher pages"]
fn article_publisher_import_reopen_export() {
    let root = std::path::PathBuf::from(std::env::var_os("PAPERCUT_ARTICLE_LINK_DIR").unwrap());
    for (lang, page, hash, inventory_hash) in [
        (
            "es",
            "appendix",
            "72494b7eeea675c99705142ff25965755dba8ef92b6548bbf925864bd70f9d2f",
            "f78c28a51837017dcd217c7fe60fe9a78772bb5fff8f7bfd8f008e720a10e4ab",
        ),
        (
            "fr",
            "venv",
            "984f6b8d5ccd1f4fd042af32bb549e05e3881a41985ecf1f08a1b0725fb30385",
            "c8405352f8a005670d929a5baef45dcee731cb865275faced776a4710c7f9367",
        ),
    ] {
        let path = root.join(format!("{lang}.html"));
        let raw = fs::read(&path).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&raw)), hash);
        let publisher = Url::parse(&format!(
            "https://docs.python.org/{lang}/3.13/tutorial/{page}.html"
        ))
        .unwrap();
        let mirror =
            Url::parse(&format!("http://127.0.0.1:19863/mirror/{lang}/{page}.html")).unwrap();
        let mut inventory = Sha256::new();
        let copies = tempfile::tempdir().unwrap();
        let mirror_path = copies.path().join(format!("{page}.html"));
        fs::copy(&path, &mirror_path).unwrap();
        for initial in [None, Some(&publisher), Some(&mirror)] {
            let (_dir, app, _) = fixture();
            let import = |base: Option<&Url>| {
                let file = if base == Some(&mirror) {
                    &mirror_path
                } else {
                    &path
                };
                import_html_with_parser(app.handle(), file.clone().into(), None, &mut |_| {}, |s| {
                    match base {
                        None => prepare_html_document(s),
                        Some(_) => prepare_html_document(&publisher_markup(s, base).to_string()),
                    }
                })
                .unwrap()
            };
            let first = import(initial);
            let source = load_reader_snapshot(app.handle(), &first.url).unwrap();
            let expected = links(&source.view_html);
            for next in [Some(&mirror), Some(&publisher), None] {
                let again = import(next);
                assert_eq!(again.id, first.id);
                let reopened = load_reader_snapshot(app.handle(), &again.url).unwrap();
                assert_eq!(links(&reopened.view_html), expected);
            }
            // A retained-source draft isolates link persistence from model wording.
            let request = serde_json::from_value(serde_json::json!({
                "documentUrl":first.url, "sourceLanguage":lang, "targetLanguage":"en",
                "qualityMode":"balanced", "modelId":"link-trial"
            }))
            .unwrap();
            let saved = persist_rendered(
                app.handle(),
                &request,
                &source,
                "links",
                "Links".into(),
                source.view_html.clone(),
                0,
                first.sections,
                None,
            )
            .unwrap();
            let reopened =
                load_reader_snapshot(app.handle(), &format!("/uploads/{}.html", saved.id)).unwrap();
            assert_eq!(links(&reopened.view_html), expected);
            let pair = load(app.handle(), &saved.id).unwrap();
            let mut out = Cursor::new(Vec::new());
            write_zip(&mut out, &pair).unwrap();
            let mut zip = zip::ZipArchive::new(out).unwrap();
            let mut original = Vec::new();
            zip.by_name("original.html")
                .unwrap()
                .read_to_end(&mut original)
                .unwrap();
            assert_eq!(original, raw);
            let mut english = String::new();
            zip.by_name("english.html")
                .unwrap()
                .read_to_string(&mut english)
                .unwrap();
            let exported = links(&english);
            assert_eq!(
                exported[0],
                (
                    "Open Complete Original".into(),
                    Some("original.html".into())
                )
            );
            assert_eq!(&exported[1..], expected);
            // The independent inventory uses lxml in source order and urllib.parse.urljoin.
            for (label, href) in &expected {
                inventory.update(label.split_whitespace().collect::<Vec<_>>().join(" "));
                inventory.update([0]);
                inventory.update(href.as_deref().unwrap_or(""));
                inventory.update([0]);
            }
            let doc = parse_html_document(english);
            let anchors: std::collections::HashSet<_> = doc
                .select("[id], [name]")
                .unwrap()
                .flat_map(|node| {
                    let attrs = node.attributes.borrow();
                    ["id", "name"]
                        .into_iter()
                        .filter_map(|key| attrs.get(key).map(str::to_owned))
                        .collect::<Vec<_>>()
                })
                .collect();
            let missing: Vec<_> = expected
                .iter()
                .filter_map(|(_, href)| href.as_deref()?.strip_prefix('#'))
                .filter(|id| !id.is_empty() && !anchors.contains(*id))
                .collect();
            assert!(
                missing.is_empty(),
                "{lang} {initial:?} unmatched fragments {missing:?}"
            );
        }
        assert_eq!(format!("{:x}", inventory.finalize()), inventory_hash);
    }
}
