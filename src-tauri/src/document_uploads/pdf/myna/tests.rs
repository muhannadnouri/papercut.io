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
    let mut worker = page::PageReader::new(&models).unwrap();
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
        let raster = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
            .unwrap()
            .to_luma8();
        let recognized = worker.recognize(&raster, native, page.text_visibility);
        println!(
            "{} page {} lines {:?}",
            page.id,
            page.index + 1,
            recognized.as_ref().map(Vec::len)
        );
        let (lines, error) = match recognized {
            Ok(lines) => {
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
                (Some(lines), None)
            }
            Err(error) => (None, Some(error.to_string())),
        };
        documents
            .entry(page.id.clone())
            .or_default()
            .push((page.index, lines, error.is_some()));
        let lines = &documents[&page.id].last().unwrap().1;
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
        let structured = pages
            .iter()
            .map(|(_, lines, _)| layout::blocks(lines.as_deref().unwrap_or(&[])));
        write_reading_copy(
            fs::File::create(&path).unwrap(),
            &fixture,
            pages.iter().any(|(_, _, error)| *error),
            structured,
            &mut original,
        )
        .unwrap();
        if fixture == "english-operations-scan" {
            let mut archive = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
            let mut html = String::new();
            archive
                .by_name("reading.html")
                .unwrap()
                .read_to_string(&mut html)
                .unwrap();
            assert!(html.contains("<table dir=\"auto\">"), "{html}");
            assert!(html.contains("<th scope=\"col\">Dawn</th>"), "{html}");
            assert!(html.contains("rowspan=\"2\">Site</th>"));
            assert!(html.contains("colspan=\"2\">Water level (cm)</th>"));
            assert!(html.contains("<li>Record the seal number.</li>"));
            assert!(html.contains("original.pdf#page=2"));
        }
    }
    let summary = serde_json::json!({"pages": results, "seconds": recognition_seconds});
    fs::write(
        input.join("native-pdf-pages.json"),
        serde_json::to_vec_pretty(&summary).unwrap(),
    )
    .unwrap();
}
