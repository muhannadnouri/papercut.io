//! Recognize a French century only when the markup and adjacent prose agree.
use super::{NodeRef, PreviewRun, RunStyle};
use unicode_segmentation::UnicodeSegmentation;

const CENTURIES: &[(&str, &str, &str)] = &[
    ("I", "1st", "first"),
    ("II", "2nd", "second"),
    ("III", "3rd", "third"),
    ("IV", "4th", "fourth"),
    ("V", "5th", "fifth"),
    ("VI", "6th", "sixth"),
    ("VII", "7th", "seventh"),
    ("VIII", "8th", "eighth"),
    ("IX", "9th", "ninth"),
    ("X", "10th", "tenth"),
    ("XI", "11th", "eleventh"),
    ("XII", "12th", "twelfth"),
    ("XIII", "13th", "thirteenth"),
    ("XIV", "14th", "fourteenth"),
    ("XV", "15th", "fifteenth"),
    ("XVI", "16th", "sixteenth"),
    ("XVII", "17th", "seventeenth"),
    ("XVIII", "18th", "eighteenth"),
    ("XIX", "19th", "nineteenth"),
    ("XX", "20th", "twentieth"),
    ("XXI", "21st", "twenty-first"),
];

pub(super) struct Century {
    digits: &'static str,
    spelled: &'static str,
    style: RunStyle,
}

impl Century {
    /// Only the sole, attribute-free raised suffix is disposable. An ID, note
    /// link, exponent or second century needs its original protection.
    pub(super) fn recognize(small: &NodeRef, paragraph: &str, style: RunStyle) -> Option<Self> {
        let sup = small.first_child()?;
        let letter = sup.first_child()?;
        if sup.as_element()?.name.local.as_ref() != "sup"
            || !small.as_element()?.attributes.borrow().map.is_empty()
            || !sup.as_element()?.attributes.borrow().map.is_empty()
            || sup.next_sibling().is_some()
            || letter.next_sibling().is_some()
            || style.superscript
        {
            return None;
        }
        let next = small.next_sibling()?;
        let next = next.as_text()?.borrow();
        if !next.starts_with(char::is_whitespace)
            || next.unicode_words().next()? != "siècle"
            || !next.trim_start().starts_with("siècle")
            || paragraph
                .unicode_words()
                .filter(|w| matches!(*w, "siècle" | "siècles"))
                .count()
                != 1
        {
            return None;
        }
        let prev = small.previous_sibling()?;
        let prev = prev.as_text()?.borrow();
        let number = prev.rsplit(char::is_whitespace).next()?;
        let &(_, digits, spelled) = CENTURIES.iter().find(|c| c.0 == number)?;
        if letter.as_text()?.borrow().as_str() != if number == "I" { "er" } else { "e" } {
            return None;
        }
        Some(Self {
            digits,
            spelled,
            style,
        })
    }

    /// Verify the value inside the same source-owned link/emphasis scope.
    /// A second mention makes matching by value alone ambiguous.
    pub(super) fn preserved(&self, plain: &str, runs: &[PreviewRun]) -> bool {
        if plain
            .unicode_words()
            .filter(|w| w.eq_ignore_ascii_case("century") || w.eq_ignore_ascii_case("centuries"))
            .count()
            != 1
        {
            return false;
        }
        runs.iter().filter(|r| r.style == self.style).any(|r| {
            let mut words = r.text.split_whitespace();
            let mut previous = "";
            words.any(|w| {
                let token = w
                    .trim_end_matches(|c: char| c.is_ascii_punctuation() || matches!(c, '”' | '’'));
                // English uses the hyphenated form before a noun ("first-century fragment").
                let ordinal = if token.eq_ignore_ascii_case("century") {
                    Some(previous)
                } else {
                    token.rsplit_once('-').and_then(|(ordinal, noun)| {
                        noun.eq_ignore_ascii_case("century").then_some(ordinal)
                    })
                };
                let found = ordinal.is_some_and(|n| {
                    n.eq_ignore_ascii_case(self.digits) || n.eq_ignore_ascii_case(self.spelled)
                });
                previous = w;
                found
            })
        })
    }
}
