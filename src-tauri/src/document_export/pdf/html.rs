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

fn missing_glyphs(block: &ReadingBlock) -> bool {
    // Font-map failures can survive even a successful native extraction.
    // Keep table-specific advice separate and count the page only once.
    !matches!(block, ReadingBlock::Table { .. }) && any_field(block, |text| text.contains('�'))
}

/// Review the exported layout, including older sidecars. This is a hint
/// for comparing cells with the PDF, not an OCR retry or replacement signal.
/// Header gaps often encode spans. A dash or a zero is an explicit value.
fn check_table_cells(block: &ReadingBlock) -> bool {
    let ReadingBlock::Table { rows, headers, .. } = block else {
        return false;
    };
    let damaged = rows.iter().flatten().flatten().any(|text| {
        text.chars().any(|c| {
            matches!(c, '\u{fffd}' | '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{ffffd}' | '\u{100000}'..='\u{10fffd}')
                || (c.is_control() && !c.is_whitespace())
        })
    });
    if damaged {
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

/// Index every note before filtering links. An omitted destination must not
/// redirect a reference to the same note number in another chapter.
fn index_notes(
    pages: &[Vec<ReadingBlock>],
    included: &[bool],
    native_notes: &[NativeNote],
) -> NoteIndex {
    let mut notes = NoteIndex {
        excluded: included
            .iter()
            .enumerate()
            .filter_map(|(index, keep)| (!keep).then_some(index + 1))
            .collect(),
        ..Default::default()
    };
    for (index, blocks) in pages.iter().enumerate() {
        for (block_index, block) in blocks.iter().enumerate() {
            if let ReadingBlock::Footnote { number, .. } = block {
                notes
                    .blocks
                    .entry(*number)
                    .or_default()
                    .push((index + 1, block_index + 1));
            }
        }
    }
    for note in native_notes.iter().take(4000) {
        if (1..=pages.len()).contains(&note.page) && (1..=pages.len()).contains(&note.target_page) {
            notes
                .native
                .entry((note.page, note.number))
                .and_modify(|page| {
                    if *page != Some(note.target_page) {
                        *page = None;
                    }
                })
                .or_insert(Some(note.target_page));
        }
    }
    notes
}

fn write_header(
    writer: &mut impl Write,
    title: &str,
    language: &str,
    direction: &str,
    english: &str,
) -> std::io::Result<()> {
    writeln!(
        writer,
        r#"<!doctype html>
<html lang="{language}"{direction}><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
html {{ color-scheme: light dark }}
body {{ max-width: 44em; margin: auto; padding: 1.25em; line-height: 1.6; font-family: system-ui, sans-serif }}
section {{ border-top: 1px solid GrayText; margin-top: 1.5em }}
hr.section-break {{ border: 0; text-align: center; margin-block: 1.5em }}
hr.section-break::before {{ content: "* * *" }}
.export-note details li {{ margin-block: .6em }}
p {{ overflow-wrap: anywhere }}
.table-scroll {{ overflow-x: auto }}
figure {{ margin-inline: 0 }}
figure img {{ max-width: 100%; height: auto }}
.page-heading {{ font-size: 1rem; font-weight: 600; margin: 0.8em 0 0.2em }}
.printed-page {{ font-weight: 400 }}
.page-links {{ font-size: 0.875rem; margin: 0 0 1em }}
.page-header {{ display: flex; align-items: baseline; flex-wrap: wrap; gap: 0 1em }}
.page-header .page-links {{ margin: 0 }}
.export-note {{ border: 1px solid currentColor; border-radius: .45rem; padding: .85rem 1.15rem; margin-block: 1.5rem }}
.export-note h2 {{ font-size: 1.2rem; margin-block-start: 0 }}
.export-page-note {{ font-size: .875em; border-inline-start: 3px solid GrayText; padding-inline-start: .75em }}
.contents {{ list-style: none; padding: 0 }}
.contents li {{ display: flex; justify-content: space-between; gap: 1em; overflow-wrap: anywhere }}
.uncertain-page {{ text-decoration: underline dotted; unicode-bidi: isolate }}
.contents-note {{ font-size: 0.875em }}
.contents li > :last-child {{ max-inline-size: 45%; flex-shrink: 0; unicode-bidi: isolate }}
[role="doc-footnote"] {{ border-block-start: 1px solid GrayText; margin-block: 1.25em; padding-block-start: 0.5em; font-size: 0.9em }}
[role="doc-backlink"] {{ display: inline-flex; align-items: center; justify-content: center; min-inline-size: 24px; min-block-size: 24px; margin-inline-start: 0.25em }}
:is([role="doc-footnote"], [role="doc-noteref"]):target {{ outline: 2px solid Highlight; outline-offset: 0.2em }}
[lang="und-Arab"] {{ line-height: 1.9; font-family: "Noto Naskh Arabic", "Noto Sans Arabic", system-ui, sans-serif }}
[lang="und-Arab"] :is(h1,h2,h3,h4) {{ line-height: 1.5 }}
.page-preview img {{ width: auto; max-height: 36em }}
details > summary {{ cursor: pointer; padding-block: .5em; overflow-wrap: anywhere }}
table {{ border-collapse: collapse }}
th, td {{ border: 1px solid GrayText; padding: 0.35em 0.6em; text-align: start }}
</style></head><body><main><h1 dir="auto">{title}</h1>
<aside class="export-note" role="doc-notice" aria-label="About This HTML Copy" translate="no"{english}><h2 id="reading-copy-information">About This HTML Copy</h2>"#
    )?;
    Ok(())
}

/// Only the first omitted page emits a notice. The exclusive slice end
/// doubles as the last one-based PDF page number in the range.
fn omission_end(included: &[bool], index: usize) -> Option<usize> {
    if included[index] || (index > 0 && !included[index - 1]) {
        return None;
    }
    Some(index + included[index..].iter().take_while(|&&keep| !keep).count())
}

/// Collect warnings before writing any book text. Counts and links use the
/// original one-based PDF page numbers, even for a subset or continuous layout.
fn write_review_notice(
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

/// Preserve the PDF bookmark hierarchy while removing unreachable pages.
fn write_navigation(
    writer: &mut impl Write,
    pages: &[Vec<ReadingBlock>],
    included: &[bool],
    outlines: &[bool],
    options: &ReadingCopyOptions,
    english: &str,
) -> std::io::Result<()> {
    let contents_pages: Vec<_> = pages
        .iter()
        .enumerate()
        .filter(|(index, blocks)| {
            included[*index]
                && blocks
                    .iter()
                    .any(|block| matches!(block, ReadingBlock::Contents(_)))
        })
        .map(|(index, _)| index + 1)
        .collect();
    let native_outline: Vec<_> = options
        .navigation
        .outline
        .iter()
        .take(2000)
        .filter(|entry| {
            (1..=pages.len()).contains(&entry.page)
                && (included[entry.page - 1] || options.skipped_images.is_some())
                && !entry.title.trim().is_empty()
                && entry.title.chars().count() <= 500
                && entry.depth <= 12
        })
        .collect();
    if !contents_pages.is_empty()
        || outlines
            .iter()
            .zip(included)
            .any(|(&outline, &keep)| outline && keep)
        || !native_outline.is_empty()
    {
        writeln!(
            writer,
            "<nav{english} aria-label=\"Reading copy navigation\"><ul>"
        )?;
        for page in contents_pages {
            writeln!(
                writer,
                r##"<li><a href="#page-{page}">Contents (PDF Page {page})</a></li>"##
            )?;
        }
        for (index, &outline) in outlines.iter().enumerate() {
            if outline && included[index] {
                let page = index + 1;
                writeln!(
                    writer,
                    r##"<li><a href="#page-{page}">Outline (PDF Page {page})</a></li>"##
                )?;
            }
        }
        if !native_outline.is_empty() {
            writeln!(writer, "<li>PDF Bookmarks<ul>")?;
            let mut depth = 0;
            for (index, entry) in native_outline.iter().enumerate() {
                let next_depth = if index == 0 {
                    0
                } else {
                    entry.depth.min(depth + 1)
                };
                if index > 0 {
                    if next_depth > depth {
                        write!(writer, "<ul>")?;
                    } else {
                        write!(writer, "</li>")?;
                        for _ in next_depth..depth {
                            write!(writer, "</ul></li>")?;
                        }
                    }
                }
                depth = next_depth;
                let title = escape_html_text(&entry.title);
                let page = entry.page;
                write!(
                    writer,
                    r##"<li><a href="#page-{page}" dir="auto">{title}</a>"##
                )?;
            }
            write!(writer, "</li>")?;
            for _ in 0..depth {
                write!(writer, "</ul></li>")?;
            }
            writeln!(writer, "</ul></li>")?;
        }
        writeln!(writer, "</ul></nav>")?;
    }
    Ok(())
}

/// Keep source page indices stable across both layouts. Even if a paragraph
/// continues across a page boundary, bookmarks and note backlinks must still
/// address the original page. Resolve destinations before emitting the first link.
pub(super) fn write_html(
    writer: &mut impl Write,
    title: &str,
    source_id: &str,
    partial: bool,
    pages: impl IntoIterator<Item = Vec<ReadingBlock>>,
    labels: &[Option<u32>],
    review_pages: &[PdfPageReview],
    styles: &[ReadingStyles],
    seam_edges: &[ReadingSeamEdges],
    options: ReadingCopyOptions,
) -> std::io::Result<()> {
    let title = escape_html_text(title);
    let mut pages: Vec<_> = pages.into_iter().collect();
    let included = selection(&options, pages.len())?;
    // Apply the same policy to saved layouts before computing navigation,
    // review counts and paragraph joins. The ZIP always includes original.pdf.
    for (index, blocks) in pages.iter_mut().enumerate() {
        for block in blocks.iter_mut() {
            block.demote_chart_axes();
            block.classify_years();
        }
        reflow::separate_entries(blocks, seam_edges.get(index));
        reflow::restore_prose(blocks);
        crate::document_uploads::pdf::visuals::remove_crop_noise(
            blocks,
            labels.get(index).copied().flatten(),
        );
        // Older OCR layouts lack an artwork marker. Inspect only a stored
        // fallback that would otherwise be discarded.
        if ReadingBlock::has_body_text(blocks) {
            blocks.retain_mut(|block| {
                use crate::document_uploads::pdf::visuals;
                if let ReadingBlock::PagePreview {
                    jpeg,
                    art: false,
                    uncovered,
                } = block
                {
                    if !*uncovered {
                        *uncovered = visuals::saved_image(jpeg)
                            .is_some_and(|image| visuals::diagram(&image));
                    }
                    return *uncovered;
                }
                true
            });
        }
    }
    let arabic = predominantly_arabic(
        pages
            .iter()
            .zip(&included)
            .filter_map(|(page, &keep)| keep.then_some(page))
            .flatten()
            .filter_map(|block| match block {
                ReadingBlock::Paragraph(lines) | ReadingBlock::List(lines) => {
                    Some(lines.as_slice())
                }
                ReadingBlock::Heading { text, .. } => Some(std::slice::from_ref(text)),
                _ => None,
            })
            .flatten()
            .flat_map(|text| text.chars()),
    );
    let (language, direction, english) = if arabic {
        ("und-Arab", r#" dir="rtl""#, r#" lang="en" dir="ltr""#)
    } else {
        ("und", "", "")
    };
    let outlines: Vec<_> = pages.iter().map(|blocks| is_outline_page(blocks)).collect();
    let mut headings = HashMap::new();
    for (index, blocks) in pages.iter().enumerate() {
        if outlines[index]
            || blocks
                .iter()
                .any(|block| matches!(block, ReadingBlock::Contents(_)))
        {
            continue;
        }
        for block in blocks {
            if let ReadingBlock::Heading { text, secondary } = block {
                if *secondary && !predominantly_arabic(text.chars()) {
                    continue;
                }
                headings
                    .entry(heading_key(text))
                    .and_modify(|page| *page = None)
                    .or_insert(Some(index + 1));
            }
        }
    }
    recover_contents_rows(&mut pages, &headings, &included);
    mark_cross_page_notes(&mut pages);
    let notes = index_notes(&pages, &included, &options.navigation.notes);
    let mut compounds = HashSet::new();
    for block in pages.iter().flatten() {
        if let ReadingBlock::Paragraph(lines) = block {
            for line in lines {
                collect_compounds(line, &mut compounds);
            }
        }
    }
    let empty_styles = ReadingStyles::new();
    let mut backlinks: HashMap<(usize, usize), Vec<String>> = HashMap::new();
    if !notes.blocks.is_empty() {
        for (index, blocks) in pages.iter().enumerate() {
            if !included[index] {
                continue;
            }
            for (block_index, block) in blocks.iter().enumerate() {
                if let ReadingBlock::Paragraph(lines) = block {
                    let (text, runs) = join_styled_lines(
                        lines,
                        &compounds,
                        styles.get(index).unwrap_or(&empty_styles),
                    );
                    for (target, id) in write_styled(
                        &mut std::io::sink(),
                        &text,
                        &runs,
                        index + 1,
                        block_index + 1,
                        &notes,
                    )? {
                        backlinks.entry(target).or_default().push(id);
                    }
                }
            }
        }
    }
    // PDF page labels are author-supplied. Use the OCR-derived labels only
    // when the PDF has no usable label metadata.
    let native_labels = &options.navigation.labels;
    let valid_labels = native_labels.len() == pages.len()
        && native_labels
            .iter()
            .all(|label| label.chars().count() <= 100)
        && native_labels
            .iter()
            .enumerate()
            .any(|(index, label)| label != &(index + 1).to_string());
    let labels = if valid_labels {
        native_labels
            .iter()
            .map(|label| page_number(label))
            .collect::<Vec<_>>()
    } else {
        labels.to_vec()
    };
    let mut printed_pages = HashMap::new();
    for (index, label) in labels.iter().enumerate() {
        if let Some(label) = label {
            printed_pages
                .entry(*label)
                .and_modify(|page| *page = None)
                .or_insert(Some(index + 1));
        }
    }
    let observed: Vec<_> = labels
        .iter()
        .enumerate()
        .filter_map(|(index, label)| label.map(|number| (index, number)))
        .collect();
    for pair in observed.windows(2).filter(|_| !valid_labels) {
        let [(start, number), (end, last)] = pair else {
            continue;
        };
        let distance = end - start;
        if distance <= 4 && number.checked_add(distance as u32) == Some(*last) {
            for offset in 1..distance {
                printed_pages
                    .entry(number + offset as u32)
                    .and_modify(|page| *page = None)
                    .or_insert(Some(start + offset + 1));
            }
        }
    }
    write_header(writer, &title, language, direction, english)?;
    write_review_notice(
        writer,
        &pages,
        &included,
        &options,
        review_pages,
        partial,
        source_id,
        &printed_pages,
        &headings,
    )?;
    write_navigation(writer, &pages, &included, &outlines, &options, english)?;

    let mut continuations = vec![None; pages.len()];
    writeln!(writer, r#"<span id="reading-copy-start"></span>"#)?;
    for (index, blocks) in pages.iter().enumerate() {
        let page = index + 1;
        if !included[index] && options.skipped_images.is_none() {
            if let Some(end) = omission_end(&included, index) {
                for omitted_page in page..=end {
                    writeln!(writer, r#"<span id="page-{omitted_page}"></span>"#)?;
                }
                let label = if page == end {
                    format!("PDF page {page} omitted from reading copy.")
                } else {
                    format!("PDF pages {page}–{end} omitted from reading copy.")
                };
                writeln!(
                    writer,
                    r#"<p class="export-page-note"{english}>{label}</p>"#
                )?;
            }
            continue;
        }
        if included[index] && review_pages.get(index) == Some(&PdfPageReview::Blank) {
            writeln!(writer, r#"<span id="page-{page}"></span>"#)?;
            continue;
        }
        let continuation_on_this_page = continuations[index];
        if options.continuous {
            if continuation_on_this_page.is_none() {
                writeln!(writer, r#"<span id="page-{page}"></span>"#)?;
                if options.show_source_page_links {
                    write_source_page_link(writer, source_id, page, english)?;
                }
            }
        } else {
            let printed_label = if valid_labels {
                native_labels
                    .get(index)
                    .filter(|label| !label.trim().is_empty())
                    .cloned()
            } else {
                labels
                    .get(index)
                    .copied()
                    .flatten()
                    .map(|number| number.to_string())
            };
            let printed = printed_label.map_or(String::new(), |label| {
                format!(
                    r#" <span class="printed-page">· Printed Page {}</span>"#,
                    escape_html_text(&label)
                )
            });
            writeln!(
                writer,
                r#"<section id="page-{page}"><div class="page-header"><h2 class="page-heading"{english}>PDF Page {page}{printed}</h2>"#
            )?;
            if options.show_source_page_links {
                write_source_page_link(writer, source_id, page, english)?;
            }
        }
        if !options.continuous {
            writeln!(writer, "</div>")?;
        }
        if !included[index] {
            let jpeg = &options
                .skipped_images
                .as_ref()
                .expect("validated images")
                .read(page)?;
            writeln!(
                writer,
                r#"<figure class="preserved-page" id="page-{page}-image">"#
            )?;
            write_source_image(
                writer,
                source_id,
                page,
                jpeg,
                "Image of PDF page",
                options.show_source_page_links,
                None,
            )?;
            writeln!(
                writer,
                r#"<figcaption class="export-page-note"{english}>PDF page {page} included as an image.</figcaption></figure>"#
            )?;
            if !options.continuous {
                writeln!(writer, "</section>")?;
            }
            continue;
        }
        if blocks.is_empty() {
            writeln!(
                writer,
                r#"<p class="export-page-note"{english}>No text recognized on PDF page {page}.</p>"#
            )?;
        }
        let art_page = blocks
            .iter()
            .any(|block| matches!(block, ReadingBlock::PagePreview { art: true, .. }));
        let mut art_text_open = false;
        for (block_index, block) in blocks.iter().enumerate() {
            if continuation_on_this_page == Some(block_index) {
                continue;
            }
            let ordinal = block_index + 1;
            let id = format!("page-{page}-block-{ordinal}");
            if art_page && !art_text_open && !matches!(block, ReadingBlock::PagePreview { .. }) {
                writeln!(
                    writer,
                    "<details><summary{english}>Recognized Text</summary>"
                )?;
                art_text_open = true;
            }
            match block {
                ReadingBlock::Paragraph(lines) => {
                    let mut segments = Vec::new();
                    let mut current_page = index;
                    let mut current_block = block_index;
                    let mut current_lines = lines;
                    let mut separator = "";
                    loop {
                        let (mut text, mut runs) = join_styled_lines(
                            current_lines,
                            &compounds,
                            styles.get(current_page).unwrap_or(&empty_styles),
                        );
                        let next = if !art_page
                            && included.get(current_page + 1) == Some(&true)
                            && pages[current_page][current_block + 1..]
                                .iter()
                                .all(bottom_furniture)
                        {
                            pages.get(current_page + 1).and_then(|next_blocks| {
                                let first = repeated_top_heading(&pages[current_page], next_blocks)
                                    as usize;
                                let ReadingBlock::Paragraph(next_lines) = next_blocks.get(first)?
                                else {
                                    return None;
                                };
                                let at_edges = seam_edges
                                    .get(current_page)
                                    .zip(seam_edges.get(current_page + 1))
                                    .is_some_and(|(left, right)| {
                                        current_lines
                                            .last()
                                            .is_some_and(|line| left.bottom.contains(line.trim()))
                                            && next_lines
                                                .first()
                                                .is_some_and(|line| right.top.contains(line.trim()))
                                    });
                                let (next_text, _) =
                                    join_styled_lines(next_lines, &compounds, &empty_styles);
                                // A superscript reference can follow a sentence-ending period.
                                let previous = runs
                                    .last()
                                    .filter(|run| {
                                        run.end == text.len() && run.flags & STYLE_SUPERSCRIPT != 0
                                    })
                                    .map_or(text.as_str(), |run| &text[..run.start]);
                                reading_continues(previous, &next_text, at_edges)
                                    .then_some((first, next_lines, next_text))
                            })
                        } else {
                            None
                        };
                        let next_separator = next.as_ref().map(|(_, _, next_text)| {
                            let separator = line_separator(&mut text, next_text, &compounds);
                            clip_runs(&mut runs, text.len());
                            separator
                        });
                        segments.push((current_page, current_block, separator, text, runs));
                        let Some((first, next_lines, _)) = next else {
                            break;
                        };
                        current_page += 1;
                        current_block = first;
                        current_lines = next_lines;
                        continuations[current_page] = Some(first);
                        separator = next_separator.unwrap_or(" ");
                    }
                    let attributes = text_attributes(
                        segments.iter().flat_map(|(_, _, _, text, _)| text.chars()),
                    );
                    write!(writer, r#"<p id="{id}" {attributes}>"#)?;
                    for (segment_page, segment_block, separator, text, runs) in &segments {
                        let source_page = segment_page + 1;
                        if *segment_page != index {
                            write!(writer, "{separator}")?;
                            if options.continuous {
                                write!(writer, r#"<span id="page-{source_page}"></span>"#)?;
                            }
                            write!(
                                writer,
                                r#"<span id="page-{source_page}-block-{}" {}>"#,
                                segment_block + 1,
                                text_attributes(text.chars())
                            )?;
                        }
                        write_styled(writer, text, runs, source_page, segment_block + 1, &notes)?;
                        if *segment_page != index {
                            write!(writer, "</span>")?;
                        }
                    }
                    writeln!(writer, "</p>")?;
                    if options.continuous && options.show_source_page_links {
                        for (segment_page, _, _, _, _) in segments.iter().skip(1) {
                            write_source_page_link(writer, source_id, segment_page + 1, english)?;
                        }
                    }
                }
                ReadingBlock::Heading { text, secondary } => {
                    let tag = match (options.continuous, *secondary) {
                        (true, false) => "h2",
                        (true, true) | (false, false) => "h3",
                        (false, true) => "h4",
                    };
                    write!(
                        writer,
                        r#"<{tag} id="{id}" {}>"#,
                        text_attributes(text.chars())
                    )?;
                    write_outline_link(writer, text, outlines[index], &headings)?;
                    writeln!(writer, "</{tag}>")?;
                }
                ReadingBlock::Figure {
                    caption,
                    jpeg,
                    page_width_percent,
                } => {
                    write!(writer, r#"<figure id="{id}">"#)?;
                    write_source_image(
                        writer,
                        source_id,
                        page,
                        jpeg,
                        "Figure from PDF page",
                        options.show_source_page_links,
                        *page_width_percent,
                    )?;
                    if !caption.is_empty() {
                        write!(
                            writer,
                            r#"<figcaption {}>{}</figcaption>"#,
                            text_attributes(caption.chars()),
                            escape_html_text(caption)
                        )?;
                    }
                    writeln!(writer, "</figure>")?;
                }
                ReadingBlock::SectionBreak => {
                    writeln!(writer, r#"<hr class="section-break" id="{id}">"#)?
                }
                ReadingBlock::List(items) => {
                    writeln!(
                        writer,
                        r#"<ul id="{id}" {}>"#,
                        text_attributes(items.iter().flat_map(|item| item.chars()))
                    )?;
                    for item in items {
                        write!(writer, "<li>")?;
                        write_outline_link(writer, item, outlines[index], &headings)?;
                        writeln!(writer, "</li>")?;
                    }
                    writeln!(writer, "</ul>")?;
                }
                ReadingBlock::Contents(entries) => {
                    let attributes =
                        text_attributes(entries.iter().flat_map(|(label, _)| label.chars()));
                    writeln!(writer, r#"<ul class="contents" id="{id}" {attributes}>"#)?;
                    for (label, destination) in entries {
                        let (target, check_number) =
                            contents_target(label, destination, &printed_pages, &headings, &pages);
                        let label = escape_html_text(label);
                        if let Some(target) = target {
                            write!(writer, r##"<li><a href="#page-{target}">{label}</a>"##)?;
                        } else {
                            write!(writer, "<li><span>{label}</span>")?;
                        }
                        match destination {
                            ContentsPage::Number(number) if !check_number => {
                                writeln!(writer, "<span>{number}</span></li>")?
                            }
                            ContentsPage::Number(number) => writeln!(
                                writer,
                                r#"<span class="uncertain-page" title="Unverified page number">{number}</span></li>"#
                            )?,
                            ContentsPage::Uncertain(token) => writeln!(
                                writer,
                                r#"<span class="uncertain-page" title="Unverified page number">{}</span></li>"#,
                                escape_html_text(token)
                            )?,
                        }
                    }
                    writeln!(writer, "</ul>")?;
                }
                ReadingBlock::PagePreview { jpeg, art, .. } => {
                    let supplementary = !art
                        && blocks.iter().any(|b| {
                            !matches!(
                                b,
                                ReadingBlock::PagePreview { .. } | ReadingBlock::SectionBreak
                            )
                        });
                    if supplementary {
                        write!(
                            writer,
                            "<details><summary{english}>Preview PDF Page {page}</summary>"
                        )?;
                    }
                    write!(writer, r#"<figure class="page-preview" id="{id}">"#)?;
                    write_source_image(
                        writer,
                        source_id,
                        page,
                        jpeg,
                        "Image of PDF page",
                        options.show_source_page_links,
                        None,
                    )?;
                    writeln!(writer, "</figure>")?;
                    if supplementary {
                        writeln!(writer, "</details>")?;
                    }
                }
                ReadingBlock::Footnote { text, number } => {
                    write!(
                        writer,
                        r#"<aside id="{id}" role="doc-footnote" {}>{}"#,
                        text_attributes(text.chars()),
                        escape_html_text(text)
                    )?;
                    if let Some(references) = backlinks.get(&(page, ordinal)) {
                        for (index, reference) in references.iter().enumerate() {
                            let label = if references.len() == 1 {
                                format!("Back to Reference for Note {number}")
                            } else {
                                format!("Back to Reference {} for Note {number}", index + 1)
                            };
                            let ordinal = if references.len() == 1 {
                                String::new()
                            } else {
                                format!("<sup>{}</sup>", index + 1)
                            };
                            write!(
                                writer,
                                r##" <a href="#{reference}" role="doc-backlink" aria-label="{label}" title="{label}"{english}>↩{ordinal}</a>"##
                            )?;
                        }
                    }
                    writeln!(writer, "</aside>")?;
                }
                ReadingBlock::Table { rows, headers, rtl } => {
                    write_table(writer, &id, rows, *headers, *rtl, arabic)?
                }
            }
        }
        if art_text_open {
            writeln!(writer, "</details>")?;
        }
        if !options.continuous {
            writeln!(writer, "</section>")?;
        }
    }
    writeln!(writer, "</main></body></html>")
}

fn write_source_image(
    writer: &mut impl Write,
    source_id: &str,
    page: usize,
    jpeg: &str,
    alt: &str,
    link: bool,
    page_width_percent: Option<u8>,
) -> std::io::Result<()> {
    if link {
        write!(
            writer,
            r#"<a href="original.pdf#page={page}" data-papercut-pdf-link="{source_id}:{page}" aria-label="Open Original Page {page}">"#
        )?;
    }
    let size = page_width_percent
        .map(|percent| format!(r#" style="width:{percent}%""#))
        .unwrap_or_default();
    write!(
        writer,
        r#"<img src="data:image/jpeg;base64,{}" alt="{alt} {page}"{size}>"#,
        escape_html_text(jpeg)
    )?;
    if link {
        write!(writer, "</a>")?;
    }
    Ok(())
}

fn write_source_page_link(
    writer: &mut impl Write,
    source_id: &str,
    page: usize,
    english: &str,
) -> std::io::Result<()> {
    writeln!(
        writer,
        r#"<p class="page-links"{english}><a href="original.pdf#page={page}" data-papercut-pdf-link="{source_id}:{page}">Open Original Page {page}</a></p>"#
    )
}

fn text_attributes(text: impl Iterator<Item = char>) -> &'static str {
    if predominantly_arabic(text) {
        r#"dir="rtl" lang="und-Arab""#
    } else {
        r#"dir="auto""#
    }
}

fn repeated_top_heading(previous: &[ReadingBlock], next: &[ReadingBlock]) -> bool {
    matches!((previous.first(), next.first()),
        (Some(ReadingBlock::Heading { text: first, .. }), Some(ReadingBlock::Heading { text: second, .. }))
        if first == second)
}

fn bottom_furniture(block: &ReadingBlock) -> bool {
    match block {
        ReadingBlock::Footnote { .. } => true,
        ReadingBlock::Paragraph(lines) => {
            matches!(lines.as_slice(), [line] if page_number(line).is_some())
        }
        _ => false,
    }
}

pub(super) fn line_separator(
    text: &mut String,
    next: &str,
    compounds: &HashSet<String>,
) -> &'static str {
    if next.starts_with([',', '،', '؛', ';']) {
        return "";
    }
    match visual_line_join(text, next, compounds) {
        LineJoin::Space => " ",
        LineJoin::RemoveHyphen => {
            text.pop();
            ""
        }
        LineJoin::Joined => {
            if text.ends_with('\u{ad}') {
                text.pop();
            }
            ""
        }
    }
}

#[cfg(test)]
pub(super) fn join_lines(lines: &[String], compounds: &HashSet<String>) -> String {
    join_styled_lines(lines, compounds, &ReadingStyles::new()).0
}

fn clip_runs(runs: &mut Vec<TextStyleRun>, length: usize) {
    runs.retain_mut(|run| {
        run.end = run.end.min(length);
        run.start < run.end
    });
}

fn join_styled_lines(
    lines: &[String],
    compounds: &HashSet<String>,
    styles: &ReadingStyles,
) -> (String, Vec<TextStyleRun>) {
    let mut text = String::new();
    let mut runs = Vec::new();
    for line in lines
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
    {
        if !text.is_empty() {
            let separator = line_separator(&mut text, line, compounds);
            clip_runs(&mut runs, text.len());
            text.push_str(separator);
        }
        let offset = text.len();
        if let Some(known) = styles.get(line) {
            runs.extend(known.iter().cloned().map(|mut run| {
                run.start += offset;
                run.end += offset;
                run
            }));
        }
        text.push_str(line);
    }
    (text, runs)
}

/// Stored rows already follow reading order. Set the grid direction once
/// so a misread first cell like C932 cannot flip an Arabic table. Cells
/// resolve their own text direction for embedded codes and punctuation.
fn write_table(
    writer: &mut impl Write,
    id: &str,
    rows: &[Vec<Option<String>>],
    headers: usize,
    stored_rtl: Option<bool>,
    document_rtl: bool,
) -> std::io::Result<()> {
    let letters = rows
        .iter()
        .flatten()
        .flatten()
        .flat_map(|cell| cell.chars());
    let direction = if stored_rtl
        .unwrap_or_else(|| crate::document_uploads::pdf::right_to_left(letters, document_rtl))
    {
        "rtl"
    } else {
        "ltr"
    };
    let spans = rows.get(..headers).and_then(header_spans);
    writeln!(
        writer,
        r#"<div class="table-scroll" dir="{direction}"><table id="{id}" dir="{direction}">"#
    )?;
    for (index, cells) in rows.into_iter().enumerate() {
        if index == 0 && headers > 0 {
            writeln!(writer, "<thead>")?;
        }
        if index == headers {
            if headers > 0 {
                writeln!(writer, "</thead>")?;
            }
            writeln!(writer, "<tbody>")?;
        }
        writeln!(writer, "<tr>")?;
        for (column, cell) in cells.into_iter().enumerate() {
            let text = escape_html_text(cell.as_deref().unwrap_or(""));
            let (rowspan, colspan) = spans
                .as_ref()
                .and_then(|grid| grid.get(index))
                .map_or((1, 1), |row| row[column]);
            if colspan == 0 {
                continue;
            }
            if rowspan > 1 {
                writeln!(
                    writer,
                    r#"<th scope="col" rowspan="{rowspan}" dir="auto">{text}</th>"#
                )?;
            } else if colspan > 1 {
                writeln!(
                    writer,
                    r#"<th scope="colgroup" dir="auto" colspan="{colspan}">{text}</th>"#
                )?;
            } else if index < headers {
                writeln!(writer, r#"<th scope="col" dir="auto">{text}</th>"#)?;
            } else {
                writeln!(writer, r#"<td dir="auto">{text}</td>"#)?;
            }
        }
        writeln!(writer, "</tr>")?;
    }
    writeln!(writer, "</tbody></table></div>")
}

/// A group extends through empty slots with labels beneath them. A leaf
/// covers the remaining tiers vertically. Reject orphan slots or subgroups
/// crossing a parent boundary instead of hiding a potentially meaningful cell.
fn header_spans(rows: &[Vec<Option<String>>]) -> Option<Vec<Vec<(usize, usize)>>> {
    if rows.len() < 2 {
        return None;
    }
    let width = rows[0].len();
    if !rows.iter().all(|row| row.len() == width) {
        return None;
    }
    let mut last = vec![0; width];
    for (level, row) in rows.iter().enumerate() {
        for (i, label) in row.iter().enumerate() {
            if label.is_some() {
                last[i] = level;
            }
        }
    }
    let mut grid = vec![vec![(0, 0); width]; rows.len()];
    let mut boundaries = vec![false; width];
    for (level, row) in rows.iter().enumerate() {
        let mut group: Option<usize> = None;
        for (i, label) in row.iter().enumerate() {
            if boundaries[i] {
                group = None;
            }
            if label.is_some() {
                boundaries[i] = true;
                let leaf = last[i] == level;
                grid[level][i] = (if leaf { rows.len() - level } else { 1 }, 1);
                group = (!leaf).then_some(i);
            } else if last[i] < level {
                group = None;
            } else if last[i] > level {
                grid[level][group?].1 += 1;
            } else {
                return None;
            }
        }
    }
    Some(grid)
}

#[test]
fn nested_headers_span_only_their_own_columns() {
    let row = |labels: [&str; 5]| {
        labels
            .map(|v| (!v.is_empty()).then(|| v.to_owned()))
            .to_vec()
    };
    let mut rows = vec![
        row(["المدينة", "السنة", "", "", ""]),
        row(["", "الشمال", "", "الجنوب", ""]),
        row(["", "صباح", "مساء", "صباح", "مساء"]),
        row(["عدن", "١", "٢", "٣", "٤"]),
    ];
    let mut html = vec![];
    write_table(&mut html, "example", &rows, 3, None, true).unwrap();
    let html = String::from_utf8(html).unwrap();
    assert!(html.contains("rowspan=\"3\""));
    assert_eq!(html.matches("colspan=\"4\"").count(), 1);
    assert_eq!(html.matches("colspan=\"2\"").count(), 2);
    assert_eq!(html.matches("<td ").count(), 5);
    rows[0] = row(["المدينة", "السنة", "", "المجموع", ""]);
    rows[1][3] = None;
    assert!(header_spans(&rows[..3]).is_none());
}

#[test]
fn table_direction_uses_all_cells_and_falls_back_for_numbers() {
    for (labels, document_rtl, expected) in [
        (["C932", "عدن", "دمشق"], false, "rtl"),
        (["رمز", "North Pier", "East Steps"], true, "ltr"),
        (["١٢", "34", "۵۶"], true, "rtl"),
        (["١٢", "34", "۵۶"], false, "ltr"),
    ] {
        let rows = labels.map(|label| vec![Some(label.to_owned()), None, Some("١٢".into())]);
        let mut output = Vec::new();
        write_table(&mut output, "grid", &rows, 1, None, document_rtl).unwrap();
        let html = String::from_utf8(output).unwrap();
        assert!(html.contains(&format!(
            r#"<div class="table-scroll" dir="{expected}"><table id="grid" dir="{expected}">"#
        )));
        assert!(html.contains(r#"<th scope="col" dir="auto">١٢</th>"#));
        assert!(html.contains(r#"<td dir="auto"></td>"#));
    }
}

#[test]
fn stored_column_order_beats_surrounding_language() {
    let rows = vec![vec![Some("عدن".into()), Some("١٢".into())]];
    let mut out = Vec::new();
    write_table(&mut out, "grid", &rows, 0, Some(false), true).unwrap();
    assert!(String::from_utf8(out)
        .unwrap()
        .contains(r#"<table id="grid" dir="ltr">"#));
}
