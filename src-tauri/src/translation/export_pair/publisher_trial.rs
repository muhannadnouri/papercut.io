//! Offline article replay using the same importer, saved reader and ZIP writer as desktop.
use super::*;
use crate::document_uploads::{import_html_with_parser, prepare_html_document, source_upload_id};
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

fn check_archive(pair: &Pair, raw: &[u8], expected: &[(String, Option<String>)]) -> String {
    let mut out = Cursor::new(Vec::new());
    write_zip(&mut out, pair).unwrap();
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
    english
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
                import_html_with_parser(
                    app.handle(),
                    file.clone().into(),
                    None,
                    &mut |_| {},
                    source_upload_id,
                    |s| match base {
                        None => prepare_html_document(s),
                        Some(_) => prepare_html_document(&publisher_markup(s, base).to_string()),
                    },
                )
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
            let english = check_archive(&pair, &raw, &expected);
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

// The reader identity binds the exact page to the unchanged content checksum.
// The trial manifest lives only in an isolated library; it models persistent metadata.
fn edition_id(checksum: &str, page: &Url) -> String {
    let mut hash = Sha256::new();
    hash.update(b"html-publisher-v1\0");
    hash.update(checksum.as_bytes());
    hash.update([0]);
    hash.update(page.as_str().as_bytes());
    format!("{:x}", hash.finalize())
}

fn edition_original(dir: &std::path::Path, id: &str, format: &str) -> Result<Vec<u8>, String> {
    let manifest = fs::read(dir.join("trial-edition.json")).map_err(|_| original::UNAVAILABLE)?;
    let (checksum, page): (String, String) =
        serde_json::from_slice(&manifest).map_err(|_| original::UNAVAILABLE)?;
    let page = Url::parse(&page).map_err(|_| original::UNAVAILABLE)?;
    if edition_id(&checksum, &page) != id {
        return Err(original::UNAVAILABLE.into());
    }
    original::read(dir, &checksum, format)
}

fn check_edition_drafts(raw: &[u8], lang: &str, page: &Url, mirror: &Url, relative: usize) {
    let (_library, app, _) = fixture();
    let app = app.handle();
    let files = tempfile::tempdir().unwrap();
    let input = files.path().join("article.html");
    fs::write(&input, raw).unwrap();
    let import = |base: Option<&Url>| {
        import_html_with_parser(
            app,
            input.clone().into(),
            None,
            &mut |_| {},
            |bytes| {
                let checksum = source_upload_id(bytes);
                base.map_or_else(|| checksum.clone(), |url| edition_id(&checksum, url))
            },
            |html| match base {
                None => prepare_html_document(html),
                Some(url) => prepare_html_document(&publisher_markup(html, Some(url)).to_string()),
            },
        )
        .unwrap()
    };
    let mut drafts = Vec::new();
    let mut edition_dirs = Vec::new();
    for base in [None, Some(page), Some(mirror)] {
        let source = import(base);
        let dir = upload_dir(app, &source.id).unwrap();
        if let Some(url) = base {
            fs::write(
                dir.join("trial-edition.json"),
                serde_json::to_vec(&(source_upload_id(raw), url.as_str())).unwrap(),
            )
            .unwrap();
            edition_dirs.push(dir.clone());
        } else {
            // The later URL association must also work from the verified library original.
            let stored = original::read(&dir, &source.id, "html").unwrap();
            fs::write(&input, stored).unwrap();
        }
        let reader = load_reader_snapshot(app, &source.url).unwrap();
        let expected = links(&reader.view_html);
        let request = serde_json::from_value(serde_json::json!({
            "documentUrl":source.url, "sourceLanguage":lang, "targetLanguage":"en",
            "qualityMode":"balanced", "modelId":"link-trial"
        }))
        .unwrap();
        let saved = persist_rendered(
            app,
            &request,
            &reader,
            "links",
            "Links".into(),
            reader.view_html.clone(),
            0,
            source.sections,
            None,
        )
        .unwrap();
        for (other_url, other_id, _, _) in &drafts {
            assert_ne!(&source.url, other_url);
            assert_ne!(&saved.id, other_id);
        }
        drafts.push((source.url, saved.id, expected, base));
    }
    let plain = &drafts[0].2;
    let publisher = &drafts[1].2;
    let alternate = &drafts[2].2;
    assert_eq!(plain.len(), publisher.len());
    assert_eq!(plain.len(), alternate.len());
    let mut changed = 0;
    for ((local, known), other) in plain.iter().zip(publisher).zip(alternate) {
        assert_eq!(local.0, known.0);
        assert_eq!(local.0, other.0);
        if local.1 != known.1 {
            assert!(local.1.is_none() && known.1.is_some() && other.1.is_some());
            assert_ne!(known.1, other.1);
            changed += 1;
        } else {
            assert_eq!(local.1, other.1);
        }
    }
    assert_eq!(changed, relative);
    for (source_url, id, expected, base) in drafts.iter().rev() {
        assert_eq!(&import(*base).url, source_url);
        for url in [source_url.clone(), format!("/uploads/{id}.html")] {
            assert_eq!(
                &links(&load_reader_snapshot(app, &url).unwrap().view_html),
                expected
            );
        }
        let pair = if base.is_some() {
            load_with_original(app, id, edition_original)
        } else {
            load(app, id)
        }
        .unwrap();
        check_archive(&pair, raw, expected);
    }
    // Swapping two valid manifests must fail even though both originals have identical bytes.
    let manifest = "trial-edition.json";
    fs::copy(
        edition_dirs[1].join(manifest),
        edition_dirs[0].join(manifest),
    )
    .unwrap();
    assert_eq!(
        load_with_original(app, &drafts[1].1, edition_original)
            .err()
            .unwrap(),
        original::UNAVAILABLE
    );
    fs::write(edition_dirs[1].join("original-import.bin"), b"changed").unwrap();
    assert_eq!(
        load_with_original(app, &drafts[2].1, edition_original)
            .err()
            .unwrap(),
        original::UNAVAILABLE
    );
    assert_eq!(load(app, &drafts[0].1).unwrap().original, raw);
}

#[test]
fn same_host_editions_preserve_the_first_saved_draft() {
    check_edition_drafts(br##"<p>Voir <a href="notes.html">les notes</a> et <a href="#ici">ici</a>.</p><p id="ici">Fin.</p>"##,
        "fr",&Url::parse("https://example.org/books/one.html").unwrap(),
        &Url::parse("https://example.org/archive/one.html").unwrap(),1);
}

#[test]
#[ignore = "requires the two frozen complete publisher pages"]
fn replay_separate_publisher_editions() {
    let root = std::path::PathBuf::from(std::env::var_os("PAPERCUT_ARTICLE_LINK_DIR").unwrap());
    for (lang, page, relative) in [("es", "appendix", 37), ("fr", "venv", 29)] {
        check_edition_drafts(
            &fs::read(root.join(format!("{lang}.html"))).unwrap(),
            lang,
            &Url::parse(&format!(
                "https://docs.python.org/{lang}/3.13/tutorial/{page}.html"
            ))
            .unwrap(),
            &Url::parse(&format!("http://127.0.0.1:19863/mirror/{lang}/{page}.html")).unwrap(),
            relative,
        );
    }
}
