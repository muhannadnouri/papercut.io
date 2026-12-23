use super::review::{omission_end, write_review_notice};
use super::tables::write_table;
use super::*;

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
h1, h2, h3, h4, p, li, figcaption {{ overflow-wrap: anywhere }}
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
    reflow::prepare_pages(&mut pages, labels, seam_edges);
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
    let headings = index_headings(&pages, &outlines);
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
    let backlinks = index_backlinks(&pages, &included, styles, &compounds, &notes)?;
    let (display_labels, printed_pages) =
        page_labels(&options.navigation.labels, labels, pages.len());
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

    let mut flow = ParagraphFlow {
        pages: &pages,
        included: &included,
        styles,
        seam_edges,
        compounds: &compounds,
        continuations: vec![None; pages.len()],
    };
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
        let continuation_on_this_page = flow.continuations[index];
        if options.continuous {
            if continuation_on_this_page.is_none() {
                writeln!(writer, r#"<span id="page-{page}"></span>"#)?;
                if options.show_source_page_links {
                    write_source_page_link(writer, source_id, page, english)?;
                }
            }
        } else {
            let printed_label = display_labels.get(index).and_then(Option::as_deref);
            let printed = printed_label.map_or(String::new(), |label| {
                format!(
                    r#" <span class="printed-page">· Printed Page {}</span>"#,
                    escape_html_text(label)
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
                    let segments = flow.segments(index, block_index, lines, art_page);
                    let attributes =
                        text_attributes(segments.iter().flat_map(|part| part.text.chars()));
                    write!(writer, r#"<p id="{id}" {attributes}>"#)?;
                    for part in &segments {
                        let Segment {
                            page: segment_page,
                            block: segment_block,
                            separator,
                            text,
                            runs,
                        } = part;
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
                        for part in segments.iter().skip(1) {
                            write_source_page_link(writer, source_id, part.page + 1, english)?;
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

/// Resolve note links with the same styled text used by the body writer.
fn index_backlinks(
    pages: &[Vec<ReadingBlock>],
    included: &[bool],
    styles: &[ReadingStyles],
    compounds: &HashSet<String>,
    notes: &NoteIndex,
) -> std::io::Result<HashMap<(usize, usize), Vec<String>>> {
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
                        compounds,
                        styles.get(index).unwrap_or(&empty_styles),
                    );
                    for (target, id) in write_styled(
                        &mut std::io::sink(),
                        &text,
                        &runs,
                        index + 1,
                        block_index + 1,
                        notes,
                    )? {
                        backlinks.entry(target).or_default().push(id);
                    }
                }
            }
        }
    }
    Ok(backlinks)
}

// Join text before emitting markup so a cross-page word keeps its styles
// and both source anchors. Consumed blocks must not be printed a second time.
struct ParagraphFlow<'a> {
    pages: &'a [Vec<ReadingBlock>],
    included: &'a [bool],
    styles: &'a [ReadingStyles],
    seam_edges: &'a [ReadingSeamEdges],
    compounds: &'a HashSet<String>,
    continuations: Vec<Option<usize>>,
}

struct Segment {
    page: usize,
    block: usize,
    separator: &'static str,
    text: String,
    runs: Vec<TextStyleRun>,
}

impl ParagraphFlow<'_> {
    fn segments(
        &mut self,
        index: usize,
        block_index: usize,
        lines: &[String],
        art_page: bool,
    ) -> Vec<Segment> {
        let empty_styles = ReadingStyles::new();
        let mut segments = Vec::new();
        let mut current_page = index;
        let mut current_block = block_index;
        let mut current_lines = lines;
        let mut separator = "";
        loop {
            let (mut text, mut runs) = join_styled_lines(
                current_lines,
                self.compounds,
                self.styles.get(current_page).unwrap_or(&empty_styles),
            );
            let next = if !art_page
                && self.included.get(current_page + 1) == Some(&true)
                && self.pages[current_page][current_block + 1..]
                    .iter()
                    .all(bottom_furniture)
            {
                self.pages.get(current_page + 1).and_then(|next_blocks| {
                    let first =
                        repeated_top_heading(&self.pages[current_page], next_blocks) as usize;
                    let ReadingBlock::Paragraph(next_lines) = next_blocks.get(first)? else {
                        return None;
                    };
                    let at_edges = self
                        .seam_edges
                        .get(current_page)
                        .zip(self.seam_edges.get(current_page + 1))
                        .is_some_and(|(left, right)| {
                            current_lines
                                .last()
                                .is_some_and(|line| left.bottom.contains(line.trim()))
                                && next_lines
                                    .first()
                                    .is_some_and(|line| right.top.contains(line.trim()))
                        });
                    let (next_text, _) =
                        join_styled_lines(next_lines, self.compounds, &empty_styles);
                    // A superscript reference can follow a sentence-ending period.
                    let previous = runs
                        .last()
                        .filter(|run| run.end == text.len() && run.flags & STYLE_SUPERSCRIPT != 0)
                        .map_or(text.as_str(), |run| &text[..run.start]);
                    reading_continues(previous, &next_text, at_edges)
                        .then_some((first, next_lines, next_text))
                })
            } else {
                None
            };
            let next_separator = next.as_ref().map(|(_, _, next_text)| {
                let separator = line_separator(&mut text, next_text, self.compounds);
                clip_runs(&mut runs, text.len());
                separator
            });
            segments.push(Segment {
                page: current_page,
                block: current_block,
                separator,
                text,
                runs,
            });
            let Some((first, next_lines, _)) = next else {
                break;
            };
            current_page += 1;
            current_block = first;
            current_lines = next_lines;
            self.continuations[current_page] = Some(first);
            separator = next_separator.unwrap_or(" ");
        }
        segments
    }
}
