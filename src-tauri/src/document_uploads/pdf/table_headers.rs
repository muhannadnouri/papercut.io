//! Repair only the reading layout. Search, selection and narration keep the
//! original positioned lines, including on re-export of an older sidecar.
use super::page_text::{PageOcr, PageTextBlock, PageTextLayer, ReadingBlock};

pub(super) fn recover(page: &mut PageTextLayer) {
    let Some(PageOcr::Myna {
        text_rotation: 0,
        reading_layout: Some(layout),
        ..
    }) = &mut page.ocr
    else {
        return;
    };
    let mut i = 0;
    while i < layout.len() {
        let (before, rest) = layout.split_at_mut(i);
        if let ReadingBlock::Table { rows, headers } = &mut rest[0] {
            if *headers == 1 && rows.len() >= 3 {
                if let Some((count, top)) = parent_row(before, &rows[0], &rows[1], &page.blocks) {
                    rows.insert(0, top);
                    *headers += 1;
                    layout.drain(i - count..i);
                    i -= count;
                }
            }
        }
        i += 1;
    }
}

/// A centered group label can miss both column anchors. A vertically
/// centered corner can even become a separate line between the tiers.
/// Require the child labels, corner and first body row to agree spatially.
fn parent_row(
    before: &[ReadingBlock],
    children: &[Option<String>],
    body: &[Option<String>],
    blocks: &[PageTextBlock],
) -> Option<(usize, Vec<Option<String>>)> {
    if children.len() < 3 || children[0].is_some() || children[1..].contains(&None) {
        return None;
    }
    let (groups, corner, count) = match before {
        [.., ReadingBlock::Paragraph(groups), ReadingBlock::Paragraph(corner)]
            if corner.len() == 1 =>
        {
            (groups.as_slice(), &corner[0], 2)
        }
        [.., ReadingBlock::Paragraph(labels)] => {
            let (corner, groups) = labels.split_first()?;
            (groups, corner, 1)
        }
        _ => return None,
    };
    let labels = &children[1..];
    if groups.is_empty() || labels.len() % groups.len() != 0 {
        return None;
    }
    let span = labels.len() / groups.len();
    if span < 2 || !labels.chunks(span).all(|part| part == &labels[..span]) {
        return None;
    }
    let mut expected = groups.iter().collect::<Vec<_>>();
    expected.insert(if count == 1 { 0 } else { groups.len() }, corner);
    expected.extend(labels.iter().flatten());
    expected.push(body.first()?.as_ref()?);
    // Repeated text in another table is not enough to identify the boxes.
    let mut hits = blocks.windows(expected.len()).filter(|runs| {
        runs.iter()
            .zip(&expected)
            .all(|(b, t)| b.text.trim() == t.as_str())
    });
    let runs = hits.next()?;
    if hits.next().is_some() {
        return None;
    }
    let (parents, lower) = runs.split_at(groups.len() + 1);
    let center = |b: &PageTextBlock| b.bounds[0] + b.bounds[2] / 2.;
    let unit = lower[0].bounds[3];
    let corner_box = &parents[if count == 1 { 0 } else { groups.len() }];
    let first = &lower[labels.len()];
    let aligned = |a: &PageTextBlock, b: &PageTextBlock| {
        let [x, _, w, _] = a.bounds;
        let [u, _, v, _] = b.bounds;
        (x - u).abs().min((x + w - u - v).abs()) <= unit * 1.2
    };
    if !aligned(corner_box, first)
        || parents.iter().any(|b| {
            let gap = lower[0].bounds[1] - b.bounds[1];
            gap < unit * 0.4 || gap > unit * 4.
        })
    {
        return None;
    }
    let mut top = vec![None; children.len()];
    top[0] = Some(corner.clone());
    for (i, group) in groups.iter().enumerate() {
        let parent = &parents[i + usize::from(count == 1)];
        let start = i * span;
        let end = start + span - 1;
        let pitch = (center(&lower[start]) - center(&lower[end])).abs() / (span - 1) as f32;
        let middle = (center(&lower[start]) + center(&lower[end])) / 2.;
        if !aligned(parent, &lower[start]) && (center(parent) - middle).abs() > pitch * 0.55 {
            return None;
        }
        top[start + 1] = Some(group.clone());
    }
    Some((count, top))
}

#[test]
fn grouped_headers_require_matching_labels_and_positions() {
    let mut blocks: Vec<_> = ["City", "North", "South", "AM", "PM", "AM", "PM", "A"]
        .into_iter()
        .zip([0., 60., 140., 40., 80., 120., 160., 0.])
        .enumerate()
        .map(|(i, (label, x))| PageTextBlock {
            order: i as u32,
            text: label.into(),
            bounds: [
                x,
                if i < 3 {
                    0.
                } else if i == 7 {
                    40.
                } else {
                    20.
                },
                15.,
                10.,
            ],
            confidence: None,
            styles: vec![],
        })
        .collect();
    let labels = [
        None,
        Some("AM".into()),
        Some("PM".into()),
        Some("AM".into()),
        Some("PM".into()),
    ];
    let body = [Some("A".into())];
    let before = [ReadingBlock::Paragraph(vec![
        "City".into(),
        "North".into(),
        "South".into(),
    ])];
    let (count, top) = parent_row(&before, &labels, &body, &blocks).unwrap();
    assert_eq!(count, 1);
    assert_eq!(
        top,
        [
            Some("City".into()),
            Some("North".into()),
            None,
            Some("South".into()),
            None
        ]
    );
    blocks[..3].rotate_left(1);
    blocks[2].bounds[1] = 10.;
    for b in &mut blocks {
        b.bounds[0] = 180. - b.bounds[0];
    }
    let rtl = [
        ReadingBlock::Paragraph(vec!["North".into(), "South".into()]),
        ReadingBlock::Paragraph(vec!["City".into()]),
    ];
    assert_eq!(parent_row(&rtl, &labels, &body, &blocks), Some((2, top)));
    blocks[0].bounds[0] = 15.;
    assert!(parent_row(&rtl, &labels, &body, &blocks).is_none());
}
