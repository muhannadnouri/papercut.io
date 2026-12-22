use super::*;
use serde::Deserialize;
use std::{fs, path::PathBuf};

#[test]
fn ctc_merges_repeats_but_keeps_symbols_separated_by_blank() {
    let confidence = [0.3, 0.4, 0.9, 0.1, 0.8, 0.7];
    let decoded = collapse(&[0, 2, 2, 0, 2, 3], &confidence, 4.0);
    assert_eq!(
        decoded
            .iter()
            .map(|glyph| (glyph.class_id, glyph.x, glyph.confidence))
            .collect::<Vec<_>>(),
        [(2, 6.0, 0.4), (2, 18.0, 0.8), (3, 22.0, 0.7)]
    );
}

#[derive(Deserialize)]
struct Reference {
    detector: Vec<DetectorCase>,
    readers: Vec<ReaderCase>,
}

#[derive(Deserialize)]
struct DetectorCase {
    name: String,
    height: usize,
    width: usize,
    lines: Vec<detector::DetectedLine>,
    source_width: u32,
    source_height: u32,
    strip_width: usize,
    strip_line: detector::DetectedLine,
}

#[derive(Deserialize)]
struct ReaderCase {
    graph: String,
    widths: Vec<usize>,
    height: usize,
    styles: Vec<f32>,
    expected: Vec<Vec<Glyph>>,
}

fn floats(path: &Path) -> Vec<f32> {
    let bytes = fs::read(path).unwrap();
    assert_eq!(bytes.len() % 4, 0, "{}", path.display());
    bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect()
}

#[test]
#[ignore = "requires the pinned local Myna snapshot and generated Python fallback tensors"]
fn matches_python_detector_and_all_line_readers() {
    let models = PathBuf::from(std::env::var_os("PAPERCUT_MYNA_MODELS").unwrap());
    let reference = PathBuf::from(std::env::var_os("PAPERCUT_MYNA_REFERENCE").unwrap());
    let cases: Reference =
        serde_json::from_slice(&fs::read(reference.join("reference.json")).unwrap()).unwrap();
    assert!(!cases.detector.is_empty());
    assert_eq!(cases.readers.len(), 8);

    let mut detector = Detector::load(&models).unwrap();
    let mut strips = Vec::new();
    for case in cases.detector {
        let ink = floats(&reference.join(format!("{}.input.f32", case.name)));
        let maps = detector.infer(case.height, case.width, ink).unwrap();
        let expected = floats(&reference.join(format!("{}.output.f32", case.name)));
        assert_eq!(maps.len(), expected.len(), "{}", case.name);
        let max_diff = maps
            .iter()
            .zip(expected)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        // Raw detector maps are logits and offsets, whose scale varies by channel.
        assert!(
            max_diff < 0.001,
            "{} detector max error {max_diff}",
            case.name
        );
        let lines = detector::decode(&maps, case.height / 2, case.width / 2).unwrap();
        assert_eq!(lines.len(), case.lines.len(), "{}", case.name);
        let mut delta = 0.0_f32;
        for (actual, expected) in lines.iter().zip(case.lines) {
            assert_eq!(actual.centre.len(), expected.centre.len(), "{}", case.name);
            for (a, b) in actual.centre.iter().zip(expected.centre) {
                delta = delta.max((a[0] - b[0]).abs()).max((a[1] - b[1]).abs());
            }
            assert!(
                (actual.height - expected.height).abs() < 0.001,
                "{}",
                case.name
            );
            assert!(
                (actual.score - expected.score).abs() < 0.001,
                "{}",
                case.name
            );
        }
        assert!(
            delta < 0.001,
            "{} detector geometry max error {delta}",
            case.name
        );
        println!(
            "{} {} detector values (max error {max_diff:.8}), {} lines (max geometry error {delta:.8} px)",
            case.name,
            maps.len(),
            lines.len()
        );
        let gray = image::GrayImage::from_raw(
            case.source_width,
            case.source_height,
            fs::read(reference.join(format!("{}.gray.u8", case.name))).unwrap(),
        )
        .unwrap();
        let strip = crop::line_ink(&gray, &case.strip_line.centre, case.strip_line.height).unwrap();
        let expected = floats(&reference.join(format!("{}.strip.f32", case.name)));
        assert_eq!(strip.width, case.strip_width);
        assert_eq!(strip.pixels.len(), expected.len());
        let error = strip
            .pixels
            .iter()
            .zip(expected)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(
            error < 1e-6,
            "{} normalized strip max error {error}",
            case.name
        );
        println!(
            "{} {} normalized strip pixels (max error {error:.8})",
            case.name,
            strip.pixels.len()
        );
        strips.push(strip);
    }
    drop(detector);

    for case in cases.readers {
        let mut reader = LineReader::load(&models, &case.graph).unwrap();
        let buffer = floats(&reference.join(format!("{}.input.f32", case.graph)));
        let mut offset = 0;
        assert_eq!(strips.len(), case.widths.len());
        let mut crop_error = 0.0_f32;
        let crops: Vec<_> = strips
            .iter()
            .zip(case.widths)
            .map(|(strip, width)| {
                let crop = strip.resize(case.height);
                assert_eq!(crop.width, width);
                let end = offset + width * case.height;
                for (actual, expected) in crop.ink.iter().zip(&buffer[offset..end]) {
                    crop_error = crop_error.max((actual - expected).abs());
                }
                offset = end;
                crop
            })
            .collect();
        assert_eq!(offset, buffer.len());
        assert!(
            crop_error < 0.0001,
            "{} resized crop max error {crop_error}",
            case.graph
        );
        let glyphs = reader.infer(&crops, &case.styles).unwrap();
        assert_eq!(glyphs.len(), case.expected.len());
        let mut total = 0;
        let mut max_diff: f32 = 0.0;
        for (line, expected) in glyphs.iter().zip(case.expected) {
            assert_eq!(line.len(), expected.len(), "{}", case.graph);
            total += line.len();
            for (actual, expected) in line.iter().zip(expected) {
                assert_eq!(actual.class_id, expected.class_id, "{}", case.graph);
                assert_eq!(actual.x, expected.x, "{}", case.graph);
                max_diff = max_diff.max((actual.confidence - expected.confidence).abs());
            }
        }
        assert!(total > 0);
        assert!(
            max_diff < 0.001,
            "{} reader max error {max_diff}",
            case.graph
        );
        println!(
            "{} {total} glyph classes and positions, maximum crop error {crop_error:.8}, confidence error {max_diff:.8}",
            case.graph
        );
    }
}

#[derive(Deserialize)]
struct BrowserPdfs {
    documents: Vec<BrowserPdf>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrowserPdf {
    id: String,
    native_pages: Vec<super::super::PageTextLayer>,
}

#[derive(Deserialize)]
struct BrowserRasters {
    pages: Vec<RasterPage>,
}

#[derive(Deserialize)]
struct RasterPage {
    id: String,
    index: usize,
    raster: PathBuf,
    raster_sha256: String,
    text_visibility: page::TextVisibility,
}

#[test]
#[ignore = "requires the pinned local Myna models and full PDF.js corpus capture"]
fn recognize_full_corpus_pdfs() {
    use crate::document_export::pdf::write_reading_copy;
    use sha2::{Digest, Sha256};
    use std::collections::BTreeMap;
    use std::io::Read;
    let models = PathBuf::from(std::env::var_os("PAPERCUT_MYNA_MODELS").unwrap());
    let input = PathBuf::from(std::env::var_os("PAPERCUT_MYNA_PDF_CAPTURE").unwrap());
    let corpus = PathBuf::from(std::env::var_os("PAPERCUT_MYNA_PDF_CORPUS").unwrap());
    let pdfs: BrowserPdfs =
        serde_json::from_slice(&fs::read(input.join("browser-pdf.json")).unwrap()).unwrap();
    let rasters: BrowserRasters =
        serde_json::from_slice(&fs::read(input.join("browser-rasters.json")).unwrap()).unwrap();
    assert_eq!(
        rasters.pages.len(),
        pdfs.documents
            .iter()
            .map(|pdf| pdf.native_pages.len())
            .sum::<usize>(),
        "full-PDF comparison requires every page with an imported text layer"
    );
    let model_cache = tempfile::tempdir().unwrap();
    let installed = model_cache.path().join("installed");
    models::install_from_fixture(&installed, &models).unwrap();
    let mut worker = models::load(&installed, || Ok(())).unwrap();
    check_native_command_flow(&models, &input, &corpus);
    let started = std::time::Instant::now();
    let mut results = Vec::new();
    let mut documents = BTreeMap::<String, Vec<_>>::new();
    for page in rasters.pages {
        let native = &pdfs
            .documents
            .iter()
            .find(|doc| doc.id == page.id)
            .unwrap()
            .native_pages[page.index];
        assert_eq!(native.page_index as usize, page.index);
        assert!(page.raster.starts_with("rasters"));
        let bytes = fs::read(input.join(&page.raster)).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), page.raster_sha256);
        let raster = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).unwrap();
        let recognized =
            worker.recognize(&raster.to_luma8(), native, page.text_visibility, || Ok(()));
        println!(
            "{} page {} lines {:?}",
            page.id,
            page.index + 1,
            recognized.as_ref().map(|(lines, _, _, _)| lines.len())
        );
        let (lines, structured, error) = match recognized {
            Ok((lines, rotation, deskewed, _)) => {
                assert!(lines
                    .iter()
                    .filter(|line| line.source == "ocr")
                    .all(|line| {
                        let [x0, y0, x1, y1] = line.bounds;
                        0.0 <= x0
                            && x0 < x1
                            && x1 <= native.width
                            && 0.0 <= y0
                            && y0 < y1
                            && y1 <= native.height
                    }));
                let (ordered, structured, _) = layout::analyze(
                    &lines,
                    deskewed,
                    (rotation == 0).then_some((&raster, native.width, native.height)),
                );
                (serde_json::to_value(ordered).unwrap(), structured, None)
            }
            Err(error) => (serde_json::Value::Null, Vec::new(), Some(error.to_string())),
        };
        documents.entry(page.id.clone()).or_default().push((
            page.index,
            structured,
            error.is_some(),
        ));
        results.push(
            serde_json::json!({"id": page.id, "index": page.index, "lines": lines, "error": error, "text_visibility": page.text_visibility}),
        );
    }
    let recognition_seconds = started.elapsed().as_secs_f64();
    let exports = input.join("structured");
    fs::create_dir_all(&exports).unwrap();
    for (fixture, mut pages) in documents {
        assert!(fixture.bytes().all(|c| c.is_ascii_lowercase() || c == b'-'));
        pages.sort_by_key(|(index, _, _)| *index);
        let path = exports.join(format!("{fixture}.zip"));
        let mut original =
            fs::File::open(corpus.join("pdf").join(format!("{fixture}.pdf"))).unwrap();
        let partial = pages.iter().any(|(_, _, error)| *error);
        let structured = pages.into_iter().map(|(_, layout, _)| layout);
        write_reading_copy(
            fs::File::create(&path).unwrap(),
            &fixture,
            partial,
            structured,
            &mut original,
        )
        .unwrap();
        if matches!(
            fixture.as_str(),
            "academic-columns"
                | "east-pier"
                | "english-operations-scan"
                | "english-operations"
                | "english-phone-simulated"
        ) {
            let mut archive = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
            let mut html = String::new();
            archive
                .by_name("reading.html")
                .unwrap()
                .read_to_string(&mut html)
                .unwrap();
            match fixture.as_str() {
                "academic-columns" => {
                    assert!(html.contains(r#"dir="auto">1. Methods</h4>"#), "{html}");
                    let methods_end = html
                        .find("equipment fault.")
                        .expect("complete first column");
                    let results = html
                        .find(r#"dir="auto">2. Results</h4>"#)
                        .expect("results heading");
                    assert!(methods_end < results, "{html}");
                    assert!(html[results..].contains("departure interval"));
                }
                "english-phone-simulated" => {
                    assert!(html.contains(r#"rowspan="2">Site</th>"#), "{html}");
                    assert!(
                        html.contains("<td dir=\"auto\">North Pier</td>\n<td dir=\"auto\">18</td>\n<td dir=\"auto\">24</td>"),
                        "{html}"
                    );
                    assert!(
                        html.contains("<td dir=\"auto\">East Steps</td>\n<td dir=\"auto\">11</td>\n<td dir=\"auto\">16</td>"),
                        "{html}"
                    );
                }
                "east-pier" => assert!(
                    html.contains(r#"dir="auto">East Pier at Dawn</h4>"#),
                    "{html}"
                ),
                _ => {
                    assert!(html.contains("<figure "));
                    assert!(html.contains(r#"href="original.pdf#page=2" data-papercut-pdf-link="#));
                    assert!(html.contains(r#"<img src="data:image/jpeg;base64,"#));
                    assert!(html.contains(r#"<figcaption dir="auto">Figure 1. Water rose across the shift.</figcaption>"#));
                    if fixture == "english-operations-scan" {
                        assert!(html.contains("<table "), "{html}");
                        assert!(
                            html.contains(r#"<th scope="col" dir="auto">Dawn</th>"#),
                            "{html}"
                        );
                        assert!(html.contains(r#"rowspan="2">Site</th>"#));
                        assert!(html.contains(r#"colspan="2">Water level (cm)</th>"#));
                        assert!(html.contains("<li>Record the seal number.</li>"));
                    }
                }
            }
        }
    }
    let summary = serde_json::json!({"pages": results, "seconds": recognition_seconds});
    fs::write(
        input.join("native-pdf-pages.json"),
        serde_json::to_vec_pretty(&summary).unwrap(),
    )
    .unwrap();
}

fn check_native_command_flow(
    models_path: &std::path::Path,
    input: &std::path::Path,
    corpus: &std::path::Path,
) {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use serde_json::{json, Value};
    use tauri::Manager;
    use tauri_plugin_fs::FilePath;

    let dir = tempfile::tempdir().unwrap();
    let mut context = tauri::test::mock_context(tauri::test::noop_assets());
    context.config_mut().identifier = dir.path().join("profile").to_str().unwrap().into();
    let app = tauri::test::mock_builder()
        .manage(MynaState::default())
        .plugin(tauri_plugin_fs::init())
        .invoke_handler(tauri::generate_handler![
            myna_ocr_status,
            myna_ocr_start,
            myna_ocr_recognize,
            myna_ocr_close,
            myna_ocr_remove,
            crate::document_uploads::commands::document_uploads_store_pdf_page_text,
            crate::document_uploads::commands::document_uploads_finalize_pdf,
        ])
        .build(context)
        .unwrap();
    let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .data_directory(dir.path().to_owned())
        .build()
        .unwrap();
    let invoke = |cmd: &str, body: Value| -> Result<Value, Value> {
        tauri::test::get_ipc_response(
            &window,
            tauri::webview::InvokeRequest {
                cmd: cmd.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: if cfg!(any(windows, target_os = "android")) {
                    "http://tauri.localhost"
                } else {
                    "tauri://localhost"
                }
                .parse()
                .unwrap(),
                body: tauri::ipc::InvokeBody::Json(body),
                headers: Default::default(),
                invoke_key: tauri::test::INVOKE_KEY.into(),
            },
        )
        .map(|body| body.deserialize().unwrap())
    };
    let status = invoke("myna_ocr_status", json!({})).unwrap();
    assert_eq!(status["installed"], false);
    let installed = app
        .path()
        .app_local_data_dir()
        .unwrap()
        .join("models")
        .join("myna-ocr")
        .join(models::REVISION);
    let staging = installed.with_extension("installing");
    fs::create_dir_all(&staging).unwrap();
    let checkpoint = staging.join("det.onnx");
    fs::copy(models_path.join("det.onnx"), &checkpoint).unwrap();
    fs::File::open(&checkpoint)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(60))
        .unwrap();
    let checkpoint_time = fs::metadata(checkpoint).unwrap().modified().unwrap();
    let status = invoke("myna_ocr_status", json!({})).unwrap();
    assert_eq!(status["downloadPending"], true);
    models::install_from_fixture(&installed, models_path).unwrap();
    assert_eq!(
        invoke("myna_ocr_status", json!({})).unwrap()["installed"],
        true
    );

    assert_eq!(
        fs::metadata(installed.join("det.onnx"))
            .unwrap()
            .modified()
            .unwrap(),
        checkpoint_time,
        "resume should retain verified files"
    );

    // Damage a file without changing its size. The model row must expose repair.
    let path = installed.join("det.onnx");
    let mut damaged = fs::read(&path).unwrap();
    damaged[0] ^= 1;
    fs::write(path, damaged).unwrap();
    let status = invoke("myna_ocr_status", json!({})).unwrap();
    assert_eq!(status["installed"], false);
    assert_eq!(status["hasFiles"], true);
    models::install_from_fixture(&installed, models_path).unwrap();

    let fixtures: BrowserPdfs =
        serde_json::from_slice(&fs::read(input.join("browser-pdf.json")).unwrap()).unwrap();
    let rasters: BrowserRasters =
        serde_json::from_slice(&fs::read(input.join("browser-rasters.json")).unwrap()).unwrap();
    let native = &fixtures
        .documents
        .iter()
        .find(|pdf| pdf.id == "hybrid-cargo")
        .unwrap()
        .native_pages[0];
    let page = rasters
        .pages
        .iter()
        .find(|page| page.id == "hybrid-cargo")
        .unwrap();
    let png = STANDARD.encode(fs::read(input.join(&page.raster)).unwrap());

    let document = crate::document_uploads::pdf::import_pdf_source(
        app.handle(),
        FilePath::Path(corpus.join("pdf/hybrid-cargo.pdf")),
        "Cargo copy".into(),
        None,
        &mut |_| {},
    )
    .unwrap();
    invoke("myna_ocr_start", json!({"job": "review"})).unwrap();
    assert!(invoke("myna_ocr_remove", json!({})).is_err());
    let layer = invoke(
        "myna_ocr_recognize",
        json!({"job": "review", "page": {
            "native": native, "png": png, "visibility": page.text_visibility,
        }}),
    )
    .unwrap();
    assert_eq!(layer["ocr"]["engine"], "myna");
    assert_eq!(layer["ocr"]["layoutVersion"], commands::LAYOUT_VERSION);
    assert!(layer["ocr"]["readingLayout"].is_array());
    invoke(
        "document_uploads_store_pdf_page_text",
        json!({"request": {
            "documentUrl": document.url, "layer": layer,
        }}),
    )
    .unwrap();
    invoke(
        "document_uploads_finalize_pdf",
        json!({"request": {
            "documentUrl": document.url, "pageCount": 1, "textStatus": "ready",
        }}),
    )
    .unwrap();
    assert_eq!(
        invoke("myna_ocr_start", json!({"job": "new-webview"})).unwrap(),
        json!({"modelRevision": models::REVISION, "layoutVersion": commands::LAYOUT_VERSION})
    );
    invoke("myna_ocr_close", json!({"job": "review"})).unwrap();
    assert!(invoke("myna_ocr_remove", json!({})).is_err());
    app.state::<MynaState>().page_reloading();
    invoke("myna_ocr_remove", json!({})).unwrap();
    assert_eq!(
        invoke("myna_ocr_status", json!({})).unwrap()["installed"],
        false
    );
    let snapshot = crate::document_uploads::pdf_reading_text(app.handle(), &document.url, |n| {
        Ok(vec![true; n])
    })
    .unwrap();
    assert!(snapshot.pages[0].contains("Delivery reference FP 2048"));
    assert!(snapshot.layouts[0].is_some());
}
