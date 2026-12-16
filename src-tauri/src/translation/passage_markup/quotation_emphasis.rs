//! Restore the publisher’s emphasis on the inner closing quote of a validated passage.
use kuchikiki::NodeRef;

const QUOTES: &[char] = &['«', '»', '“', '”', '‘', '’', '"', '\''];

struct Edge {
    text: NodeRef,
    tail: NodeRef,
    mark: char,
    inside: bool,
    tag: String,
    reference: (String, String, String),
}

/// Require a single styled text run and a reciprocal endnote. Straight apostrophes
/// inside the run make quote identity ambiguous, even when the final glyph looks right.
fn edge(p: &NodeRef, verified_href: &str) -> Option<Edge> {
    let mut children = p.children();
    let prefix = children.next()?;
    let style = children.next()?;
    let tail = children.next()?;
    let note = children.next()?;
    if children.next().is_some() {
        return None;
    }
    let tag = style.as_element()?.name.local.to_string();
    let text = style.first_child().filter(|n| n.next_sibling().is_none())?;
    let prefix = prefix.as_text()?.borrow();
    let outer = match prefix.chars().next()? {
        '«' => '»',
        '“' => '”',
        '"' => '"',
        _ => return None,
    };
    let value = text.as_text()?.borrow();
    let (opening, mark) = match value.chars().next()? {
        '‘' => ('‘', '’'),
        '\'' => ('\'', '\''),
        _ => return None,
    };
    let inner = value.strip_prefix(opening)?;
    let inside = inner.ends_with(mark);
    let words = inner.strip_suffix(mark).unwrap_or(inner);
    let suffix = tail.as_text()?.borrow();
    let remaining = suffix.strip_suffix(outer)?.trim_end();
    let element = note.as_element()?;
    let attrs = element.attributes.borrow();
    let label = note.text_contents();
    let sup = note.first_child().filter(|n| n.next_sibling().is_none())?;
    if !matches!(tag.as_str(), "em" | "strong")
        || prefix.chars().skip(1).any(|c| QUOTES.contains(&c))
        || words.contains(QUOTES)
        || !words.ends_with(['.', '!', '?'])
        || !(if inside {
            remaining.is_empty()
        } else {
            remaining == mark.to_string()
        })
        || element.name.local.as_ref() != "a"
        || attrs.get("role") != Some("doc-noteref")
        || attrs.get("href")?.starts_with('#')
        || attrs.get("href")? != verified_href
        || sup.as_element()?.name.local.as_ref() != "sup"
        || label.is_empty()
        || !label.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some(Edge {
        text: text.clone(),
        tail: tail.clone(),
        mark,
        inside,
        tag,
        reference: (
            attrs.get("id")?.to_owned(),
            attrs.get("href")?.to_owned(),
            label,
        ),
    })
}

pub(super) fn correct(source: &NodeRef, draft: &NodeRef, verified_href: &str) {
    let (Some(s), Some(d)) = (edge(source, verified_href), edge(draft, verified_href)) else {
        return;
    };
    if s.inside == d.inside || s.tag != d.tag || s.reference != d.reference {
        return;
    }
    let mut text = d.text.as_text().unwrap().borrow_mut();
    let mut tail = d.tail.as_text().unwrap().borrow_mut();
    if d.inside {
        text.pop();
        tail.insert(0, d.mark);
    } else {
        tail.remove(0);
        text.push(d.mark);
    }
}
