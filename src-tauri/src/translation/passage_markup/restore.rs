//! Rebuild the reader block using validated draft text and source-owned elements.
use super::{marker_id, ParagraphPlan, BACKLINK};
use kuchikiki::NodeRef;

/// A leading small-print label gives an interior break a source-owned anchor.
/// Ordinary prose wraps and trailing breaks have no such boundary in English.
fn label_separator(label: &NodeRef) -> Option<NodeRef> {
    let blank = |n: &NodeRef| n.as_text().is_some_and(|s| s.borrow().trim().is_empty());
    if label.as_element()?.name.local.as_ref() != "small"
        || !label.preceding_siblings().all(|n| blank(&n))
        || label.parent()?.as_element()?.name.local.as_ref() != "p"
    {
        return None;
    }
    let separator = label.following_siblings().find(|n| !blank(n))?;
    let el = separator.as_element()?;
    (el.name.local.as_ref() == "br"
        && el.attributes.borrow().map.is_empty()
        && separator
            .following_siblings()
            .any(|n| !n.text_contents().trim().is_empty()))
    .then(|| NodeRef::new_element(el.name.clone(), el.attributes.borrow().map.clone()))
}

impl ParagraphPlan {
    pub(super) fn verified_note_markup(&self) -> Option<String> {
        let mut anchors = self
            .markers
            .iter()
            .enumerate()
            .filter(|(_, m)| m.tag == "a");
        let (id, marker) = anchors.next()?;
        if anchors.next().is_some() {
            return None;
        }
        self.note_markup(id, marker)
    }

    fn note_markup(&self, id: usize, marker: &super::Marker) -> Option<String> {
        let el = marker.element.as_ref()?.as_element()?;
        let attrs = el.attributes.borrow();
        if !marker.local_note
            || attrs.get("role") != Some("doc-noteref")
            || attrs.get("href")?.starts_with('#')
        {
            return None;
        }
        let label = marker.fixed_label.as_ref()?;
        if label.is_empty() || !label.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        Some(format!(
            "<a data-pc=\"{id}\"><sup data-pc=\"{}\">{label}</sup></a>",
            id + 1
        ))
    }

    pub(super) fn supports_multi_note_review(&self) -> bool {
        let mut count = 0;
        for (id, marker) in self
            .markers
            .iter()
            .enumerate()
            .filter(|(_, m)| m.tag == "a")
        {
            if marker.parent.is_some()
                || !self
                    .note_markup(id, marker)
                    .is_some_and(|markup| self.input.contains(&markup))
            {
                return false;
            }
            count += 1;
        }
        count >= 2 && self.markers.iter().any(|m| m.review_name().is_some())
    }

    /// A matching terminal suffix makes the damaged opener unambiguous.
    pub(super) fn terminal_note_suffix(&self) -> Option<String> {
        let markup = self.verified_note_markup()?;
        let suffix = format!("{}</p>", markup.strip_prefix('<')?);
        self.model_input()
            .ends_with(&format!("<{suffix}"))
            .then_some(suffix)
    }

    fn repair_terminal_note_opener(&self, draft: &str) -> Option<String> {
        let suffix = self.terminal_note_suffix()?;
        let prefix = draft.strip_suffix(&format!("</{suffix}"))?;
        Some(format!("{prefix}<{suffix}"))
    }

    /// A bare closing anchor loses its marker ID. Only a reader may approve
    /// this reconstruction: a valid reference cannot establish claim fidelity.
    pub(super) fn terminal_note_for_review(&self, draft: &str) -> Option<String> {
        let suffix = self.terminal_note_suffix()?;
        let (_, tail) = suffix.split_once('>')?;
        let prefix = draft.trim().strip_suffix(&format!("</a>{tail}"))?;
        if prefix.contains("<a")
            || prefix.contains("</a")
            || self.finish_prose(draft).err() != Some("xml-mismatched-tags")
        {
            return None;
        }
        Some(format!("{prefix}<{suffix}"))
    }

    /// IDs on flattened spans, page anchors or French ordinal suffixes can
    /// be cross-reference destinations. Keep the original if any would vanish.
    pub(in crate::translation) fn keeps_destinations(&self, target: &NodeRef) -> bool {
        let mut restored = std::collections::BTreeMap::new();
        for el in self
            .markers
            .iter()
            .filter_map(|m| m.element.as_ref())
            .cloned()
            .chain(self.heading_destinations.iter().flatten().cloned())
            .chain(
                self.backlink
                    .iter()
                    .flat_map(|b| b.node.inclusive_descendants()),
            )
            .filter_map(|n| n.into_element_ref())
        {
            for key in ["id", "name"] {
                if let Some(value) = el.attributes.borrow().get(key) {
                    *restored.entry((key, value.to_owned())).or_insert(0usize) += 1;
                }
            }
        }
        for el in target.descendants().filter_map(|n| n.into_element_ref()) {
            for key in ["id", "name"] {
                if let Some(value) = el.attributes.borrow().get(key) {
                    match restored.get_mut(&(key, value.to_owned())) {
                        Some(count) if *count > 0 => *count -= 1,
                        _ => return false,
                    }
                }
            }
        }
        true
    }

    /// Only validated text enters the saved reader. Restore element names and
    /// attributes from the source so model output cannot invent a URL or ID.
    pub(in crate::translation) fn replace_block(
        &self,
        target: &NodeRef,
        output: &str,
    ) -> Result<(), &'static str> {
        let strict = self.finish_prose(output);
        // Hy can put prose immediately after "<p ". Only replace that one ASCII
        // space, then run the entire strict parser and marker validation again.
        let prose_opener = || {
            let body = output.strip_prefix("<p ")?.strip_suffix("</p>")?;
            let (word, _) = body.split_once(' ')?;
            (word.starts_with(|c: char| c.is_ascii_uppercase())
                && word.bytes().all(|b| b.is_ascii_alphabetic())
                && !body.split('<').next()?.contains(['=', '>']))
            .then_some(())
        };
        let repaired = match strict {
            Err("xml-missing-equals") if prose_opener().is_some() => {
                Some(output.replacen("<p ", "<p>", 1))
            }
            Err("xml-unclosed-tag") => self.repair_terminal_note_opener(output),
            _ => None,
        };
        let (output, checked) = match repaired.as_deref() {
            Some(text) => (text, self.finish_prose(text)),
            None => (output, strict),
        };
        let (preview, issue) = checked.map_err(|reason| {
            if reason == "reference-label" {
                "reference-label"
            } else {
                // The replay can identify the failed check without logging any model text.
                #[cfg(test)]
                eprintln!("draft_check={reason}");
                "invalid-draft"
            }
        })?;
        if let Some(issue) = issue {
            #[cfg(test)]
            eprintln!("draft_check={issue}");
            return Err(issue);
        }
        let fragment = NodeRef::new_document();
        if self.markers.is_empty() {
            for run in preview.translation {
                fragment.append(NodeRef::new_text(run.text));
            }
        } else {
            let xml = format!("<envelope>{output}</envelope>");
            let doc = roxmltree::Document::parse(&xml).map_err(|_| "invalid-draft")?;
            fn append(plan: &ParagraphPlan, parent: &NodeRef, n: roxmltree::Node) {
                if let Some(text) = n.text().filter(|_| n.is_text()) {
                    parent.append(NodeRef::new_text(text));
                    return;
                }
                let source = marker_id(n).and_then(|id| plan.markers[id].element.as_ref());
                let shell = source.and_then(|node| node.as_element()).map(|el| {
                    NodeRef::new_element(el.name.clone(), el.attributes.borrow().map.clone())
                });
                for child in n.children() {
                    append(plan, shell.as_ref().unwrap_or(parent), child);
                }
                if let Some(shell) = shell {
                    parent.append(shell);
                    if let Some(separator) = source.and_then(label_separator) {
                        parent.append(separator);
                    }
                }
            }
            append(self, &fragment, doc.root_element());
        }
        if let Some(link) = &self.backlink {
            let anchor = target
                .select_first(BACKLINK)
                .map_err(|_| "reference-label")?;
            if link.leading {
                if link.separated {
                    fragment.prepend(NodeRef::new_text(" "));
                }
                fragment.prepend(anchor.as_node().clone());
            } else {
                if link.separated {
                    fragment.append(NodeRef::new_text(" "));
                }
                fragment.append(anchor.as_node().clone());
            }
        }
        for (edge, anchor) in self.heading_destinations.iter().enumerate() {
            if let Some(el) = anchor.as_ref().and_then(|node| node.as_element()) {
                let shell =
                    NodeRef::new_element(el.name.clone(), el.attributes.borrow().map.clone());
                if edge == 0 {
                    fragment.prepend(shell);
                } else {
                    fragment.append(shell);
                }
            }
        }
        // Marker validation has already established the note identity. Use the
        // original block while it still owns the publisher's emphasis boundary.
        if let Some(link) = self
            .markers
            .iter()
            .find(|m| m.tag == "a" && m.local_note)
            .and_then(|m| m.style.link.as_ref())
        {
            super::quotation_emphasis::correct(target, &fragment, &link.href);
        }
        for child in target.children() {
            child.detach();
        }
        for child in fragment.children() {
            target.append(child);
        }
        Ok(())
    }
}
