use super::*;

/// Stored rows already follow reading order. Set the grid direction once
/// so a misread first cell like C932 cannot flip an Arabic table. Cells
/// resolve their own text direction for embedded codes and punctuation.
pub(super) fn write_table(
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
