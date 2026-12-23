//! Offline experiment only. Never update recognized text or saved geometry.
use super::{super::PageTextLayer, models, page};
use icu_properties::{
    props::{GeneralCategory, Script},
    CodePointMapData,
};
use image::{imageops, GrayImage, Luma};
use std::{env, fs, path::PathBuf};

fn letter(c: char) -> bool {
    matches!(
        CodePointMapData::<GeneralCategory>::new().get(c),
        GeneralCategory::UppercaseLetter
            | GeneralCategory::LowercaseLetter
            | GeneralCategory::OtherLetter
    )
}

// Require two intact anchors in the same script. Never match across a word boundary.
fn suspect(text: &str) -> Option<(usize, char)> {
    let scripts = CodePointMapData::<Script>::new();
    let mut found = None;
    for (i, marker) in text.match_indices(['�', ')', '(']) {
        if marker != "�" && text.contains('(') && text.contains(')') {
            continue;
        }
        let Some(left) = text[..i].chars().next_back() else {
            continue;
        };
        let Some(right) = text[i + marker.len()..].chars().next() else {
            continue;
        };
        let script = scripts.get(left);
        if letter(left)
            && letter(right)
            && matches!(script, Script::Latin | Script::Arabic)
            && scripts.get(right) == script
        {
            if found.is_some() {
                return None;
            }
            found = Some((i, left));
        }
    }
    found
}

fn plausible(original: &str, retry: &str) -> bool {
    let Some((i, anchor)) = suspect(original) else {
        return false;
    };
    let (before, rest) = original.split_at(i);
    let after = &rest[rest.chars().next().unwrap().len_utf8()..];
    let Some(change) = retry
        .strip_prefix(before)
        .and_then(|s| s.strip_suffix(after))
    else {
        return false;
    };
    let scripts = CodePointMapData::<Script>::new();
    change.chars().count() == 1
        && change
            .chars()
            .all(|c| letter(c) && scripts.get(c) == scripts.get(anchor))
}

// Only borrow the missing character. Even a convincing reread may change nearby numbers.
fn repair_word(original: &str, retry: &str) -> Option<String> {
    let (i, anchor) = suspect(original)?;
    let (before, rest) = original.split_at(i);
    let after = rest.strip_prefix('�')?;
    let left = before.split_whitespace().next_back()?;
    let right = after.split_whitespace().next()?;
    let previous = before.split_whitespace().rev().nth(1);
    let next = after.split_whitespace().nth(1);
    if previous.is_none() && next.is_none() {
        return None;
    }

    unique_target(original, previous, next)?;
    let word = unique_target(retry, previous, next)?;
    let change = word.strip_prefix(left)?.strip_suffix(right)?;
    let c = change.chars().next()?;
    let scripts = CodePointMapData::<Script>::new();
    let script = scripts.get(anchor);
    let same_script = letter(c) && scripts.get(c) == script;
    let compound = c == '-' && script == Script::Latin;
    (change.len() == c.len_utf8() && (same_script || compound))
        .then(|| format!("{before}{c}{after}"))
}

// A missing neighbour must also be a line boundary in the reread.
fn unique_target<'a>(line: &'a str, previous: Option<&str>, next: Option<&str>) -> Option<&'a str> {
    let mut words = line.split_whitespace().peekable();
    let mut prev = None;
    let mut found = None;
    while let Some(word) = words.next() {
        if prev == previous && words.peek().copied() == next {
            if found.is_some() {
                return None;
            }
            found = Some(word);
        }
        prev = Some(word);
    }
    found
}

#[test]
fn word_repair_keeps_the_source_context_in_logical_order() {
    assert_eq!(
        repair_word("© 31 the cl�ar sky", "C 32 the clear sky").as_deref(),
        Some("© 31 the clear sky")
    );
    assert_eq!(
        repair_word("في الك�اب الجديد ٣١، PDF", "في الكتاب الجديد 31 PDF").as_deref(),
        Some("في الكتاب الجديد ٣١، PDF")
    );
    assert_eq!(
        repair_word("a well�known fact", "a well-known fact").as_deref(),
        Some("a well-known fact")
    );
    for retry in [
        "the clear day",
        "the cl1ar sky",
        "the clعar sky",
        "the cl\u{202e}ar sky",
        "the clear sky the clear sky",
        "the clever sky",
    ] {
        assert!(repair_word("the cl�ar sky", retry).is_none());
    }
    assert!(repair_word("a cl)ar sky", "a clear sky").is_none());
    assert!(repair_word("في الك�اب الجديد", "الجديد الكتاب في").is_none());
    assert!(repair_word("في الك�اب الجديد", "في الك-اب الجديد").is_none());
    assert!(repair_word("cl�ar", "clear").is_none());
    assert!(repair_word("the cl�ar sky the blue sky", "the clear sky").is_none());
    assert!(repair_word("cl�ar sky", "a clear sky").is_none());
    assert!(repair_word("the cl�ar", "the clear sky").is_none());
    assert_eq!(
        repair_word("cl�ar  sky ٣", "clear sky 3").as_deref(),
        Some("clear  sky ٣")
    );
}

fn crop(gray: &GrayImage, [x0, y0, x1, y1]: [f32; 4]) -> Option<(GrayImage, u32)> {
    if !(0. <= x0
        && x0 < x1
        && x1 <= gray.width() as f32
        && 0. <= y0
        && y0 < y1
        && y1 <= gray.height() as f32)
    {
        return None;
    }
    let h = (y1 - y0).ceil() as u32;
    let left = (x0 as u32).saturating_sub(h / 4);
    let right = (x1.ceil() as u32 + h / 4).min(gray.width());
    if h < 4 || left >= right {
        return None;
    }
    // Prefer the nearest quiet row at each edge over a fixed margin into another line.
    let edge = |y: u32| {
        (y.saturating_sub(h / 3)..=(y + h / 3).min(gray.height() - 1)).min_by_key(|&row| {
            (
                (left..right)
                    .filter(|&x| gray.get_pixel(x, row)[0] < 180)
                    .count(),
                row.abs_diff(y),
                std::cmp::Reverse(row.abs_diff(((y0 + y1) / 2.) as u32)),
            )
        })
    };
    let top = edge(y0 as u32)?;
    let bottom = edge(y1.ceil() as u32)?;
    let pad = h / 2;
    let mut out =
        GrayImage::from_pixel(right - left + 2 * pad, bottom - top + 2 * pad, Luma([255]));
    imageops::replace(
        &mut out,
        &imageops::crop_imm(gray, left, top, right - left, bottom - top).to_image(),
        pad.into(),
        pad.into(),
    );
    Some((out, pad))
}

#[test]
fn preserve_context_and_script() {
    assert!(plausible("© 31 cl�ar", "© 31 clear"));
    assert!(plausible("س�ام ٣١، PDF", "سلام ٣١، PDF"));
    assert!(plausible("cl)ar", "clear"));
    assert!(!plausible("س�ام ٣١، PDF", "سلام ٣٢، PDF"));
    assert!(!plausible("© 31 cl�ar", "31 clear"));
    for retry in [
        "clear 32",
        "clear",
        "cleear 31",
        "clعar 31",
        "cl1ar 31",
        "clear 31.",
        "cl\u{202e}ar 31",
    ] {
        assert!(!plausible("cl�ar 31", retry));
    }
    for clean in [
        "Call (today)",
        "item(s)",
        "x(y)",
        "12�34",
        "A�ب",
        "نَصّ ١٢",
        "a�b c�d",
    ] {
        assert!(suspect(clean).is_none());
    }
}

#[test]
fn crop_excludes_adjacent_rows_and_pads_page_edges() {
    let mut img = GrayImage::from_pixel(24, 20, Luma([255]));
    for y in [3, 8, 9, 15] {
        img.put_pixel(0, y, Luma([0]));
    }
    let (out, pad) = crop(&img, [0., 4., 24., 14.]).unwrap();
    assert_eq!(out.pixels().filter(|p| p[0] == 0).count(), 2);
    assert_eq!(out.get_pixel(pad, pad + 4)[0], 0);
    assert!(crop(&img, [0., 0., 24., 2.]).is_none());
    assert!(crop(&img, [0., 4., 25., 14.]).is_none());
    let (tight, _) = crop(&img, [0., 8., 24., 14.]).unwrap();
    assert_eq!(tight.pixels().filter(|p| p[0] == 0).count(), 2);
}

#[test]
#[ignore = "requires local pinned models and page PNGs"]
fn benchmark_rereads() {
    let models = PathBuf::from(env::var_os("PAPERCUT_MYNA_MODELS").unwrap());
    let dir = PathBuf::from(env::var_os("PAPERCUT_MYNA_RASTERS").unwrap());
    let mut worker = models::load(&models, || Ok(())).unwrap();
    let read = |worker: &mut page::PageReader, gray: &GrayImage| {
        let native = PageTextLayer {
            schema_version: 1,
            page_index: 0,
            width: gray.width() as f32,
            height: gray.height() as f32,
            ocr: None,
            blocks: vec![],
        };
        worker.recognize(gray, &native, page::TextVisibility::None, || Ok(()))
    };
    let mut files: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "png"))
        .collect();
    files.sort();
    assert!(!files.is_empty());
    for file in files {
        let gray = image::open(&file).unwrap().into_luma8();
        let saved = file.with_extension("json");
        let (lines, rotation): (Vec<(String, [f32; 4])>, _) = if saved.try_exists().unwrap() {
            (
                serde_json::from_slice(&fs::read(saved).unwrap()).unwrap(),
                0,
            )
        } else {
            let (lines, rotation, _, _) = read(&mut worker, &gray).unwrap();
            (
                lines.into_iter().map(|l| (l.text, l.bounds)).collect(),
                rotation,
            )
        };
        let start = std::time::Instant::now();
        let mut retries = vec![];
        if rotation == 0 {
            for (text, bounds) in &lines {
                let Some((_, anchor)) = suspect(text) else {
                    continue;
                };
                let Some((img, pad)) = crop(&gray, *bounds) else {
                    retries.push(serde_json::json!({"bounds": bounds, "outcome": "invalid_crop"}));
                    continue;
                };
                let measure = |now: std::time::Instant, result: Result<String, &str>| {
                    let us = now.elapsed().as_micros();
                    let outcome = match &result {
                        Ok(s) if plausible(text, s) => "candidate",
                        Ok(_) => "rejected",
                        Err(reason) => reason,
                    };
                    let word = result.as_ref().ok().and_then(|s| repair_word(text, s));
                    serde_json::json!({"retry": result.ok(), "outcome": outcome, "us": us, "word": word})
                };
                let now = std::time::Instant::now();
                let (mut detected, angle, _, _) = read(&mut worker, &img).unwrap();
                let page = measure(
                    now,
                    match detected.len() {
                        _ if angle != 0 => Err("rotated"),
                        1 => Ok(detected.remove(0).text),
                        _ => Err("not_single_line"),
                    },
                );

                let now = std::time::Instant::now();
                // Use the content box inside the white border, without redetecting the line.
                let pad = pad as f32;
                let y = img.height() as f32 / 2.;
                let centre = [[pad, y], [img.width() as f32 - pad, y]];
                let height = img.height() as f32 - 2. * pad;
                let strip = super::crop::line_ink(&img, &centre, height).unwrap();
                let direct = measure(now, Ok(worker.read_strip(strip).unwrap().0));

                // Isolate script routing from crop geometry on Arabic targets.
                let arabic = (CodePointMapData::<Script>::new().get(anchor) == Script::Arabic)
                    .then(|| {
                        let now = std::time::Instant::now();
                        let line = super::detector::DetectedLine {
                            centre: centre.to_vec(),
                            height,
                            score: 1.0,
                        };
                        let reading = worker.arabic_crop(&img, &line, 1.0).unwrap().unwrap();
                        measure(now, Ok(reading.0))
                    });
                retries.push(serde_json::json!({
                    "original": text, "bounds": bounds, "page": page,
                    "direct": direct, "arabic": arabic,
                }));
            }
        }
        println!(
            "{}",
            serde_json::json!({
                "page": file.file_name().unwrap().to_str(), "rotation": rotation,
                "lines": lines.len(), "retries": retries, "retry_ms": start.elapsed().as_millis(),
            })
        );
    }
}
