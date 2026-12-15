use super::{Candidate, PairQueryTerm, SharedQueryTerm};
use icu_normalizer::ComposingNormalizer;
use regex::Regex;
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

const MAX_WORDS: usize = 256;
const MAX_LABEL_CHARS: usize = 56;
static WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\p{L}\p{N}][\p{L}\p{M}\p{N}]*").unwrap());
static RELEVANCE_STOPWORDS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "change al cómo con cuando cuándo de del dos el en es la las lo los ocurre para por puede que qué se ser su un una
     بين حول عند هل هي هو ما كل لماذا ظاهرة وهو قد توجد يحدث يكون"
        .split_whitespace()
        .collect()
});

struct Evidence<'a> {
    documents: u64,
    headings: u64,
    first_index: usize,
    first_span: &'a str,
}

pub(super) struct Labels<'a> {
    candidates: &'a [Candidate<'a>],
    phrases: HashMap<String, Evidence<'a>>,
    query: String,
}

impl<'a> Labels<'a> {
    pub(super) fn new(candidates: &'a [Candidate<'a>], query: &str) -> Self {
        let mut phrases = HashMap::<_, Evidence<'_>>::new();
        for (index, candidate) in candidates.iter().enumerate() {
            visit(candidate, |display, heading| {
                let evidence = phrases.entry(key(display)).or_insert(Evidence {
                    documents: 0,
                    headings: 0,
                    first_index: index,
                    first_span: display,
                });
                evidence.documents |= 1 << index;
                if heading {
                    evidence.headings |= 1 << index;
                }
            });
        }
        let query = WORD
            .find_iter(query)
            .map(|word| key(word.as_str()))
            .collect::<Vec<_>>()
            .join(" ");
        Self {
            candidates,
            phrases,
            query: format!(" {query} "),
        }
    }

    // Ranking always returns its best available matches. Require minimal
    // source corroboration before promoting any of those matches into topics.
    pub(super) fn corroborates_query(&self) -> bool {
        self.query
            .split_whitespace()
            .filter_map(|word| self.phrases.get(word))
            .fold(0u64, |documents, evidence| documents | evidence.documents)
            .count_ones()
            >= 2
    }

    #[cfg(all(test, feature = "experimental-search-embeddings-core"))]
    pub(super) fn query_documents(&self) -> u64 {
        self.query
            .split_whitespace()
            .filter(|word| {
                word.chars().take(3).count() >= 3
                    && !matches!(
                        *word,
                        "about"
                            | "also"
                            | "does"
                            | "different"
                            | "help"
                            | "keep"
                            | "make"
                            | "many"
                            | "other"
                            | "use"
                            | "used"
                            | "ways"
                            | "when"
                            | "why"
                    )
            })
            .filter_map(|word| self.phrases.get(word))
            .fold(0, |documents, evidence| documents | evidence.documents)
    }

    #[cfg(all(test, feature = "experimental-search-embeddings-core"))]
    pub(super) fn recurring<'b>(
        &'b self,
        supported: u64,
    ) -> impl Iterator<Item = (&'b str, &'a str, u64)> + 'b {
        self.phrases.iter().filter_map(move |(phrase, evidence)| {
            let members = evidence.documents & supported;
            if members.count_ones() < 2
                || (!phrase.contains(' ') && evidence.headings & members == 0)
                || self.query.contains(&format!(" {phrase} "))
            {
                return None;
            }
            Some((
                phrase.as_str(),
                self.display(phrase, evidence, members)?,
                members,
            ))
        })
    }

    #[cfg(all(test, feature = "experimental-search-embeddings-core"))]
    pub(super) fn anchored<'b>(
        &'b self,
        limit: usize,
    ) -> impl Iterator<Item = (&'b str, &'a str, u64)> + 'b {
        let top = (1 << limit.min(self.candidates.len())) - 1;
        let anchors = self.query_anchors();
        self.recurring(top).filter_map(move |(phrase, _, members)| {
            if !phrase.split_whitespace().all(topic_word) {
                return None;
            }
            let linked = anchors
                .iter()
                .map(|anchor| anchor & members)
                .filter(|bits| bits.count_ones() >= 2)
                .fold(0, |linked, bits| linked | bits);
            if linked == 0 {
                return None;
            }
            let evidence = self.phrases.get(phrase)?;
            Some((phrase, self.display(phrase, evidence, linked)?, linked))
        })
    }

    pub(super) fn query_anchors(&self) -> Vec<u64> {
        self.query
            .split_whitespace()
            .filter(|word| topic_word(word))
            .filter_map(|word| self.phrases.get(word))
            .map(|evidence| evidence.documents)
            .filter(|&bits| !self.too_common(bits))
            .collect()
    }

    pub(super) fn relevance_terms(&self) -> Vec<u64> {
        let mut seen = HashSet::new();
        self.query
            .split_whitespace()
            .filter(|&word| relevance_word(word) && seen.insert(word))
            .map(|word| {
                self.phrases
                    .get(word)
                    .map_or(0, |evidence| evidence.documents)
            })
            .collect()
    }

    fn too_common(&self, documents: u64) -> bool {
        documents.count_ones() as usize * 2 > self.candidates.len()
    }

    pub(super) fn inspect_pair_terms(&self, pair: [usize; 2]) -> Vec<PairQueryTerm> {
        let query: HashSet<_> = self.query.split_whitespace().collect();
        // Look at the full visible passages for diagnosis. The existing
        // evidence index remains authoritative for the grouping decision.
        let visible = pair.map(|index| {
            WORD.find_iter(self.candidates[index].text)
                .map(|word| key(word.as_str()))
                .filter(|word| query.contains(word.as_str()))
                .collect::<HashSet<_>>()
        });
        let mut seen = HashSet::new();
        let mask = (1 << pair[0]) | (1 << pair[1]);
        self.query
            .split_whitespace()
            .filter(|&word| seen.insert(word))
            .filter_map(|term| {
                let documents = self
                    .phrases
                    .get(term)
                    .map_or(0, |evidence| evidence.documents);
                let matches = std::array::from_fn(|side| {
                    visible[side].contains(term) || documents & (1 << pair[side]) != 0
                });
                if !matches[0] && !matches[1] {
                    return None;
                }
                let shared = (matches[0] && matches[1]).then(|| {
                    if !topic_word(term) {
                        SharedQueryTerm::FilteredWord
                    } else if documents & mask != mask {
                        SharedQueryTerm::OutsideEvidence
                    } else if self.too_common(documents) {
                        SharedQueryTerm::TooCommon {
                            documents: documents.count_ones(),
                        }
                    } else {
                        SharedQueryTerm::Eligible
                    }
                });
                Some(PairQueryTerm {
                    term: term.to_owned(),
                    matches,
                    shared,
                })
            })
            .collect()
    }

    pub(super) fn best<'b>(
        &self,
        indices: &[usize],
        used: impl Iterator<Item = &'b str>,
    ) -> Option<&'a str> {
        self.best_where(indices, used, |_| true)
    }

    pub(super) fn best_where<'b>(
        &self,
        indices: &[usize],
        used: impl Iterator<Item = &'b str>,
        informative: impl Fn(&str) -> bool,
    ) -> Option<&'a str> {
        let used: Vec<_> = used.map(key).collect();
        let group = indices
            .iter()
            .fold(0u64, |bits, &index| bits | (1 << index));
        let group_size = indices.len() as f64;
        let other_size = (self.candidates.len() - indices.len()) as f64;
        let (phrase, evidence, _) = self
            .phrases
            .iter()
            .filter_map(|(phrase, evidence)| {
                let support = (evidence.documents & group).count_ones();
                if support < 2 || used.contains(phrase) || !informative(phrase) {
                    return None;
                }
                let inside = f64::from(support) / group_size;
                let outside = f64::from((evidence.documents & !group).count_ones()) / other_size;
                let contrast = inside - outside;
                if inside < 0.5 || contrast < 0.25 {
                    return None;
                }
                let mut score = contrast;
                if evidence.headings & group != 0 {
                    score += 0.18;
                }
                if phrase.contains(' ') {
                    score += 0.12;
                }
                if self.query.contains(&format!(" {phrase} ")) {
                    score -= 0.25;
                }
                Some((phrase, evidence, score))
            })
            .max_by(|(left, _, left_score), (right, _, right_score)| {
                left_score
                    .total_cmp(right_score)
                    .then_with(|| right.len().cmp(&left.len()))
                    .then_with(|| right.cmp(left))
            })?;

        self.display(phrase, evidence, group)
    }

    fn display(&self, phrase: &str, evidence: &Evidence<'a>, group: u64) -> Option<&'a str> {
        if group & (1 << evidence.first_index) != 0 {
            return Some(evidence.first_span);
        }
        // The first spelling may come from an outlier. Display an occurrence
        // found in an actual group member, preserving its authored spelling.
        let candidate = &self.candidates[(group & evidence.documents).trailing_zeros() as usize];
        let mut found = None;
        visit(candidate, |span, _| {
            if found.is_none() && key(span) == phrase {
                found = Some(span);
            }
        });
        found
    }
}

fn relevance_word(word: &str) -> bool {
    topic_word(word) && !RELEVANCE_STOPWORDS.contains(word)
}

pub(super) fn relevance_label(label: &str) -> bool {
    if !informative_heading(label)
        || matches!(
            label,
            "حقائق رئيسية"
                | "panorama general"
                | "información general"
                | "datos y cifras"
                | "principales datos"
        )
    {
        return false;
    }
    let words: Vec<_> = WORD.find_iter(label).map(|word| word.as_str()).collect();
    words.first().is_some_and(|word| relevance_word(word))
        && words.last().is_some_and(|word| relevance_word(word))
        && words
            .iter()
            .filter(|word| relevance_word(word))
            .take(2)
            .count()
            == 2
}

pub(super) fn topic_word(word: &str) -> bool {
    useful_word(word)
        && !matches!(
            word,
            "about"
                | "after"
                | "all"
                | "also"
                | "any"
                | "before"
                | "could"
                | "different"
                | "does"
                | "each"
                | "first"
                | "had"
                | "has"
                | "have"
                | "help"
                | "however"
                | "if"
                | "important"
                | "information"
                | "instead"
                | "its"
                | "keep"
                | "like"
                | "likely"
                | "make"
                | "many"
                | "more"
                | "most"
                | "need"
                | "new"
                | "not"
                | "note"
                | "one"
                | "other"
                | "own"
                | "see"
                | "should"
                | "some"
                | "than"
                | "then"
                | "there"
                | "these"
                | "those"
                | "tip"
                | "under"
                | "use"
                | "used"
                | "using"
                | "very"
                | "ways"
                | "when"
                | "where"
                | "why"
                | "will"
                | "without"
                | "would"
                | "you"
                | "your"
        )
}

fn key(text: &str) -> String {
    let mut collapsed = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !collapsed.is_empty() {
            collapsed.push(' ');
        }
        collapsed.push_str(word);
    }
    let lower = collapsed.to_lowercase();
    match ComposingNormalizer::new_nfc().normalize(&lower) {
        std::borrow::Cow::Borrowed(_) => lower,
        std::borrow::Cow::Owned(normalized) => normalized,
    }
}

fn visit<'a>(candidate: &Candidate<'a>, mut phrase: impl FnMut(&'a str, bool)) {
    if let Some(heading) = candidate
        .heading
        .filter(|heading| heading.len() <= MAX_LABEL_CHARS * 4)
        .map(str::trim)
        .filter(|heading| informative_heading(heading))
    {
        phrase(heading, true);
    }
    let mut previous = None;
    for word in WORD.find_iter(candidate.text).take(MAX_WORDS) {
        let start = word.start();
        let end = word.end();
        let useful = useful_word(word.as_str());
        if useful && readable(word.as_str()) {
            phrase(word.as_str(), false);
            if let Some((from, to)) = previous {
                let span = &candidate.text[from..end];
                if candidate.text[to..start].chars().all(char::is_whitespace) && readable(span) {
                    phrase(span, false);
                }
            }
        }
        previous = useful.then_some((start, end));
    }
}

fn informative_heading(heading: &str) -> bool {
    if !readable(heading)
        || matches!(
            key(heading).as_str(),
            "introduction"
                | "overview"
                | "summary"
                | "conclusion"
                | "notes"
                | "field notes"
                | "مقدمة"
                | "نظرة عامة"
                | "ملخص"
                | "خاتمة"
                | "ملاحظات"
        )
    {
        return false;
    }
    let mut words = WORD.find_iter(heading);
    let Some(first) = words.next() else {
        return false;
    };
    if matches!(
        first.as_str().to_lowercase().as_str(),
        "section"
            | "chapter"
            | "part"
            | "appendix"
            | "page"
            | "الفصل"
            | "القسم"
            | "الجزء"
            | "الصفحة"
    ) {
        return words.any(|word| {
            useful_word(word.as_str())
                && !word.as_str().chars().all(|ch| {
                    ch.is_numeric()
                        || matches!(
                            ch.to_ascii_lowercase(),
                            'i' | 'v' | 'x' | 'l' | 'c' | 'd' | 'm'
                        )
                })
        });
    }
    useful_word(first.as_str()) || words.any(|word| useful_word(word.as_str()))
}

fn readable(text: &str) -> bool {
    text.chars().take(MAX_LABEL_CHARS + 1).count() <= MAX_LABEL_CHARS
        && !text.chars().any(char::is_control)
}

fn useful_word(word: &str) -> bool {
    // Most generic words are suppressed by cross-group frequency. This short
    // list prevents frequent function words becoming labels or phrase endpoints.
    word.chars().take(2).count() >= 2
        && word.chars().any(char::is_alphabetic)
        && !matches!(
            word.to_lowercase().as_str(),
            "an" | "and"
                | "are"
                | "as"
                | "at"
                | "be"
                | "can"
                | "by"
                | "do"
                | "for"
                | "from"
                | "how"
                | "in"
                | "is"
                | "it"
                | "of"
                | "on"
                | "or"
                | "that"
                | "the"
                | "their"
                | "they"
                | "this"
                | "to"
                | "was"
                | "were"
                | "what"
                | "which"
                | "with"
                | "في"
                | "من"
                | "مع"
                | "إلى"
                | "على"
                | "عن"
                | "أو"
                | "كما"
                | "هذا"
                | "هذه"
                | "ذلك"
                | "التي"
                | "الذي"
                | "كيف"
                | "كانت"
        )
}
