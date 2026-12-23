//! Repair only the reading layout. Search, selection and narration keep the
//! original positioned lines, including on re-export of an older sidecar.
use super::page_text::{
    number_cell, page_number, PageOcr, PageTextBlock, PageTextLayer, ReadingBlock,
};

/// Only persisted pages can need a second pass through the Myna detector's
/// layout rules. Fresh recognition already had access to the original raster.
pub(super) fn recover_saved(page: &mut PageTextLayer) {
    #[cfg(feature = "myna-ocr-linked")]
    super::myna::recover_saved_grid(page);
    recover(page);
}

pub(super) fn recover(page: &mut PageTextLayer) {
    let Some(PageOcr::Myna {
        text_rotation,
        block_rotations,
        reading_layout: Some(layout),
        ..
    }) = &mut page.ocr
    else {
        return;
    };
    for block in layout.iter_mut() {
        let ReadingBlock::Table { rows, rtl, headers } = block else {
            continue;
        };
        if rtl.is_none() {
            *rtl = saved_direction(rows, &page.blocks, *text_rotation, block_rotations);
        }
        restore_label_edge(rows, *headers, rtl);
    }
    // Regional headers were recovered upright before mapping to display boxes.
    if *text_rotation != 0 || !block_rotations.is_empty() {
        return;
    }
    let mut i = 0;
    while i < layout.len() {
        if let Some(table) = saved_columns(&layout[i..], &page.blocks) {
            layout[i] = table;
            layout.remove(i + 1);
        }
        let (before, rest) = layout.split_at_mut(i);
        rest[0].classify_years();
        if let ReadingBlock::Table { rows, headers, .. } = &mut rest[0] {
            if *headers == 0 && rows.len() >= 2 {
                if let Some(years) = detached_years(before.last(), &rows[0], &page.blocks) {
                    rows.insert(0, years);
                    *headers = 1;
                    // Revisit the shifted table to attach a parent above the years.
                    i -= 1;
                    layout.remove(i);
                    continue;
                }
            }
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

// Reverse cells and direction together to keep physical order. Require
// consistent evidence from each data row before changing a saved grid.
fn restore_label_edge(rows: &mut [Vec<Option<String>>], headers: usize, rtl: &mut Option<bool>) {
    // Group headers span the empty cells that follow them. Reversing a
    // multi-level header moves those slots ahead of their parent label.
    if headers > 1 {
        return;
    }
    let Some(direction) = rtl else { return };
    let body = rows.get(headers..).unwrap_or_default();
    let labels_last = |row: &Vec<Option<String>>| {
        row.first()
            .and_then(Option::as_deref)
            .is_some_and(number_cell)
            && row
                .last()
                .and_then(Option::as_deref)
                .is_some_and(|label| super::right_to_left(label.chars(), *direction) != *direction)
    };
    if body.len() >= 3 && body.iter().all(labels_last) {
        *direction = !*direction;
        for row in rows {
            row.reverse();
        }
    }
}

/// Older mixed-script pages can store all the values, then all the labels.
/// Only pair intact columns with unique boxes and matching row baselines.
fn saved_columns(layout: &[ReadingBlock], blocks: &[PageTextBlock]) -> Option<ReadingBlock> {
    let [ReadingBlock::Paragraph(values), ReadingBlock::Paragraph(labels), ..] = layout else {
        return None;
    };
    if values.len() < 3
        || values.len() != labels.len()
        || !values.iter().all(|s| number_cell(s))
        || !labels
            .iter()
            .all(|s| s.chars().any(char::is_alphabetic) && s.split_whitespace().count() <= 7)
    {
        return None;
    }
    let rtl = super::right_to_left(labels.iter().flat_map(|s| s.chars()), false);
    let expected = values.iter().chain(labels).collect::<Vec<_>>();
    let (amounts, names) = matching_boxes(&expected, blocks)?.split_at(values.len());
    let aligned = |column: &[PageTextBlock], x: f32, width: f32, unit: f32| {
        let [first, _, w, _] = column[0].bounds;
        (x - first).abs().min((x + width - first - w).abs()) <= unit
    };
    let mut bottom = 0.;
    for (amount, name) in amounts.iter().zip(names) {
        let [x, y, w, h] = amount.bounds;
        let [u, v, width, height] = name.bounds;
        let gap = if rtl { u - x - w } else { x - u - width };
        let unit = h.min(height);
        if unit <= 0.
            || gap < unit * 0.5
            || y.min(v) < bottom
            || (y + h).min(v + height) - y.max(v) < unit * 0.5
            || !aligned(amounts, x, w, unit)
            || !aligned(names, u, width, unit)
        {
            return None;
        }
        bottom = (y + h).max(v + height);
    }
    Some(ReadingBlock::Table {
        rows: labels
            .iter()
            .zip(values)
            .map(|(label, value)| vec![Some(label.clone()), Some(value.clone())])
            .collect(),
        rtl: Some(rtl),
        headers: 0,
    })
}

/// Require a sequence, not just a four-digit amount. A report may switch
/// from historical to forecast years or repeat the series for another metric.
fn year_series(labels: &[Option<String>]) -> bool {
    let year =
        |s: &str| page_number(s).filter(|v| s.chars().count() == 4 && (1000..=2199).contains(v));
    let mut previous = None;
    let mut consecutive = 0;
    for label in labels {
        let Some(text) = label.as_deref() else {
            return false;
        };
        let value = if let Some((a, b)) = text.split_once(['–', '-']) {
            year(a).zip(year(b)).map(|(x, y)| x.max(y))
        } else {
            year(text)
        };
        let Some(value) = value else { return false };
        if previous.is_some_and(|last| value.abs_diff(last) == 1) {
            consecutive += 1;
        }
        previous = Some(value);
    }
    labels.len() >= 3 && consecutive * 2 >= labels.len()
}

impl ReadingBlock {
    pub(crate) fn classify_years(&mut self) {
        let Self::Table { rows, headers, .. } = self else {
            return;
        };
        let Some(body) = rows.get(*headers..) else {
            return;
        };
        if body.len() < 3 || body[0].len() < 4 {
            return;
        }
        let labels = &body[0][1..];
        // A column of years or a sequence repeated in the data is ambiguous.
        if body[0][0].as_deref().is_some_and(number_cell) || !year_series(labels) {
            return;
        }
        if body[1..3].iter().all(|row| {
            row.len() == body[0].len()
                && !year_series(&row[1..])
                && row[1..].iter().flatten().filter(|v| number_cell(v)).count() >= 2
        }) {
            *headers += 1;
        }
    }
}

/// Wide year bands can be left in a paragraph when the row label is absent.
/// Require one positioned heading above each value in a complete body row.
fn detached_years(
    previous: Option<&ReadingBlock>,
    body: &[Option<String>],
    blocks: &[PageTextBlock],
) -> Option<Vec<Option<String>>> {
    let ReadingBlock::Paragraph(labels) = previous? else {
        return None;
    };
    if labels.len() + 1 != body.len() || body.iter().any(Option::is_none) {
        return None;
    }
    let mut years: Vec<_> = labels.iter().cloned().map(Some).collect();
    if !year_series(&years) {
        return None;
    }
    let mut expected: Vec<_> = labels.iter().collect();
    expected.extend(body.iter().flatten());
    let runs = matching_boxes(&expected, blocks)?;
    let (top, data) = runs.split_at(labels.len());
    if !top.iter().zip(&data[1..]).all(|(a, b)| {
        let [x, y, w, h] = a.bounds;
        let [u, v, width, _] = b.bounds;
        v > y && v - y <= 4. * h && (x + w / 2. - u - width / 2.).abs() < h
    }) {
        return None;
    }
    years.insert(0, None);
    Some(years)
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
    let runs = matching_boxes(&expected, blocks)?;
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
fn detached_years_and_groups_recover_together_in_either_direction() {
    for rtl in [false, true] {
        let groups = ["City", "North", "South"];
        let years = ["٢٠٢٠", "٢٠٢١", "٢٠٢٢", "٢٠٢٠", "٢٠٢١", "٢٠٢٢"];
        let data = ["A", "1", "2", "3", "4", "5", "6"];
        let mut blocks = Vec::new();
        let mut add = |text: &str, column: usize, y: f32| {
            let x = if rtl { 6 - column } else { column };
            blocks.push(PageTextBlock {
                order: blocks.len() as u32,
                text: text.into(),
                bounds: [x as f32 * 30., y, 15., 10.],
                confidence: None,
                styles: vec![],
            });
        };
        for (label, column) in groups.into_iter().zip([0, 2, 5]) {
            add(label, column, 0.);
        }
        for (i, year) in years.iter().enumerate() {
            add(year, i + 1, 20.);
        }
        for (i, cell) in data.iter().enumerate() {
            add(cell, i, 40.);
        }
        let layout = vec![
            ReadingBlock::Paragraph(groups.map(String::from).to_vec()),
            ReadingBlock::Paragraph(years.map(String::from).to_vec()),
            ReadingBlock::Table {
                rows: vec![data.map(|text| Some(text.to_string())).to_vec(); 3],
                headers: 0,
                rtl: Some(rtl),
            },
        ];
        let mut page = PageTextLayer {
            schema_version: 1,
            width: 200.,
            height: 100.,
            page_index: 0,
            blocks: blocks.clone(),
            ocr: Some(PageOcr::Myna {
                model_revision: "old".into(),
                text_rotation: 0,
                block_rotations: vec![],
                layout_version: 20,
                needs_review: false,
                blank_page: false,
                reading_layout: Some(layout),
            }),
        };
        recover(&mut page);
        let Some(PageOcr::Myna {
            reading_layout: Some(layout),
            ..
        }) = &page.ocr
        else {
            panic!()
        };
        assert!(
            matches!(layout.as_slice(), [ReadingBlock::Table {headers: 2, rtl: Some(dir), ..}] if *dir == rtl)
        );
        assert_eq!(page.blocks, blocks);
        let once = page.clone();
        recover(&mut page);
        assert_eq!(page, once);
    }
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

fn matching_boxes<'a>(
    expected: &[&String],
    blocks: &'a [PageTextBlock],
) -> Option<&'a [PageTextBlock]> {
    // Repeated text in another table is not enough to identify the boxes.
    let mut hits = blocks.windows(expected.len()).filter(|runs| {
        runs.iter()
            .zip(expected)
            .all(|(b, t)| b.text.trim() == t.as_str())
    });
    let runs = hits.next()?;
    if hits.next().is_some() {
        return None;
    }
    Some(runs)
}

#[test]
fn year_headers_preserve_digit_scripts_and_reject_ambiguous_values() {
    for (years, expected) in [
        (["2020", "2021", "2022"], 1),
        (["٢٠٢٢", "٢٠٢١", "٢٠٢٠"], 1),
        (["۲۰۱۹–۲۰۲۰", "۲۰۲۱", "۲۰۲۲"], 1),
        (["2000", "2000", "2000"], 0),
        (["1.20", "1.21", "1.22"], 0),
    ] {
        let mut top = vec![Some("مدينة".into())];
        top.extend(years.map(|s| Some(s.into())));
        let data = ["عدن", "١", "٢", "٣"].map(|s| Some(s.into())).to_vec();
        let mut table = ReadingBlock::Table {
            rtl: None,
            rows: vec![top.clone(), data.clone(), data],
            headers: 0,
        };
        table.classify_years();
        assert!(
            matches!(table,ReadingBlock::Table{headers,rows,..} if headers==expected && rows[0]==top)
        );
    }
}

#[test]
fn detached_years_must_match_the_positions_of_the_first_data_row() {
    let labels = ReadingBlock::Paragraph(vec!["٢٠٢٠".into(), "٢٠٢١".into(), "٢٠٢٢".into()]);
    let row = ["دبي", "٢", "٣", "٤"].map(|s| Some(s.to_owned()));
    let mut blocks: Vec<_> = ["٢٠٢٠", "٢٠٢١", "٢٠٢٢", "دبي", "٢", "٣", "٤"]
        .into_iter()
        .enumerate()
        .map(|(i, text)| PageTextBlock {
            text: text.into(),
            order: i as u32,
            bounds: [
                90. - ((i + 1) % 4) as f32 * 25.,
                if i < 3 { 0. } else { 15. },
                12.,
                10.,
            ],
            confidence: None,
            styles: vec![],
        })
        .collect();
    let years = detached_years(Some(&labels), &row, &blocks).unwrap();
    assert_eq!(years[0], None);
    assert_eq!(years[1].as_deref(), Some("٢٠٢٠"));
    blocks[1].bounds[0] += 25.;
    assert!(detached_years(Some(&labels), &row, &blocks).is_none());
}

// Legacy rows have no direction flag. Infer it only from a unique line of
// positioned cells on one baseline. Ambiguous rows keep the language fallback.
fn saved_direction(
    rows: &[Vec<Option<String>>],
    blocks: &[PageTextBlock],
    rotation: u16,
    turns: &[u16],
) -> Option<bool> {
    let row = rows.iter().find(|r| r.iter().flatten().count() >= 2)?;
    let labels: Vec<_> = row.iter().flatten().collect();
    let cells = matching_boxes(&labels, blocks)?;
    let angle = |b: &PageTextBlock| turns.get(b.order as usize).copied().unwrap_or(rotation);
    let turn = angle(&cells[0]);
    let axis = usize::from(matches!(turn, 90 | 270));
    let center = |b: &PageTextBlock, i: usize| b.bounds[i] + b.bounds[i + 2] / 2.;
    let delta = center(cells.last()?, axis) - center(&cells[0], axis);
    for cell in cells {
        if angle(cell) != turn
            || (center(cell, 1 - axis) - center(&cells[0], 1 - axis)).abs() > cell.bounds[3 - axis]
        {
            return None;
        }
    }
    let ordered = cells
        .windows(2)
        .all(|p| (center(&p[1], axis) - center(&p[0], axis)) * delta > 0.);
    (delta.abs() > 1. && ordered).then_some((delta < 0.) != matches!(turn, 180 | 270))
}

#[test]
fn legacy_direction_requires_an_unambiguous_baseline() {
    let rows = vec![vec![Some("عدن".to_owned()), Some("١٢".to_owned())]];
    let blocks: Vec<_> = rows[0]
        .iter()
        .enumerate()
        .map(|(i, t)| PageTextBlock {
            order: i as u32,
            text: t.clone().unwrap(),
            bounds: [50. - 30. * i as f32, 5., 15., 10.],
            confidence: None,
            styles: vec![],
        })
        .collect();
    assert_eq!(saved_direction(&rows, &blocks, 0, &[]), Some(true));
    assert_eq!(saved_direction(&rows, &blocks, 180, &[]), Some(false));
    assert_eq!(saved_direction(&rows, &blocks, 0, &[0, 90]), None);
    assert_eq!(
        saved_direction(&rows, &[blocks.clone(), blocks.clone()].concat(), 0, &[]),
        None
    );
}

#[test]
fn old_columns_require_intact_rows_and_keep_the_source_order() {
    for (rtl, labels) in [
        (true, ["عدن", "صنعاء", "تعز"]),
        (false, ["Aden", "Sanaa", "Taiz"]),
    ] {
        let values = ["١٢", "٣٤", "٥٦"];
        let blocks: Vec<_> = values
            .iter()
            .chain(&labels)
            .enumerate()
            .map(|(i, text)| PageTextBlock {
                order: i as u32,
                text: format!("{text}\n"),
                bounds: [
                    if (i < 3) == rtl { 10. } else { 70. },
                    20. * (i % 3) as f32,
                    25.,
                    10.,
                ],
                confidence: None,
                styles: vec![],
            })
            .collect();
        let layout = vec![
            ReadingBlock::Paragraph(values.map(String::from).to_vec()),
            ReadingBlock::Paragraph(labels.map(String::from).to_vec()),
        ];
        let mut page = PageTextLayer {
            schema_version: 1,
            width: 110.,
            height: 100.,
            page_index: 0,
            blocks: blocks.clone(),
            ocr: Some(PageOcr::Myna {
                model_revision: "old".into(),
                text_rotation: 0,
                block_rotations: vec![],
                layout_version: 20,
                needs_review: false,
                blank_page: false,
                reading_layout: Some(layout.clone()),
            }),
        };
        recover(&mut page);
        assert_eq!(page.blocks, blocks);
        let Some(PageOcr::Myna {
            reading_layout: Some(rebuilt),
            ..
        }) = &page.ocr
        else {
            panic!()
        };
        assert!(
            matches!(rebuilt.as_slice(), [ReadingBlock::Table{rtl:Some(dir),rows,..}]
            if *dir==rtl && rows[1]==[Some(labels[1].into()), Some("٣٤".into())])
        );
        let mut old_rows = values
            .iter()
            .zip(labels)
            .map(|(value, label)| vec![Some(value.to_string()), Some(label.to_string())])
            .collect::<Vec<_>>();
        let mut old_direction = Some(!rtl);
        restore_label_edge(&mut old_rows, 0, &mut old_direction);
        assert_eq!(old_direction, Some(rtl));
        assert_eq!(old_rows[0][0].as_deref(), Some(labels[0]));
        let mut moved = blocks;
        moved[4].bounds[1] += 10.;
        assert!(saved_columns(&layout, &moved).is_none());
    }
}

#[test]
fn grouped_headers_keep_their_original_span_direction() {
    let row = |values: [&str; 3]| {
        values
            .map(|s| (!s.is_empty()).then(|| s.to_owned()))
            .to_vec()
    };
    let mut rows = vec![
        row(["Sales", "", "City"]),
        row(["2024", "2025", ""]),
        row(["1", "2", "عدن"]),
        row(["3", "4", "صنعاء"]),
        row(["5", "6", "تعز"]),
    ];
    let original = rows.clone();
    let mut rtl = Some(false);
    restore_label_edge(&mut rows, 2, &mut rtl);
    assert_eq!(rtl, Some(false));
    assert_eq!(rows, original);
    restore_label_edge(&mut rows[1..], 1, &mut rtl);
    assert_eq!(rtl, Some(true));
}
