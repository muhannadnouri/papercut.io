use super::html::{join_lines, line_separator};
use super::*;
use crate::document_uploads::pdf::ReadingMargins;
use std::io::Cursor;

#[test]
fn rebuilds_wrapped_words_and_preserves_observed_compounds() {
    let mut compounds = HashSet::new();
    collect_compounds("A well-known example", &mut compounds);
    let lines = ["A docu-", "ment has a well-", "known title."].map(str::to_owned);
    assert_eq!(
        join_lines(&lines, &compounds),
        "A document has a well-known title."
    );
    let mut text = "A docu-".to_owned();
    assert_eq!(line_separator(&mut text, "ment", &compounds), "");
    assert_eq!(text, "A docu");
}

#[test]
fn removes_repeated_edge_furniture_and_keeps_sequential_print_labels() {
    let mut pages = (10..13)
        .map(|number| {
            vec![
                ReadingBlock::Paragraph(vec![
                    "Long Running Header Listing Multiple Authors And Contributors To The Volume"
                        .into(),
                    "Body text remains.".into(),
                ]),
                ReadingBlock::Paragraph(vec![number.to_string()]),
            ]
        })
        .collect::<Vec<_>>();
    let edges = (10..13)
        .map(|number| ReadingMargins {
            top: vec![
                "Long Running Header Listing Multiple Authors And Contributors To The Volume"
                    .into(),
            ],
            bottom: vec![number.to_string()],
        })
        .collect::<Vec<_>>();
    let labels = remove_running_furniture(&mut pages, &edges);
    assert_eq!(labels, vec![Some(10), Some(11), Some(12)]);
    assert!(pages
        .iter()
        .all(|page| page == &[ReadingBlock::Paragraph(vec!["Body text remains.".into()])]));
}

#[test]
fn rejects_conflicting_print_number_runs_inside_a_stable_sequence() {
    let numbers = [1, 2, 3, 4, 20, 21, 7, 8, 9, 10, 1, 2];
    let edges: Vec<_> = numbers
        .iter()
        .map(|number| ReadingMargins {
            bottom: vec![number.to_string()],
            ..Default::default()
        })
        .collect();
    let mut pages: Vec<_> = edges
        .iter()
        .map(|lines| vec![ReadingBlock::Paragraph(lines.bottom.clone())])
        .collect();
    let labels = remove_running_furniture(&mut pages, &edges);
    assert_eq!(&labels[4..6], &[None, None]);
    assert_eq!(&labels[6..10], &[Some(7), Some(8), Some(9), Some(10)]);
    assert_eq!(&labels[10..], &[Some(1), Some(2)]);
    assert_eq!(pages[4], vec![ReadingBlock::Paragraph(vec!["20".into()])]);
}

#[test]
fn arabic_numbers_and_direction_preserve_verified_destinations() {
    let mut pages = vec![
        vec![ReadingBlock::Contents(vec![
            (
                "تاريخ العلوم العربية الحديثة".into(),
                ContentsPage::Number(12),
            ),
            ("النتائج النهائية للدراسة".into(), ContentsPage::Number(13)),
            (
                "عنوان غير مؤكد".into(),
                ContentsPage::Uncertain("YV".into()),
            ),
        ])],
        vec![ReadingBlock::Paragraph(vec![
            "PDF تاريخ العلوم العربية الحديثة.".into(),
            "٩".into(),
            "١٢".into(),
        ])],
        vec![ReadingBlock::Paragraph(vec![
            "وهذا نص عربي آخر.".into(),
            "۱۳".into(),
        ])],
    ];
    let labels = remove_running_furniture(
        &mut pages,
        &[
            Default::default(),
            ReadingMargins {
                bottom: vec!["٩".into(), "١٢".into()],
                ..Default::default()
            },
            ReadingMargins {
                bottom: vec!["۱۳".into()],
                ..Default::default()
            },
        ],
    );
    assert!(
        matches!(&pages[1][0], ReadingBlock::Paragraph(lines) if lines.last().is_some_and(|line| line == "٩"))
    );
    assert_eq!(labels, vec![None, Some(12), Some(13)]);
    let mut html = Vec::new();
    write_html(
        &mut html,
        "كتاب",
        "source",
        false,
        pages,
        &labels,
        &[],
        &[],
        &[],
        ReadingCopyOptions::default(),
    )
    .unwrap();
    let html = String::from_utf8(html).unwrap();
    assert!(html.contains(r#"<html lang="und-Arab" dir="rtl">"#));
    assert!(html.contains("h1, h2, h3, h4, p, li, figcaption { overflow-wrap: anywhere }"));
    assert!(html.contains(r#"<p id="page-2-block-1" dir="rtl" lang="und-Arab">PDF تاريخ العلوم"#));
    assert!(html.contains(r##"<a href="#page-2">تاريخ العلوم العربية الحديثة</a>"##));
    assert!(html.contains(r#"<span>النتائج النهائية للدراسة</span><span class="uncertain-page""#));
    assert!(html.contains(r#"<span>عنوان غير مؤكد</span><span class="uncertain-page""#));
    assert!(html.contains(r#"<h2 class="page-heading" lang="en" dir="ltr">PDF Page 2"#));
    assert!(!html.contains("١٢</p>"));
    assert_eq!(page_number("١ ۲٣"), Some(123));
    assert_eq!(page_number("١٢Y"), None);
    assert_eq!(page_number("٥٠٠٠٠٠٠٠٠٠"), None);
    let legacy: ReadingBlock =
        serde_json::from_str(r#"{"kind":"contents","value":[["Title",12]]}"#).unwrap();
    assert_eq!(
        legacy,
        ReadingBlock::Contents(vec![("Title".into(), ContentsPage::Number(12))])
    );
}

#[test]
fn links_contents_only_with_unambiguous_page_or_heading_evidence() {
    let mut html = Vec::new();
    let pages = vec![
        vec![ReadingBlock::Contents(vec![
            ("First".into(), ContentsPage::Number(11)),
            ("Ambiguous".into(), ContentsPage::Number(20)),
            ("Unknown".into(), ContentsPage::Number(50)),
            ("II. A Chapter Title".into(), ContentsPage::Number(80)),
        ])],
        vec![ReadingBlock::Heading {
            text: "A Chapter Title".into(),
            secondary: false,
        }],
        vec![],
        vec![],
        vec![],
        vec![],
    ];
    write_html(
        &mut html,
        "Manual",
        "source",
        false,
        pages,
        &[None, Some(10), None, Some(12), Some(20), Some(20)],
        &[],
        &[],
        &[],
        ReadingCopyOptions::default(),
    )
    .unwrap();
    let html = String::from_utf8(html).unwrap();
    assert!(html.contains(r##"<a href="#page-3">First</a>"##));
    assert!(html.contains(r#"<h2 class="page-heading">PDF Page 2 <span class="printed-page">· Printed Page 10</span></h2>"#));
    assert!(!html.contains("class=\"page-links\""));
    assert!(html.contains(r#"<span>Ambiguous</span><span class="uncertain-page" title="Unverified page number">20</span>"#));
    assert!(html.contains(r#"<span>Unknown</span><span class="uncertain-page" title="Unverified page number">50</span>"#));
    assert!(html.contains(r##"<a href="#page-2">II. A Chapter Title</a>"##));
}

#[test]
fn omitted_ranges_share_one_detail_and_retain_every_page_anchor() {
    for continuous in [false, true] {
        let mut bytes = Vec::new();
        write_html(
            &mut bytes,
            "Example",
            "source",
            false,
            vec![vec![ReadingBlock::Paragraph(vec!["Text".into()])]; 10],
            &[],
            &[],
            &[],
            &[],
            ReadingCopyOptions {
                continuous,
                selected_pages: Some(vec![3, 5, 8]),
                ..Default::default()
            },
        )
        .unwrap();
        let html = String::from_utf8(bytes).unwrap();
        assert_eq!(html.matches("Omitted from this copy").count(), 4);
        for (start, label) in [
            (1, "PDF Pages 1–2"),
            (4, "PDF Page 4"),
            (6, "PDF Pages 6–7"),
            (9, "PDF Pages 9–10"),
        ] {
            assert!(html.contains(&format!(r##"href="#page-{start}">{label}</a> · Omitted from this copy · <a href="original.pdf#page={start}" data-papercut-pdf-link="source:{start}""##)));
        }
        for page in 1..=10 {
            assert_eq!(html.matches(&format!(r#"id="page-{page}""#)).count(), 1);
        }
    }
}

#[test]
fn selection_preserves_page_anchors_without_joining_or_linking_omitted_text() {
    let pages = vec![
        vec![ReadingBlock::Paragraph(vec![
            "The work [1] continued".into()
        ])],
        vec![
            ReadingBlock::Paragraph(vec!["نص عربي ".repeat(30)]),
            ReadingBlock::Footnote {
                number: 1,
                text: "Excluded note.".into(),
            },
        ],
        vec![ReadingBlock::Paragraph(vec!["after the interval.".into()])],
    ];
    let mut image = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(&mut image)
        .encode_image(&image::RgbImage::new(16, 16))
        .unwrap();
    for continuous in [false, true] {
        for include_images in [false, true] {
            let options = ReadingCopyOptions {
                continuous,
                navigation: PdfNavigation {
                    outline: vec![OutlineEntry {
                        title: "Skipped chapter".into(),
                        page: 2,
                        depth: 0,
                    }],
                    ..Default::default()
                },
                selected_pages: Some(vec![1, 3]),
                skipped_images: include_images.then(|| {
                    let mut images = images::StagedImages::new(tempfile::tempdir().unwrap());
                    images.add(2, &STANDARD.encode(&image)).unwrap();
                    images
                }),
                ..Default::default()
            };
            let mut bytes = Vec::new();
            write_html(
                &mut bytes,
                "Example",
                "source",
                false,
                pages.clone(),
                &[],
                &[
                    PdfPageReview::Flagged,
                    PdfPageReview::Unflagged,
                    PdfPageReview::MissingGeometry,
                ],
                &[],
                &[],
                options,
            )
            .unwrap();
            let html = String::from_utf8(bytes).unwrap();
            for page in 1..=3 {
                assert_eq!(html.matches(&format!(r#"id="page-{page}""#)).count(), 1);
            }
            assert!(!html.contains("Excluded note."));
            assert!(html.contains(r#"<html lang="und">"#));
            assert_eq!(html.contains("Skipped chapter"), include_images);
            assert!(!html.contains(r##"href="#page-2-block-1" role="doc-noteref""##));
            assert!(html.contains("Pages Selected: 2 of 3"));
            assert!(html.contains("Pages to Review: 2"));
            assert!(html.contains("Layout information unavailable"));
            assert_eq!(html.contains("included as an image."), include_images);
            assert_eq!(html.contains("omitted from reading copy."), !include_images);
            assert!(html.contains("continued</p>"));
            assert!(html.contains("after the interval."));
        }
    }
    for pages in [vec![], vec![0], vec![1, 1], vec![4]] {
        assert!(selection(
            &ReadingCopyOptions {
                selected_pages: Some(pages),
                ..Default::default()
            },
            3
        )
        .is_err());
    }
    let mut images = images::StagedImages::new(tempfile::tempdir().unwrap());
    assert!(images.add(2, "bad image").is_err());
    assert!(selection(
        &ReadingCopyOptions {
            selected_pages: Some(vec![1, 3]),
            skipped_images: Some(images),
            ..Default::default()
        },
        3
    )
    .is_err());
}

#[test]
fn native_navigation_disambiguates_notes_and_preserves_reference_return_links() {
    let pages = vec![
        vec![
            ReadingBlock::Paragraph(vec!["One [7] and another [7].".into()]),
            ReadingBlock::Footnote {
                number: 7,
                text: "Unrelated note".into(),
            },
        ],
        vec![ReadingBlock::Footnote {
            number: 7,
            text: "Linked note".into(),
        }],
    ];
    for continuous in [false, true] {
        let mut html = Vec::new();
        write_html(
            &mut html,
            "Manual",
            "source",
            false,
            pages.clone(),
            &[],
            &[],
            &[],
            &[],
            ReadingCopyOptions {
                continuous,
                navigation: PdfNavigation {
                    labels: vec!["iv".into(), "12".into()],
                    outline: vec![
                        OutlineEntry {
                            title: "First <chapter>".into(),
                            page: 1,
                            depth: 0,
                        },
                        OutlineEntry {
                            title: "Second".into(),
                            page: 2,
                            depth: 1,
                        },
                    ],
                    notes: vec![NativeNote {
                        page: 1,
                        number: 7,
                        target_page: 2,
                    }],
                },
                ..Default::default()
            },
        )
        .unwrap();
        let html = String::from_utf8(html).unwrap();
        assert_eq!(
            html.matches(r##"href="#page-2-block-1" role="doc-noteref""##)
                .count(),
            2
        );
        for index in 1..=2 {
            let id = format!("page-1-block-1-ref-{index}");
            assert!(html.contains(&format!(r#"id="{id}""#)));
            assert!(html.contains(&format!(r##"href="#{id}" role="doc-backlink""##)));
        }
        assert!(html.contains("First &lt;chapter&gt;"));
        assert!(html.contains(r##"<ul><li><a href="#page-2""##));
        assert_eq!(html.contains("Printed Page iv"), !continuous);
        assert!(!html.contains(r##"href="#page-1-block-2" role="doc-noteref""##));
    }
}

#[test]
fn preserves_native_emphasis_and_links_superscript_notes() {
    let mut html = Vec::new();
    let line = "Café7".to_owned();
    let styles = ReadingStyles::from([(
        line.clone(),
        vec![
            TextStyleRun {
                start: 0,
                end: 5,
                flags: STYLE_BOLD | STYLE_ITALIC,
            },
            TextStyleRun {
                start: 5,
                end: 6,
                flags: STYLE_SUPERSCRIPT,
            },
        ],
    )]);
    write_html(
        &mut html,
        "Manual",
        "source",
        false,
        [vec![
            ReadingBlock::Paragraph(vec![line]),
            ReadingBlock::Footnote {
                number: 7,
                text: "7 Note".into(),
            },
        ]],
        &[],
        &[],
        &[styles],
        &[],
        ReadingCopyOptions::default(),
    )
    .unwrap();
    let html = String::from_utf8(html).unwrap();
    assert!(html.contains(r##"<strong><em>Café</em></strong><sup><a id="page-1-block-1-ref-1" href="#page-1-block-2" role="doc-noteref">7</a></sup>"##));
    let imported = crate::document_uploads::sanitize_html(&html);
    assert!(imported.contains("<strong><em>Café</em></strong><sup>"));
    assert!(imported.contains(r##"href="#page-1-block-2""##));
    assert!(imported.contains(r#"role="doc-footnote""#));
}

#[test]
fn links_numberless_outlines_to_unique_destination_headings() {
    let heading = |text: &str| ReadingBlock::Heading {
        text: text.into(),
        secondary: false,
    };
    let mut html = Vec::new();
    write_html(
        &mut html,
        "Manual",
        "source",
        false,
        [
            vec![
                heading("Outline"),
                heading("I. Start"),
                heading("II. Work"),
                heading("III. End"),
                heading("IV. Review"),
            ],
            vec![
                heading("I START"),
                ReadingBlock::Paragraph(vec!["The body begins here.".into()]),
            ],
        ],
        &[],
        &[],
        &[],
        &[],
        ReadingCopyOptions::default(),
    )
    .unwrap();
    let html = String::from_utf8(html).unwrap();
    assert!(html.contains(r##"<a href="#page-2">I. Start</a>"##));
}

#[test]
fn both_export_options_keep_a_three_page_sentence_and_source_navigation() {
    let paragraph = |text: &str| ReadingBlock::Paragraph(vec![text.into()]);
    let pages = vec![
        vec![paragraph("The expedition followed the river,")],
        vec![
            serde_json::from_str(r#"{"kind":"pagePreview","value":{"jpeg":"/9j/legacy"}}"#)
                .unwrap(),
            paragraph("through the winding valley and across"),
        ],
        vec![
            paragraph("the bridge before returning."),
            ReadingBlock::Figure {
                caption: "A bridge".into(),
                jpeg: "/9j/example".into(),
                page_width_percent: Some(15),
            },
        ],
    ];
    let seams = [
        ReadingSeamEdges {
            bottom: HashSet::from(["The expedition followed the river,".into()]),
            ..Default::default()
        },
        ReadingSeamEdges {
            top: HashSet::from(["through the winding valley and across".into()]),
            bottom: HashSet::from(["through the winding valley and across".into()]),
            ..Default::default()
        },
        ReadingSeamEdges {
            top: HashSet::from(["the bridge before returning.".into()]),
            ..Default::default()
        },
    ];
    for continuous in [false, true] {
        for show_source_page_links in [false, true] {
            let mut html = Vec::new();
            write_html(
                &mut html,
                "Manual",
                "source",
                false,
                pages.clone(),
                &[],
                &[],
                &[],
                &seams,
                ReadingCopyOptions {
                    continuous,
                    show_source_page_links,
                    ..Default::default()
                },
            )
            .unwrap();
            let html = String::from_utf8(html).unwrap();
            let paragraph = html
                .split("The expedition")
                .nth(1)
                .unwrap()
                .split("</p>")
                .next()
                .unwrap();
            assert!(!html.contains("/9j/legacy"));
            assert!(paragraph.contains("through the winding valley and across"));
            assert!(paragraph.contains("the bridge before returning."));
            for page in 1..=3 {
                assert_eq!(html.matches(&format!(r#"id="page-{page}""#)).count(), 1);
            }
            assert_eq!(html.contains("PDF Page 2</h2>"), !continuous);
            assert_eq!(
                html.contains("Open Original Page 2"),
                show_source_page_links
            );
            assert!(html.contains("Open Original PDF"));
            assert!(html.contains("data:image/jpeg;base64,/9j/example"));
            assert!(html.contains(r#"style="width:15%""#));
            assert_eq!(
                html.matches("data-papercut-pdf-link=").count(),
                if show_source_page_links { 5 } else { 1 }
            );
            assert_eq!(
                html.matches("through the winding valley and across")
                    .count(),
                1
            );
        }
    }
}

#[test]
fn arabic_prose_keeps_review_warnings_and_only_necessary_previews() {
    let prose = ReadingBlock::Paragraph(vec![
        "عند غروب الشمس عاد المسافرون إلى القرية بعد رحلة طويلة.".into(),
    ]);
    let preview = |jpeg: &str, uncovered| ReadingBlock::PagePreview {
        jpeg: jpeg.into(),
        art: false,
        uncovered,
    };
    for continuous in [true, false] {
        let mut html = Vec::new();
        write_html(
            &mut html,
            "كتاب",
            "source",
            true,
            [
                vec![preview("/9j/legacy", false), prose.clone()],
                vec![preview("/9j/artwork", true), prose.clone()],
                vec![
                    preview("/9j/short", false),
                    ReadingBlock::Paragraph(vec!["١٢".into()]),
                ],
                vec![
                    ReadingBlock::PagePreview {
                        jpeg: "/9j/cover".into(),
                        art: true,
                        uncovered: false,
                    },
                    prose.clone(),
                ],
            ],
            &[],
            &[PdfPageReview::Flagged; 4],
            &[],
            &[],
            ReadingCopyOptions {
                continuous,
                ..Default::default()
            },
        )
        .unwrap();
        let html = String::from_utf8(html).unwrap();
        assert!(html.contains(r#"dir="rtl""#));
        assert!(!html.contains("/9j/legacy"));
        assert!(html.contains("Pages to Review: 4"));
        assert!(html.contains("Check recognized text"));
        for (page, jpeg) in [(2, "/9j/artwork"), (3, "/9j/short")] {
            let summary = format!(
                r#"<details><summary lang="en" dir="ltr">Preview PDF Page {page}</summary>"#
            );
            let (_, rest) = html.split_once(&summary).unwrap();
            assert!(rest.split_once("</details>").unwrap().0.contains(jpeg));
        }
        assert!(html.contains("/9j/cover"));
        assert!(!html.contains("Preview PDF Page 4"));
        assert!(html.contains("Recognized Text</summary>"));
    }
}

#[test]
fn blank_pages_keep_anchors_and_unrecognized_pages_keep_source_images() {
    for continuous in [false, true] {
        let mut html = Vec::new();
        write_html(
            &mut html,
            "Manual",
            "source",
            true,
            [
                vec![
                    ReadingBlock::Paragraph(vec!["Body text.".into()]),
                    ReadingBlock::SectionBreak,
                    ReadingBlock::PagePreview {
                        jpeg: "/9j/preview".into(),
                        art: false,
                        uncovered: false,
                    },
                    ReadingBlock::Figure {
                        caption: String::new(),
                        jpeg: "/9j/crop".into(),
                        page_width_percent: Some(30),
                    },
                ],
                vec![],
                vec![ReadingBlock::PagePreview {
                    jpeg: "/9j/example".into(),
                    art: true,
                    uncovered: false,
                }],
            ],
            &[],
            &[
                PdfPageReview::Unflagged,
                PdfPageReview::Blank,
                PdfPageReview::Flagged,
            ],
            &[],
            &[],
            ReadingCopyOptions {
                continuous,
                ..Default::default()
            },
        )
        .unwrap();
        let html = String::from_utf8(html).unwrap();
        assert!(html.contains(r#"<span id="page-2"></span>"#));
        assert!(html.contains(r#"<hr class="section-break" id="page-1-block-2">"#));
        let preview = html.split_once("Preview PDF Page 1</summary>").unwrap().1;
        let (inside, after) = preview.split_once("</details>").unwrap();
        assert!(inside.contains("/9j/preview"));
        assert!(after.contains("/9j/crop"));
        assert!(!html.contains("Preview PDF Page 3</summary>"));
        assert!(!html.contains("No text recognized on PDF page 2"));
        assert!(html.contains("Pages to Review: 1"));
        assert!(html.contains("PDF preview included. No text recognized"));
        assert_eq!(html.matches("Open Original Page 3").count(), 1);
        assert!(html.contains(r#"<figure class="page-preview" id="page-3-block-1">"#));
    }
}

#[test]
fn superscript_after_a_completed_sentence_does_not_join_the_next_page() {
    let text = "The work was complete.7".to_owned();
    let next = "A separate paragraph begins.".to_owned();
    let styles = ReadingStyles::from([(
        text.clone(),
        vec![TextStyleRun {
            start: text.len() - 1,
            end: text.len(),
            flags: STYLE_SUPERSCRIPT,
        }],
    )]);
    let seams = [
        ReadingSeamEdges {
            bottom: HashSet::from([text.clone()]),
            ..Default::default()
        },
        ReadingSeamEdges {
            top: HashSet::from([next.clone()]),
            ..Default::default()
        },
    ];
    let mut html = Vec::new();
    write_html(
        &mut html,
        "Manual",
        "source",
        false,
        [
            vec![ReadingBlock::Paragraph(vec![text])],
            vec![ReadingBlock::Paragraph(vec![next])],
        ],
        &[],
        &[],
        &[styles],
        &seams,
        ReadingCopyOptions {
            continuous: true,
            show_source_page_links: false,
            ..Default::default()
        },
    )
    .unwrap();
    let html = String::from_utf8(html).unwrap();
    assert!(html.contains("complete.<sup>7</sup></p>"));
    assert!(html.contains(r#"<p id="page-2-block-1" dir="auto">A separate paragraph"#));
    let safe = crate::document_uploads::sanitize_html(&html);
    assert!(safe.contains(r#"id="page-2""#));
}

#[test]
fn archive_preserves_pdf_and_links_to_each_page_with_escaped_text() {
    let mut output = Cursor::new(Vec::new());
    let source = b"%PDF-1.7 fixture";
    let copy = PdfReadingText {
        text_sources: vec!["Myna OCR", "Tesseract"],
        title: "Example <title>".into(),
        partial: true,
        layouts: vec![None; 3],
        edges: vec![],
        review_pages: vec![],
        styles: vec![],
        seam_edges: vec![],
        pages: vec![
            "Recognized <script> & مرحبا".into(),
            String::new(),
            "Last page".into(),
        ],
    };
    let html_bytes = write_copy(
        &mut output,
        copy,
        &mut source.as_slice(),
        ReadingCopyOptions::default(),
    )
    .unwrap();
    let mut zip = zip::ZipArchive::new(output).unwrap();
    assert_eq!(zip.len(), 2);
    let mut original = Vec::new();
    zip.by_name("original.pdf")
        .unwrap()
        .read_to_end(&mut original)
        .unwrap();
    assert_eq!(original, source);
    let mut html = String::new();
    zip.by_name("reading.html")
        .unwrap()
        .read_to_string(&mut html)
        .unwrap();
    assert_eq!(html_bytes, html.len() as u64);
    assert!(html.contains("Text Processing: Myna OCR, Tesseract"));
    assert!(html.contains(r#"href="original.pdf""#));
    assert!(html.contains(r#"href="original.pdf#page=2""#));
    assert!(!html.contains("<base"));
    for link in html.split("href=\"").skip(1) {
        let target = link.split('"').next().unwrap();
        assert!(
            target.starts_with('#')
                || target == "original.pdf"
                || target.starts_with("original.pdf#page=")
        );
    }
    assert!(!html.contains("Generated by Papercut"));
    assert!(html.contains("Example &lt;title&gt;"));
    assert!(html.contains("Recognized &lt;script&gt; &amp; مرحبا"));
    assert!(html.contains("Some text may be missing or incorrect."));
    assert!(html.contains("No text recognized"));
    for page in 1..=3 {
        assert!(html.contains(&format!("id=\"page-{page}\"")));
    }
    assert!(!html.contains("class=\"page-links\""));
}

#[test]
fn keeps_cross_page_paragraphs_notes_and_source_links_after_import() {
    let page = |text: &str| ReadingBlock::Paragraph(vec![text.into()]);
    let running_head = || ReadingBlock::Heading {
        text: "Operations".into(),
        secondary: false,
    };
    let mut zip = Cursor::new(Vec::new());
    let source = b"%PDF-1.7 seam fixture";
    write_reading_copy(
        &mut zip,
        "Operations",
        false,
        [
            vec![
                running_head(),
                page("The team [1] inspected the line and agreed"),
                page("1"),
            ],
            vec![
                running_head(),
                page("to keep it in service."),
                page("w × h = V"),
                page("[1] Keep the log."),
                page("2"),
            ],
        ],
        &mut source.as_slice(),
    )
    .unwrap();
    let mut result = String::new();
    zip::ZipArchive::new(zip)
        .unwrap()
        .by_name("reading.html")
        .unwrap()
        .read_to_string(&mut result)
        .unwrap();
    assert!(result.contains(r#"inspected the line and agreed <span id="page-2-block-2" dir="auto">to keep it in service.</span></p>"#));
    assert!(result.contains(r##"href="#page-2-block-4" role="doc-noteref">[1]</a>"##));
    assert!(result.contains(r#"id="page-2-block-4" role="doc-footnote""#));
    assert!(result.contains("Check mathematical notation"));
    let safe = crate::document_uploads::sanitize_html(&result);
    let sha = format!("{:x}", Sha256::digest(source));
    assert!(safe.contains(&format!("href=\"#papercut-pdf-{sha}:2\"")));
    assert_eq!(safe, crate::document_uploads::sanitize_html(&safe));
    let wrong = format!(r#"<a href="other.pdf#page=2" data-papercut-pdf-link="{sha}:2">Wrong</a>"#);
    assert!(!crate::document_uploads::sanitize_html(&wrong).contains("href="));
}

#[test]
fn alternating_margin_variants_do_not_remove_a_chapter_title() {
    let titles = [
        "S U M M E R",
        "فصل الشّتاء",
        "Summ er",
        "فـصل الشتاء",
        "SUMMER",
        "فصل الشتاء",
    ];
    let edges: Vec<_> = titles
        .iter()
        .map(|s| ReadingMargins {
            top: vec![s.to_string()],
            ..Default::default()
        })
        .collect();
    let mut pages: Vec<_> = titles
        .iter()
        .map(|s| {
            vec![
                ReadingBlock::Heading {
                    text: s.to_string(),
                    secondary: false,
                },
                ReadingBlock::Paragraph(vec!["Body text".into()]),
            ]
        })
        .collect();
    pages[0].push(ReadingBlock::Heading {
        text: titles[0].into(),
        secondary: false,
    });
    remove_running_furniture(&mut pages, &edges);
    assert_eq!(pages[0].len(), 2);
    assert!(pages
        .iter()
        .all(|blocks| matches!(blocks.first(), Some(ReadingBlock::Paragraph(_)))));
}

#[test]
fn recovers_only_corroborated_contents_rows_in_both_layouts() {
    for continuous in [false, true] {
        let title = |text: &str| ReadingBlock::Heading {
            text: text.into(),
            secondary: false,
        };
        let row = |text: &str| ReadingBlock::Paragraph(vec![text.into()]);
        let pages = vec![
            vec![
                ReadingBlock::Contents(vec![("Overview".into(), ContentsPage::Number(1))]),
                row("2 A NEW JOURNEY II"),
                row("Foreword ix"),
                row("٣ رحلة جديدة ١٢–١٣"),
                row("Appendix IV"),
                row("Unknown V"),
            ],
            vec![title("A New Journey")],
            vec![title("Foreword")],
            vec![title("رحلة جديدة")],
            vec![title("Appendix")],
            vec![title("Appendix")],
        ];
        let mut out = Vec::new();
        write_html(
            &mut out,
            "Guide",
            "source",
            false,
            pages,
            &[],
            &[],
            &[],
            &[],
            ReadingCopyOptions {
                continuous,
                ..Default::default()
            },
        )
        .unwrap();
        let html = String::from_utf8(out).unwrap();
        assert!(html.contains(r##"href="#page-2">2 A NEW JOURNEY</a>"##));
        assert!(html.contains(r##"href="#page-3">Foreword</a>"##));
        assert!(html.contains(r##"href="#page-4">٣ رحلة جديدة</a>"##));
        assert!(html.contains(">١٢–١٣</span>"));
        assert!(html.contains("Appendix IV</p>"));
        assert!(html.contains("Unknown V</p>"));
    }
}

#[test]
fn omitted_chapters_and_duplicate_titles_do_not_gain_contents_links() {
    let mut pages = vec![
        vec![
            ReadingBlock::Contents(vec![("Start".into(), ContentsPage::Number(1))]),
            ReadingBlock::Paragraph(vec!["2 Hidden Chapter XI".into()]),
            ReadingBlock::Paragraph(vec!["3 Shared Title XII".into()]),
        ],
        vec![],
        vec![],
    ];
    let headings = HashMap::from([
        ("hidden chapter".into(), Some(2)),
        ("shared title".into(), None),
    ]);
    recover_contents_rows(&mut pages, &headings, &[true, false, true]);
    assert!(pages[0][1..]
        .iter()
        .all(|b| matches!(b, ReadingBlock::Paragraph(_))));
}

#[test]
fn hanging_index_rows_survive_both_html_layouts() {
    for continuous in [false, true] {
        let edges = ReadingSeamEdges {
            hanging: HashSet::from(["later works, 23".into()]),
            ..Default::default()
        };
        let lines = [
            "Author, 11",
            "later works, 23",
            "Bridge, 29",
            "Cedar, 36",
            "Delta, 44",
        ]
        .map(String::from)
        .to_vec();
        let mut out = Vec::new();
        write_html(
            &mut out,
            "Index",
            "source",
            false,
            vec![vec![ReadingBlock::Paragraph(lines)]],
            &[],
            &[],
            &[],
            &[edges],
            ReadingCopyOptions {
                continuous,
                ..Default::default()
            },
        )
        .unwrap();
        let html = String::from_utf8(out).unwrap();
        assert!(html.contains("Author, 11 later works, 23</p>"));
        assert!(html.contains(">Bridge, 29</p>"));
    }
}

#[test]
fn punctuation_led_fragments_finish_the_previous_paragraph() {
    for continuous in [true, false] {
        for (first, fragment, last) in [
            (
                "She walked away",
                ", as though the meeting was over. 12",
                "The next day came.",
            ),
            ("سار نحو المدينة", "، ثم عاد.", "في اليوم التالي."),
        ] {
            let pages = vec![vec![
                ReadingBlock::Paragraph(vec![first.into()]),
                ReadingBlock::Heading {
                    text: fragment.into(),
                    secondary: false,
                },
                ReadingBlock::Paragraph(vec![last.into()]),
            ]];
            let mut bytes = Vec::new();
            write_html(
                &mut bytes,
                "Book",
                "source",
                false,
                pages,
                &[],
                &[],
                &[],
                &[],
                ReadingCopyOptions {
                    continuous,
                    ..Default::default()
                },
            )
            .unwrap();
            let html = String::from_utf8(bytes).unwrap();
            assert!(html.contains(&format!("{first}{fragment}</p>")));
            assert!(html.contains(&format!(">{last}</p>")));
        }
    }
}

#[test]
fn reexport_uses_saved_layout_and_falls_back_to_finalized_text_per_page() {
    // Older snapshots have no current model metadata. Keep the serialized
    // fixture independent of today's layout detector and its field defaults.
    let layout = serde_json::from_str(
        r#"[{"kind":"table","value":{"headers":1,
        "rows":[["C932","AB-704"],["الكمية المتاحة","≤ ١٢"],["بيروت",null]]}}]"#,
    )
    .unwrap();
    let snapshot = PdfReadingText {
        title: "تقرير المخزون".into(),
        text_sources: vec!["Myna OCR"],
        partial: false,
        pages: vec!["Flattened index".into(), "تصحيح نهائي ١٢ AB-704".into()],
        layouts: vec![Some(layout), None],
        edges: vec![Default::default(), Default::default()],
        review_pages: vec![PdfPageReview::Unflagged, PdfPageReview::MissingGeometry],
        styles: vec![Default::default(), Default::default()],
        seam_edges: vec![Default::default(), Default::default()],
    };
    let mut zip = Cursor::new(Vec::new());
    write_copy(
        &mut zip,
        snapshot,
        &mut Cursor::new(b"%PDF-1.7"),
        Default::default(),
    )
    .unwrap();
    let mut html = String::new();
    zip::ZipArchive::new(zip)
        .unwrap()
        .by_name("reading.html")
        .unwrap()
        .read_to_string(&mut html)
        .unwrap();
    assert!(html.contains(r#"<table id="page-1-block-1" dir="rtl">"#));
    assert!(html.contains("Check mathematical notation"));
    assert!(html.contains("Check missing or unreadable table values"));
    assert!(html.contains("Pages to Review: 2"));
    assert!(html.contains("≤ ١٢"));
    assert!(html.contains("تصحيح نهائي ١٢ AB-704"));
    assert!(!html.contains("Flattened index"));
}

#[test]
fn repeated_footer_keeps_an_identical_chapter_heading() {
    for text in ["Summer", "فصل الصيف"] {
        let title = ReadingBlock::Heading {
            text: text.into(),
            secondary: false,
        };
        let footer = ReadingBlock::Paragraph(vec!["Body".into(), text.into()]);
        let mut pages = vec![vec![title.clone(), footer]; 3];
        let margins = (0..3)
            .map(|_| ReadingMargins {
                top: vec![],
                bottom: vec![text.into()],
            })
            .collect::<Vec<_>>();
        remove_running_furniture(&mut pages, &margins);
        for page in pages {
            assert_eq!(
                page,
                vec![title.clone(), ReadingBlock::Paragraph(vec!["Body".into()])]
            );
        }
    }
}
