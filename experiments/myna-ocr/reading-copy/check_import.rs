// Included only in the isolated Papercut source copy used by check_import.sh.
use std::fs;
use std::path::{Path, PathBuf};

use kuchikiki::{parse_html, traits::TendrilSink};
use tauri_plugin_fs::FilePath;

use crate::document_uploads::{batch, original, DocumentUploadState};

#[test]
fn myna_stage4_imports_reading_copies() {
    let examples = PathBuf::from(std::env::var_os("MYNA_COPY_EXAMPLES").unwrap());
    let library = tempfile::tempdir_in(&examples).unwrap();
    let mut context = tauri::test::mock_context(tauri::test::noop_assets());
    context.config_mut().identifier = library.path().to_str().unwrap().to_owned();
    let app = tauri::test::mock_builder()
        .plugin(tauri_plugin_fs::init())
        .build(context)
        .unwrap();
    let app = app.handle();
    let upload = |path: &Path| {
        let state = DocumentUploadState::default();
        let result = batch::import_paths(
            app.clone(),
            state.begin_batch().unwrap(),
            vec![FilePath::Path(path.to_path_buf())],
        )
        .unwrap();
        assert!(
            result.failures.is_empty(),
            "{}",
            serde_json::to_string(&result.failures).unwrap()
        );
        result
    };
    let read = |url: &str| {
        super::get_source(
            app,
            super::UploadedDocumentSourceRequest {
                document_url: url.into(),
            },
            false,
        )
        .unwrap()
    };
    let mut count = 0;
    for entry in fs::read_dir(&examples).unwrap() {
        let directory = entry.unwrap().path();
        let path = directory.join("reading.html");
        if !path.is_file() {
            continue;
        }
        let result = upload(&path);
        assert_eq!(result.imported.len(), 1);
        let document = &result.imported[0];
        assert_eq!(document.format, "html");
        assert!(document.sections > 0);
        let stored = super::upload_dir(app, &document.id).unwrap();
        assert_eq!(
            original::read(&stored, &document.id, "html").unwrap(),
            fs::read(&path).unwrap()
        );
        let source = read(&document.url);
        assert!(source.asset_paths.is_empty()); // PNGs travel in the HTML body.
        assert!(super::has_complete_section_locators(
            &source.html,
            document.sections
        ));
        let dom = parse_html().one(source.html.clone()).document_node;
        assert!(dom.select_first("style, script, iframe, svg").is_err());
        let anchors = dom
            .select("a[href]")
            .unwrap()
            .map(|node| {
                let attrs = node.attributes.borrow();
                let href = attrs.get("href").unwrap().to_owned();
                let id = href.strip_prefix('#').unwrap();
                assert!(dom.select_first(&format!("#{id}")).is_ok(), "{href}");
                href
            })
            .collect::<Vec<_>>();
        assert!(anchors.iter().any(|href| href.starts_with("#source-page-")));
        let image_count = dom
            .select("img")
            .unwrap()
            .map(|node| {
                let attrs = node.attributes.borrow();
                assert!(attrs
                    .get("src")
                    .unwrap()
                    .starts_with("data:image/png;base64,"));
                assert!(!attrs.get("alt").unwrap().is_empty());
            })
            .count();
        assert!(image_count > 0);
        assert!(dom.select_first("article, main").is_ok());
        let duplicate = upload(&path);
        assert_eq!(duplicate.already_in_library, vec!["reading.html"]);
        assert_eq!(duplicate.imported[0].id, document.id);
        assert_eq!(read(&document.url).html, source.html);

        let exported = directory.join("papercut.html");
        fs::write(&exported, &source.html).unwrap();
        let portable = upload(&exported);
        let reopened = read(&portable.imported[0].url);
        let reopened_dom = parse_html().one(reopened.html.clone()).document_node;
        assert_eq!(reopened_dom.text_contents(), dom.text_contents());
        assert_eq!(reopened_dom.select("img").unwrap().count(), image_count);
        assert_eq!(
            reopened_dom.select("a[href]").unwrap().count(),
            anchors.len()
        );

        fs::write(
            directory.join("import-check.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "url": document.url, "sections": document.sections,
                "anchors": anchors, "images": image_count,
                "reimported_sanitized_html": true,
                "exact_import_bytes_retained": true
            }))
            .unwrap(),
        )
        .unwrap();
        count += 1;
    }
    assert!(count > 0, "pass a directory containing generated examples");

    // Neither a relative filesystem URL nor attacker HTML can be smuggled
    // through the ordinary import/read path used for these copies.
    let control = library.path().join("calibration.html");
    fs::write(
        &control,
        r##"<!doctype html><html lang="en"><body><main>
       <p>Visible calibration text. <a href="source.pdf#page=1">Local PDF</a></p>
       <p id="ok" onclick="alert(1)"><a href="#ok">Internal</a></p>
       <img src="https://unreachable.invalid/pixel"><script>alert(1)</script>
       </main></body></html>"##,
    )
    .unwrap();
    let unsafe_import = upload(&control);
    let unsafe_reader = read(&unsafe_import.imported[0].url);
    assert!(!unsafe_reader.html.contains("source.pdf"));
    assert!(!unsafe_reader.html.contains("unreachable.invalid"));
    assert!(!unsafe_reader.html.contains("onclick="));
    assert!(!unsafe_reader.html.contains("<script"));
    assert!(unsafe_reader.html.contains("href=\"#ok\""));
    println!("Imported and reimported {count} reading copies through Papercut's normal path.");
}
