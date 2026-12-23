use super::*;
use crate::document_uploads::pdf::number_cell;

/// Layout recovery can move a formula out of a paragraph on re-export.
/// Keep fields independent so "x = 2" and "10 × 12" in adjacent cells never combine.
fn contains_math(block: &ReadingBlock) -> bool {
    fn notation(text: &str) -> bool {
        text.lines().any(|line| {
            let formula = line.contains('=') && line.contains(['×', '÷', '−']);
            formula || line.contains(['∫', '∑', '√', '∂', '≈', '≤', '≥', '≠'])
        })
    }

    any_field(block, notation)
}

fn any_field(block: &ReadingBlock, matches: impl Fn(&str) -> bool) -> bool {
    match block {
        ReadingBlock::Paragraph(lines) | ReadingBlock::List(lines) => {
            lines.iter().any(|line| matches(line))
        }
        ReadingBlock::Heading { text, .. } | ReadingBlock::Footnote { text, .. } => matches(text),
        ReadingBlock::Figure { caption, .. } => matches(caption),
        ReadingBlock::Contents(entries) => entries.iter().any(|(title, _)| matches(title)),
        ReadingBlock::Table { rows, .. } => {
            rows.iter().flatten().flatten().any(|cell| matches(cell))
        }
        ReadingBlock::SectionBreak | ReadingBlock::PagePreview { .. } => false,
    }
}

fn damaged_glyph(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c, '\u{fffd}' | '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{ffffd}' | '\u{100000}'..='\u{10fffd}')
            || (c.is_control() && !c.is_whitespace())
    })
}

fn missing_glyphs(block: &ReadingBlock) -> bool {
    // Font-map failures can survive even a successful native extraction.
    // Keep table-specific advice separate and count the page only once.
    !matches!(block, ReadingBlock::Table { .. }) && any_field(block, damaged_glyph)
}

/// Review the exported layout, including older sidecars. This is a hint
/// for comparing cells with the PDF, not an OCR retry or replacement signal.
/// Header gaps often encode spans. A dash or a zero is an explicit value.
fn check_table_cells(block: &ReadingBlock) -> bool {
    let ReadingBlock::Table { rows, headers, .. } = block else {
        return false;
    };
    if any_field(block, damaged_glyph) {
        return true;
    }
    let body = rows.get(*headers..).unwrap_or_default();
    let columns = body.iter().map(Vec::len).max().unwrap_or_default();
    (0..columns).any(|column| {
        let mut blanks = 0;
        let mut numeric = false;
        let mut suspicious = 0;
        for row in body {
            let cell = |i| row.get(i).and_then(Option::as_deref).unwrap_or("").trim();
            let value = cell(column);
            if !value.is_empty() {
                numeric |= value.chars().any(char::is_numeric);
                continue;
            }
            blanks += 1;
            // A wholly missing column has no surviving value to compare.
            // Look for repeated numeric neighbors or several values packed
            // into one neighboring cell. Never split or infer the values.
            let left = column.checked_sub(1).map(cell).unwrap_or("");
            let right = cell(column + 1);
            let packed = |s: &str| {
                number_cell(s)
                    && s.split_whitespace()
                        .filter(|v| number_cell(v))
                        .nth(1)
                        .is_some()
            };
            if (number_cell(left) && number_cell(right)) || packed(left) || packed(right) {
                suspicious += 1;
            }
        }
        (blanks > 0 && numeric) || (blanks == body.len() && suspicious >= 2)
    })
}

#[test]
fn review_repeated_gaps_and_collapsed_values_in_saved_tables() {
    let check = |left: &str, middle: Option<&str>, right: &str| {
        let row = vec![
            Some(left.into()),
            middle.map(str::to_owned),
            Some(right.into()),
        ];
        check_table_cells(&ReadingBlock::Table {
            rtl: None,
            headers: 0,
            rows: vec![row; 3],
        })
    };
    assert!(check("١٠٪", None, "۲۱٫۵٪"));
    assert!(check("١٠٪ ٢٠٪", None, ""));
    assert!(!check("٪", None, "٪"));
    assert!(check("١٠٫٥٠", None, "۲۱٫۰۰"));
    assert!(check("11.00 12.00 13.00", Some(" "), ""));
    assert!(check("", None, "١٠ ٢٠"));
    assert!(!check("10", Some("—"), "20"));
    assert!(!check("10", Some("0"), "20"));
    assert!(!check("Part 2", None, "21"));
    assert!(!check("عدن", None, "٣"));
}

#[test]
fn review_only_suspect_table_cells() {
    for text in ["كت\u{e011}ب", "ن\u{100001}ص", "ab\u{1}cd"] {
        assert!(missing_glyphs(&ReadingBlock::Heading {
            text: text.into(),
            secondary: false
        }));
        assert!(missing_glyphs(&ReadingBlock::List(vec![text.into()])));
    }
    assert!(!damaged_glyph("تقرير\tالمبيعات\n\u{200f}١٢٣"));
    assert!(missing_glyphs(&ReadingBlock::Paragraph(
        vec!["كت�ب".into()]
    )));
    assert!(!missing_glyphs(&ReadingBlock::Paragraph(vec![
        "كتاب".into()
    ])));
    let check = |value: &str, other: &str| {
        check_table_cells(&ReadingBlock::Table {
            rtl: None,
            headers: 2,
            rows: vec![
                vec![Some("بيانات".into()), None],
                vec![None, Some("الكمية".into())],
                vec![Some("أ".into()), Some(value.into())],
                vec![Some("ب".into()), Some(other.into())],
            ],
        })
    };
    assert!(check(" ", "١٢"));
    assert!(check("۲", ""));
    assert!(check("�", "a"));
    assert!(check("a\u{e000}", "b"));
    assert!(!check("—", "١٢"));
    assert!(!check("0", "20.4"));
    assert!(!check("", "Optional"));
}

#[test]
fn math_review_follows_text_across_layouts_without_combining_fields() {
    let formula = "القيمة ≤ ١٢".to_owned();
    for block in [
        ReadingBlock::Paragraph(vec![formula.clone()]),
        ReadingBlock::List(vec![formula.clone()]),
        ReadingBlock::Heading {
            text: formula.clone(),
            secondary: false,
        },
        ReadingBlock::Footnote {
            number: 1,
            text: formula.clone(),
        },
        ReadingBlock::Figure {
            caption: formula.clone(),
            jpeg: String::new(),
            page_width_percent: None,
        },
        ReadingBlock::Contents(vec![(formula.clone(), ContentsPage::Number(1))]),
        ReadingBlock::Table {
            rtl: None,
            rows: vec![vec![None, Some(formula)]],
            headers: 0,
        },
    ] {
        assert!(contains_math(&block), "{block:?}");
    }
    assert!(!contains_math(&ReadingBlock::Table {
        rtl: None,
        rows: vec![vec![Some("x = 2".into()), Some("10 × 12".into())]],
        headers: 0,
    }));
    assert!(contains_math(&ReadingBlock::List(vec!["6 = 2 × 3".into()])));
}

/// Open the notice summary before page-specific counts. Source names are
/// fixed labels from the committed selection, never values from the export form.
fn write_copy_information(
    writer: &mut impl Write,
    selected_count: usize,
    total: usize,
    text_sources: &[&str],
    partial: bool,
    review_count: usize,
) -> std::io::Result<()> {
    if review_count > 0 {
        writeln!(writer, "<p>Some text may be missing or incorrect. Compare the flagged pages with the original PDF.</p>")?;
    } else if partial {
        writeln!(writer, "<p>Some text may be missing or incorrect.</p>")?;
    }
    writeln!(
        writer,
        "<ul><li>Pages Selected: {selected_count} of {}</li>",
        total
    )?;
    if !text_sources.is_empty() {
        writeln!(
            writer,
            "<li>Text Processing: {}</li>",
            text_sources.join(", ")
        )?;
    }
    Ok(())
}

/// Only the first omitted page emits a notice. The exclusive slice end
/// doubles as the last one-based PDF page number in the range.
pub(super) fn omission_end(included: &[bool], index: usize) -> Option<usize> {
    if included[index] || (index > 0 && !included[index - 1]) {
        return None;
    }
    Some(index + included[index..].iter().take_while(|&&keep| !keep).count())
}

/// Collect warnings before writing any book text. Counts and links use the
/// original one-based PDF page numbers, even for a subset or continuous layout.
pub(super) fn write_review_notice(
    writer: &mut impl Write,
    pages: &[Vec<ReadingBlock>],
    included: &[bool],
    options: &ReadingCopyOptions,
    review_pages: &[PdfPageReview],
    partial: bool,
    source_id: &str,
    printed_pages: &HashMap<u32, Option<usize>>,
    headings: &HashMap<String, Option<usize>>,
) -> std::io::Result<()> {
    let selected_count = included.iter().filter(|&&keep| keep).count();
    let mut details = Vec::new();
    let mut review_count = 0;
    for (index, blocks) in pages.iter().enumerate() {
        let page = index + 1;
        if !included[index] {
            if options.skipped_images.is_some() {
                details.push((page, page, "Included as an image".to_owned()));
            } else if let Some(end) = omission_end(included, index) {
                details.push((page, end, "Omitted from this copy".to_owned()));
            }
            continue;
        }
        let review = review_pages.get(index);
        if review == Some(&PdfPageReview::Blank) {
            continue;
        }
        let mut reasons = Vec::new();
        let preview = blocks
            .iter()
            .any(|block| matches!(block, ReadingBlock::PagePreview { .. }));
        let no_text = blocks.iter().all(|block| match block {
            ReadingBlock::PagePreview { .. } | ReadingBlock::SectionBreak => true,
            ReadingBlock::Figure { caption, .. } => caption.is_empty(),
            _ => false,
        });
        if preview {
            reasons.push("PDF preview included");
        }
        if no_text {
            reasons.push("No text recognized");
        } else if blocks.iter().any(missing_glyphs) {
            reasons.push("Some characters could not be read");
        } else if review == Some(&PdfPageReview::Flagged) {
            reasons.push("Check recognized text");
        }
        if review == Some(&PdfPageReview::MissingGeometry) {
            reasons.push("Layout information unavailable");
        }
        if blocks.iter().any(check_table_cells) {
            reasons.push("Check missing or unreadable table values");
        }
        if blocks.iter().any(contains_math) {
            reasons.push("Check mathematical notation");
        }
        let uncertain = blocks
            .iter()
            .filter_map(|block| match block {
                ReadingBlock::Contents(entries) => Some(entries),
                _ => None,
            })
            .flatten()
            .any(|(label, destination)| {
                contents_target(label, destination, printed_pages, headings, pages).1
            });
        if uncertain {
            reasons.push("Check dotted page numbers in the contents");
        }
        // A preview alone is informational. Count a page only once even if
        // several checks apply, and show the same reasons in both layouts.
        if reasons.len() > usize::from(preview) {
            review_count += 1;
        }
        if !reasons.is_empty() {
            details.push((page, page, reasons.join(". ")));
        }
    }
    write_copy_information(
        writer,
        selected_count,
        pages.len(),
        &options.text_sources,
        partial,
        review_count,
    )?;
    if review_count > 0 {
        writeln!(writer, "<li>Pages to Review: {review_count}</li>")?;
    }
    writeln!(writer, "</ul>")?;
    if options.skipped_images.is_some() {
        writeln!(writer, "<p>Unselected pages are included as images. Their text cannot be searched, translated or read aloud.</p>")?;
    }
    writeln!(
        writer,
        r##"<p><a href="original.pdf" data-papercut-pdf-link="{source_id}:1">Open Original PDF</a> · <a href="#reading-copy-start">Start Reading</a></p>"##
    )?;
    if !details.is_empty() {
        writeln!(writer, "<details><summary>View Page Details</summary><ul>")?;
        for (page, end, reason) in details {
            let label = if page == end {
                format!("PDF Page {page}")
            } else {
                format!("PDF Pages {page}–{end}")
            };
            writeln!(
                writer,
                r##"<li><a href="#page-{page}">{label}</a> · {reason} · <a href="original.pdf#page={page}" data-papercut-pdf-link="{source_id}:{page}">Open Original Page {page}</a></li>"##
            )?;
        }
        writeln!(writer, "</ul></details>")?;
    }
    writeln!(writer, "</aside>")?;
    Ok(())
}
