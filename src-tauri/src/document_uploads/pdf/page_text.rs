//! Versioned, bounded per-page text layers produced by PDF.js.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};

const SCHEMA_VERSION: u32 = 1;
const PAGE_TEXT_DIR: &str = "page-text";
const OCR_TEXT_MARKER_FILE: &str = ".has-ocr-text";
const MAX_LAYER_BYTES: u64 = 4 * 1024 * 1024;
// Recognition and persisted layouts must agree on the allocation bound.
pub(super) const MAX_TABLE_COLUMNS: usize = 16;
const MAX_BLOCKS: usize = 50_000;
const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;

static NEXT_TEMP_FILE: AtomicUsize = AtomicUsize::new(0);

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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page_width_percent: Option<u8>,
    },
    List(Vec<String>),
    SectionBreak,
    Contents(Vec<(String, ContentsPage)>),
    PagePreview {
        jpeg: String,
        #[serde(default)]
        art: bool,
        // A text page can still contain artwork that no figure crop represents.
        #[serde(default)]
        uncovered: bool,
    },
    Footnote {
        number: u16,
        text: String,
    },
    Table {
        rows: Vec<Vec<Option<String>>>,
        headers: usize,
        // The direction used to order the stored cells, independent of surrounding prose.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rtl: Option<bool>,
    },
}

pub(crate) fn number_cell(text: &str) -> bool {
    text.chars().any(char::is_numeric)
        && text
            .chars()
            .all(|c| c.is_numeric() || c.is_whitespace() || ".,+-−%٪[]()٫٬:/".contains(c))
}

impl ReadingBlock {
    /// Twin chart axes can look like a sparse grid. Saved layouts lack
    /// coordinates, so require two distinct, evenly spaced scales with an
    /// almost empty gutter. Keep every label, including stray plot text.
    pub(crate) fn demote_chart_axes(&mut self) {
        let Self::Table {
            rows, headers: 0, ..
        } = self
        else {
            return;
        };
        if rows.len() < 4
            || rows.iter().any(|row| row.len() != 3)
            || rows.iter().filter(|row| row[1].is_some()).count() > 1
        {
            return;
        }
        let step = |column: usize| -> Option<i64> {
            let mut ticks = rows.iter().map(|row| {
                let text = row[column].as_deref()?.trim();
                if text.chars().any(char::is_whitespace) {
                    return None;
                }
                page_number(text).map(i64::from)
            });
            let first = ticks.next()??;
            let second = ticks.next()??;
            let delta = second - first;
            let mut previous = second;
            for tick in ticks {
                let value = tick?;
                if value - previous != delta {
                    return None;
                }
                previous = value;
            }
            Some(delta)
        };
        if let (Some(left), Some(right)) = (step(0), step(2)) {
            if left != right && left.signum() == right.signum() {
                *self = Self::Paragraph(
                    rows.iter()
                        .map(|row| row.iter().flatten().cloned().collect::<Vec<_>>().join(" "))
                        .collect(),
                );
            }
        }
    }

    /// Ignore page numbers, headings and captions when deciding whether text can
    /// stand on its own. Count letters rather than bytes or space-separated words.
    pub(crate) fn has_body_text(blocks: &[Self]) -> bool {
        const MIN_BODY_LETTERS: usize = 32;
        blocks
            .iter()
            .filter_map(|block| match block {
                Self::Paragraph(lines) | Self::List(lines) => Some(lines),
                _ => None,
            })
            .flatten()
            .flat_map(|line| line.chars())
            .filter(|c| c.is_alphabetic())
            .nth(MIN_BODY_LETTERS - 1)
            .is_some()
    }
}

/// Keep the original OCR token when a contents destination is uncertain.
/// Numeric values retain the existing serialized representation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum ContentsPage {
    Number(u32),
    Uncertain(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PageTextLayer {
    pub(crate) schema_version: u32,
    pub(crate) page_index: u32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) ocr: Option<PageOcr>,
    pub(crate) blocks: Vec<PageTextBlock>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "engine")]
pub(crate) enum PageOcr {
    #[serde(rename = "myna", rename_all = "camelCase")]
    Myna {
        model_revision: String,
        text_rotation: u16,
        // Mixed pages store one display angle per ordered line. Older
        // sidecars use the page angle and omit this field entirely.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        block_rotations: Vec<u16>,
        #[serde(default)]
        layout_version: u8,
        #[serde(default)]
        needs_review: bool,
        #[serde(default)]
        blank_page: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reading_layout: Option<Vec<ReadingBlock>>,
    },
}

impl PageTextLayer {
    pub(crate) fn has_ocr_text(&self) -> bool {
        // Version 2 uses filtered or reordered native runs, which also require indexed Find.
        self.schema_version == 2
            || (self.ocr.is_some() && !self.blocks.is_empty())
            || self.blocks.iter().any(|block| block.confidence.is_some())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PageTextBlock {
    pub(crate) text: String,
    /// PDF.js viewport coordinates: x, y, width, height.
    pub(crate) bounds: [f32; 4],
    pub(crate) order: u32,
    pub(crate) confidence: Option<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) styles: Vec<TextStyleRun>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct TextStyleRun {
    /// UTF-8 byte offsets into the containing text block.
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) flags: u8,
}

pub(crate) const STYLE_BOLD: u8 = 1;
pub(crate) const STYLE_ITALIC: u8 = 2;
pub(crate) const STYLE_SUPERSCRIPT: u8 = 4;

pub(crate) fn navigation_entry(text: &str) -> bool {
    let Some((label, last)) = text.trim().rsplit_once(char::is_whitespace) else {
        return false;
    };
    let digit = |c: char| matches!(c, '0'..='9'|'٠'..='٩'|'۰'..='۹');
    label.split_whitespace().count() <= 9
        && label.chars().any(char::is_alphabetic)
        && last.chars().any(digit)
        && last.chars().all(|c| digit(c) || ",،–-f.".contains(c))
}

/// Decimal page labels may use either Arabic digit set or Western digits.
pub(crate) fn page_number(text: &str) -> Option<u32> {
    let mut digits = text.chars().filter(|c| !c.is_whitespace());
    let digit = |c: char| match c {
        '٠'..='٩' => Some(c as u32 - '٠' as u32),
        '۰'..='۹' => Some(c as u32 - '۰' as u32),
        _ => c.to_digit(10),
    };
    let first = digit(digits.next()?)?;
    digits.try_fold(first, |number, c| {
        number.checked_mul(10)?.checked_add(digit(c)?)
    })
}

/// Match Myna's reading order when displaying saved cells. Numbers carry
/// values in either direction, so only letters vote on column order.
pub(crate) fn right_to_left(text: impl Iterator<Item = char>, fallback: bool) -> bool {
    use icu_properties::{props::BidiClass, CodePointMapData};
    let bidi = CodePointMapData::<BidiClass>::new();
    let (left, right) = text
        .filter(|c| c.is_alphabetic())
        .fold((0, 0), |(left, right), c| match bidi.get(c) {
            BidiClass::RightToLeft | BidiClass::ArabicLetter => (left, right + 1),
            _ => (left + 1, right),
        });
    right > left || (right == left && fallback)
}

/// Arabic script is shared by multiple languages. Detect script without
/// guessing whether a document is Arabic, Persian, Urdu, or another language.
pub(crate) fn predominantly_arabic(text: impl Iterator<Item = char>) -> bool {
    use icu_properties::{props::Script, CodePointMapData};
    let script = CodePointMapData::<Script>::new();
    let (mut arabic, mut other) = (0, 0);
    for c in text.filter(|c| c.is_alphabetic()) {
        if script.get(c) == Script::Arabic {
            arabic += 1;
        } else {
            other += 1;
        }
    }
    arabic >= 3 && arabic > other
}

/// Repeated publisher numbering separates title/author entries in a catalog.
pub(crate) fn catalog_number(text: &str) -> Option<u32> {
    let mut words = text.split_whitespace();
    if !matches!(
        words.next()?.to_lowercase().as_str(),
        "book" | "libro" | "livre" | "band" | "volume" | "tome"
    ) {
        return None;
    }
    let number = words.next()?.trim_end_matches(['.', ':']).parse().ok()?;
    words.next()?;
    Some(number)
}

pub(crate) fn heading_label_tail(text: &str) -> Option<&str> {
    let (prefix, rest) = text.trim().split_once('.')?;
    (!prefix.is_empty()
        && ((!prefix.chars().any(char::is_whitespace) && page_number(prefix).is_some())
            || prefix.chars().all(|ch| "IVXLCDM".contains(ch))))
    .then_some(rest.trim())
}

/// Clip and rebase ranges when a visual line's surrounding whitespace is removed.
pub(crate) fn trim_text_styles(text: &str, styles: &mut Vec<TextStyleRun>) {
    let start = text.len() - text.trim_start().len();
    let end = text.trim_end().len();
    styles.retain_mut(|run| {
        let left = run.start.max(start);
        let right = run.end.min(end);
        if left >= right {
            return false;
        }
        run.start = left - start;
        run.end = right - start;
        true
    });
}

/// Persist one rebuildable page layer. The per-page cap prevents malformed
/// extractor output from turning app data into an unbounded JSON cache.
pub(crate) fn write_page_text_layer(
    upload_dir: &Path,
    layer: &PageTextLayer,
) -> Result<(), String> {
    let bytes = encode_layer(layer)?;
    let path = layer_path(upload_dir, layer.page_index);
    let parent = path
        .parent()
        .ok_or_else(|| "PDF page text path is invalid".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|err| format!("Failed to create PDF page text directory: {err}"))?;
    write_atomically(&path, &bytes)
}

pub(crate) fn encode_layer(layer: &PageTextLayer) -> Result<Vec<u8>, String> {
    validate(layer)?;
    let bytes = serde_json::to_vec(layer)
        .map_err(|err| format!("Failed to serialize PDF page text: {err}"))?;
    if bytes.len() as u64 > MAX_LAYER_BYTES {
        return Err("PDF page text layer exceeds the 4 MB storage limit".into());
    }

    Ok(bytes)
}

/// Read one page layer with a decompressed byte cap and revalidate every value;
/// these sidecars are derived data and callers may rebuild them on any failure.
pub(crate) fn read_page_text_layer(
    upload_dir: &Path,
    page_index: u32,
) -> Result<PageTextLayer, String> {
    let path = layer_path(upload_dir, page_index);
    let mut file = File::open(&path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            format!("pdf-layer-repair: Missing page {}", page_index + 1)
        } else {
            format!("Failed to open PDF page text: {err}")
        }
    })?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_LAYER_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("Failed to read PDF page text: {err}"))?;
    decode_layer(&bytes, page_index)
}

pub(crate) fn decode_layer(bytes: &[u8], page_index: u32) -> Result<PageTextLayer, String> {
    decode_checked(bytes, page_index).map_err(|err| format!("pdf-layer-repair: {err}"))
}
fn decode_checked(bytes: &[u8], page_index: u32) -> Result<PageTextLayer, String> {
    if bytes.len() as u64 > MAX_LAYER_BYTES {
        return Err("PDF page text layer exceeds the 4 MB storage limit".into());
    }
    let layer: PageTextLayer = serde_json::from_slice(bytes)
        .map_err(|err| format!("Failed to parse PDF page text: {err}"))?;
    validate(&layer)?;
    if layer.page_index != page_index {
        return Err("PDF page text layer has the wrong page index".into());
    }
    Ok(layer)
}

fn layer_path(upload_dir: &Path, page_index: u32) -> PathBuf {
    upload_dir
        .join(PAGE_TEXT_DIR)
        .join(format!("{page_index:08}.json"))
}

/// Replace one derived sidecar only after its complete contents are staged.
/// A same-directory temporary file keeps the final rename atomic and leaves a
/// previous valid layer readable if writing or committing fails. These files
/// are rebuildable, so forcing a disk sync for every PDF page is unnecessary.
fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "PDF page text file name is invalid".to_string())?;
    let nonce = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
    let temporary =
        path.with_file_name(format!(".{file_name}.{}.{}.tmp", std::process::id(), nonce));

    let result = (|| {
        fs::write(&temporary, bytes)
            .map_err(|err| format!("Failed to stage PDF page text: {err}"))?;
        fs::rename(&temporary, path).map_err(|err| format!("Failed to commit PDF page text: {err}"))
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Record whether finalized page sidecars contain OCR-derived text.
///
/// The viewer reads this tiny derived marker when choosing its Find adapter,
/// avoiding an O(page count) sidecar scan every time a PDF is opened.
#[cfg(test)]
fn sync_ocr_text_marker(upload_dir: &Path, present: bool) -> Result<(), String> {
    let path = upload_dir.join(PAGE_TEXT_DIR).join(OCR_TEXT_MARKER_FILE);
    if present {
        let parent = path
            .parent()
            .ok_or_else(|| "PDF OCR marker path is invalid".to_string())?;
        fs::create_dir_all(parent)
            .map_err(|err| format!("Failed to create PDF page text directory: {err}"))?;
        fs::write(path, []).map_err(|err| format!("Failed to store PDF OCR marker: {err}"))
    } else {
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("Failed to remove PDF OCR marker: {err}")),
        }
    }
}

/// Return the finalized OCR-presence decision without opening page sidecars.
pub(crate) fn has_ocr_text_marker(upload_dir: &Path) -> bool {
    upload_dir
        .join(PAGE_TEXT_DIR)
        .join(OCR_TEXT_MARKER_FILE)
        .is_file()
}

/// Text blocks bound the number of layout entries. Allow one page preview
/// and up to 16 uncaptioned images, which have no matching text block.
fn valid_reading_layout(layout: &[ReadingBlock], text_blocks: usize) -> bool {
    let images = layout
        .iter()
        .filter(|block| {
            matches!(block,
        ReadingBlock::Figure { caption, .. } if caption.is_empty())
        })
        .count();
    if images > 16 || layout.len() > text_blocks.saturating_add(1 + images) {
        return false;
    }
    layout.iter().all(|block| match block {
        ReadingBlock::Figure {
            page_width_percent: Some(percent),
            ..
        } if !(1..=100).contains(percent) => false,
        ReadingBlock::Figure { jpeg, .. } | ReadingBlock::PagePreview { jpeg, .. } => {
            jpeg.len() <= 250_000
                && jpeg.starts_with("/9j/")
                && jpeg
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"+/=".contains(&byte))
        }
        ReadingBlock::Table { rows, headers, .. } => {
            let has_body = rows.len() >= 3 && *headers < rows.len();
            has_body
                && (2..=MAX_TABLE_COLUMNS).contains(&rows[0].len())
                && rows.iter().all(|row| row.len() == rows[0].len())
        }
        _ => true,
    })
}

#[test]
fn validates_the_same_column_limit_as_recognition() {
    let valid = |columns| {
        valid_reading_layout(
            &[ReadingBlock::Table {
                rtl: None,
                rows: vec![vec![Some("١".into()); columns]; 3],
                headers: 1,
            }],
            3 * columns,
        )
    };
    assert!(valid(MAX_TABLE_COLUMNS));
    assert!(!valid(MAX_TABLE_COLUMNS + 1));
}

/// Enforce the sidecar trust boundary on both writes and reads. Derived files
/// may be stale or damaged, so a successful write in an older app version is
/// not treated as proof that the data remains valid.
pub(super) fn validate(layer: &PageTextLayer) -> Result<(), String> {
    if !matches!(layer.schema_version, SCHEMA_VERSION | 2) {
        return Err(format!(
            "Unsupported PDF page text schema version {}",
            layer.schema_version
        ));
    }
    if !layer.width.is_finite()
        || !layer.height.is_finite()
        || layer.width <= 0.0
        || layer.height <= 0.0
    {
        return Err("PDF page text dimensions are invalid".into());
    }
    if layer.blocks.len() > MAX_BLOCKS {
        return Err("PDF page text layer contains too many blocks".into());
    }
    if let Some(PageOcr::Myna {
        model_revision,
        text_rotation,
        block_rotations,
        reading_layout,
        blank_page,
        ..
    }) = &layer.ocr
    {
        if !block_rotations.is_empty()
            && (*text_rotation != 0
                || block_rotations.len() != layer.blocks.len()
                || block_rotations
                    .iter()
                    .any(|turn| !matches!(turn, 0 | 90 | 180 | 270))
                || layer.blocks.iter().any(|block| !block.text.ends_with('\n')))
        {
            return Err("Invalid PDF text line rotations".into());
        }
        if *blank_page
            && (!layer.blocks.is_empty()
                || reading_layout
                    .as_ref()
                    .is_some_and(|layout| !layout.is_empty()))
        {
            return Err("Blank PDF page contains a text or reading layout.".into());
        }
        if reading_layout
            .as_ref()
            .is_some_and(|layout| !valid_reading_layout(layout, layer.blocks.len()))
        {
            return Err("PDF reading copy layout is invalid".into());
        }
        if model_revision.len() != 40
            || !model_revision.bytes().all(|byte| byte.is_ascii_hexdigit())
            || !matches!(text_rotation, 0 | 90 | 180 | 270)
        {
            return Err("PDF page OCR provenance is invalid".into());
        }
    }
    let mut text_bytes = 0usize;
    for (index, block) in layer.blocks.iter().enumerate() {
        if block.bounds.iter().any(|value| !value.is_finite())
            || block.bounds[2] < 0.0
            || block.bounds[3] < 0.0
            || block
                .confidence
                .is_some_and(|value| !value.is_finite() || !(0.0..=1.0).contains(&value))
        {
            return Err("PDF page text block metadata is invalid".into());
        }
        let mut previous_end = 0;
        for run in &block.styles {
            if run.start < previous_end
                || run.start >= run.end
                || !block.text.is_char_boundary(run.start)
                || !block.text.is_char_boundary(run.end)
                || run.flags == 0
                || run.flags & !(STYLE_BOLD | STYLE_ITALIC | STYLE_SUPERSCRIPT) != 0
            {
                return Err("PDF text formatting range is invalid".into());
            }
            previous_end = run.end;
        }
        if layer.ocr.is_some() {
            let [x, y, width, height] = block.bounds;
            if x < 0.0
                || y < 0.0
                || width <= 0.0
                || height <= 0.0
                || x + width > layer.width + 0.001
                || y + height > layer.height + 0.001
                || block.confidence.is_some()
                || block.order as usize != index
            {
                return Err("PDF page OCR block coordinates or confidence are invalid".into());
            }
        }
        text_bytes = text_bytes
            .checked_add(block.text.len())
            .ok_or_else(|| "PDF page text layer is too large".to_string())?;
        if text_bytes > MAX_TEXT_BYTES {
            return Err("PDF page text layer contains too much text".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    #[test]
    fn saved_tables_round_trip_across_the_old_eight_column_limit() {
        for columns in [2, 8, 9, 16, 17] {
            let blocks = (0..columns * 3)
                .map(|order| {
                    serde_json::json!({
                        "text":"١\n", "order":order, "bounds":[10,10,10,10]
                    })
                })
                .collect::<Vec<_>>();
            let bytes = serde_json::to_vec(&serde_json::json!({
                "schemaVersion": 1, "pageIndex": 0, "width": 200, "height": 200,
                "ocr": {"engine":"myna","modelRevision":"a".repeat(40),"textRotation":0,
                    "readingLayout":[{"kind":"table","value":{
                        "headers":1,"rows":vec![vec!["١"; columns]; 3]
                    }}]},
                "blocks": blocks
            }))
            .unwrap();
            let result = decode_layer(&bytes, 0);
            if columns > 16 {
                assert!(result.unwrap_err().contains("layout is invalid"));
                continue;
            }
            let layer = result.unwrap();
            assert_eq!(
                decode_layer(&encode_layer(&layer).unwrap(), 0).unwrap(),
                layer
            );
        }
    }

    #[test]
    fn mixed_rotations_round_trip_and_require_one_cardinal_angle_per_line() {
        let mut layer: PageTextLayer = serde_json::from_value(serde_json::json!({
            "schemaVersion": 2, "pageIndex": 0, "width": 200, "height": 200,
            "ocr": {"engine":"myna","modelRevision":"a".repeat(40),
                    "textRotation":0,"blockRotations":[0,270]},
            "blocks":[{"text":"Title\n","order":0,"bounds":[10,10,100,15]},
                      {"text":"عدن ٢١\n","order":1,"bounds":[20,50,15,80]}]
        }))
        .unwrap();
        assert_eq!(
            decode_layer(&encode_layer(&layer).unwrap(), 0).unwrap(),
            layer
        );
        for invalid in [vec![0], vec![0, 45]] {
            let Some(PageOcr::Myna {
                block_rotations, ..
            }) = &mut layer.ocr
            else {
                unreachable!()
            };
            *block_rotations = invalid;
            assert!(validate(&layer).is_err());
        }
    }

    #[test]
    fn page_text_layer_replaces_atomically_and_rejects_invalid_geometry() {
        let dir = std::env::temp_dir().join(format!(
            "papercut-pdf-layer-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let layer = PageTextLayer {
            schema_version: SCHEMA_VERSION,
            page_index: 3,
            width: 612.0,
            height: 792.0,
            ocr: None,
            blocks: vec![PageTextBlock {
                text: "Readable text".into(),
                bounds: [10.0, 20.0, 100.0, 12.0],
                order: 0,
                confidence: None,
                styles: Vec::new(),
            }],
        };

        assert!(read_page_text_layer(&dir, 3)
            .unwrap_err()
            .starts_with("pdf-layer-repair:"));
        assert!(decode_layer(b"broken", 3)
            .unwrap_err()
            .starts_with("pdf-layer-repair:"));
        write_page_text_layer(&dir, &layer).expect("write layer");
        assert_eq!(read_page_text_layer(&dir, 3).expect("read layer"), layer);

        let mut replacement = layer.clone();
        replacement.blocks[0].text = "Replacement text".into();
        write_page_text_layer(&dir, &replacement).expect("replace layer");
        assert_eq!(
            read_page_text_layer(&dir, 3).expect("read replacement"),
            replacement
        );

        let blocked_destination = dir.join(PAGE_TEXT_DIR).join("blocked.json");
        fs::create_dir(&blocked_destination).expect("create blocked destination");
        assert!(write_atomically(&blocked_destination, b"staged text").is_err());
        assert!(blocked_destination.is_dir());
        assert!(fs::read_dir(dir.join(PAGE_TEXT_DIR))
            .expect("read page text directory")
            .all(|entry| !entry
                .expect("read page text entry")
                .path()
                .to_string_lossy()
                .ends_with(".tmp")));

        assert!(!has_ocr_text_marker(&dir));
        sync_ocr_text_marker(&dir, true).expect("store OCR marker");
        assert!(has_ocr_text_marker(&dir));
        sync_ocr_text_marker(&dir, false).expect("remove OCR marker");
        assert!(!has_ocr_text_marker(&dir));

        let mut malformed_style = layer.clone();
        malformed_style.blocks[0].text = "Café".into();
        malformed_style.blocks[0].styles = vec![TextStyleRun {
            start: 0,
            end: 4,
            flags: STYLE_ITALIC,
        }];
        assert!(write_page_text_layer(&dir, &malformed_style).is_err());

        let mut invalid = layer;
        invalid.width = f32::NAN;
        assert!(write_page_text_layer(&dir, &invalid).is_err());
        fs::remove_dir_all(dir).expect("clean test storage");
    }
}
