//! The book text the TV shows, held in Rust for the session so the session worker
//! can answer the receiver's `need` requests itself. The WebView may be paused
//! (Android with the screen off), so nothing here waits on JavaScript.
//!
//! Protocol: `docs/chromecast-casting.md`, "Custom Namespace Protocol".
use serde::{Deserialize, Serialize};
use serde_json::json;

/// At most this many chunks per window.
const WINDOW_CHUNKS: usize = 30;
/// Headroom under the Cast 64 KB message limit for the envelope and JSON escaping.
const WINDOW_BYTES: usize = 48 * 1024;
/// One chunk never gets more than this, so a huge paragraph cannot starve the window.
const CHUNK_BYTES: usize = 8 * 1024;
/// Bounds on what the WebView may hand over. A 24.8-hour book (the WAV ceiling)
/// is about 1.5 MB of text and tens of thousands of chunks.
const MAX_CHUNKS: usize = 200_000;
const MAX_TEXT_BYTES: usize = 32 * 1024 * 1024;

/// One chunk's timing and text, as the frontend sends it (`cast_set_reader`).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chunk {
    pub start_sec: f64,
    pub duration_sec: f64,
    pub text: String,
}

/// The app theme the TV mirrors and the cast menu's background wave.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    pub theme: Theme,
    pub wave: Wave,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    #[default]
    Dark,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Wave {
    Moving,
    #[default]
    Still,
    Off,
}

/// A part of the book for the TV to hold: where it starts, how long it is, and its
/// text as the JSON the receiver page downloads.
pub struct Section {
    pub start: f64,
    pub seconds: f64,
    pub text: String,
}

/// The book for one playback: a fresh `session` token per book, so the receiver
/// drops windows from any earlier playback.
#[derive(Debug)]
pub struct Book {
    pub session: String,
    chunks: Vec<Chunk>,
}

impl Book {
    /// Checks the WebView's book against the bounds above: finite, non-negative,
    /// ascending start times, at most `MAX_CHUNKS` chunks and `MAX_TEXT_BYTES`.
    ///
    /// Example: `Book::new("ab12…".into(), chunks)` → `Err` for a NaN start.
    pub fn new(session: String, chunks: Vec<Chunk>) -> Result<Self, String> {
        let text: usize = chunks.iter().map(|chunk| chunk.text.len()).sum();
        if chunks.len() > MAX_CHUNKS || text > MAX_TEXT_BYTES {
            return Err("The audiobook is too long to show on the TV".into());
        }
        let valid = |n: f64| n.is_finite() && n >= 0.0;
        let ordered = chunks
            .windows(2)
            .all(|pair| pair[0].start_sec <= pair[1].start_sec);
        if !ordered
            || !chunks
                .iter()
                .all(|chunk| valid(chunk.start_sec) && valid(chunk.duration_sec))
        {
            return Err("Invalid audiobook timing".into());
        }
        Ok(Self { session, chunks })
    }

    /// Index of the chunk playing at `seconds`: the last one starting at or before
    /// it, else the first. Same mapping as `findPlaybackChunk` in
    /// `playbackTimeline.ts`. Example: chunks every 2 s, 7.5 s → 3.
    pub fn index_at(&self, seconds: f64) -> usize {
        self.chunks
            .partition_point(|chunk| chunk.start_sec <= seconds)
            .saturating_sub(1)
    }

    /// The book's length in seconds.
    pub fn seconds(&self) -> f64 {
        self.chunks
            .last()
            .map_or(0.0, |chunk| chunk.start_sec + chunk.duration_sec)
    }

    /// The part of the book the TV should hold for someone listening at `seconds`:
    /// whole chunks from five minutes before it (so skipping back stays inside), for
    /// at most `limit` seconds. Chunk times count from the part's start.
    ///
    /// Example: at 2 h into a 6-hour book, with a limit of 4 h → 1:55 to 5:55.
    pub fn section(&self, seconds: f64, limit: f64, look: Look) -> Section {
        let first = self.index_at(seconds - 300.0);
        let start = self.chunks.get(first).map_or(0.0, |chunk| chunk.start_sec);
        let chunks: Vec<_> = self
            .chunks
            .iter()
            .enumerate()
            .skip(first)
            .take_while(|(_, chunk)| chunk.start_sec + chunk.duration_sec <= start + limit)
            .collect();
        let end = chunks
            .last()
            .map_or(start, |(_, chunk)| chunk.start_sec + chunk.duration_sec);
        let text = json!({
            "v": 1,
            "session": self.session,
            "total": self.chunks.len(),
            "theme": look.theme,
            "wave": look.wave,
            "chunks": chunks.iter().map(|(i, chunk)| json!({
                "i": i,
                "startSec": chunk.start_sec - start,
                "durationSec": chunk.duration_sec,
                "text": clip(&chunk.text, CHUNK_BYTES),
            })).collect::<Vec<_>>(),
        });
        Section {
            start,
            seconds: end - start,
            text: text.to_string(),
        }
    }

    /// A window with no chunks: changes only the TV's look, while it holds its own text.
    pub fn look(&self, look: Look) -> String {
        json!({
            "v": 1,
            "type": "window",
            "session": self.session,
            "total": self.chunks.len(),
            "theme": look.theme,
            "wave": look.wave,
            "chunks": [],
        })
        .to_string()
    }

    /// Serializes the window of up to 30 chunks starting at `from` (clamped to the
    /// book), stopping early so the message stays under 48 KB, but always with at
    /// least one chunk. Carries the `look` so the TV matches the app.
    ///
    /// Example: `book.window(120, look)` →
    /// `{"v":1,"type":"window","session":"…","total":412,"from":120,"theme":"dark","wave":"moving","chunks":[{"i":120,…}]}`
    pub fn window(&self, from: usize, look: Look) -> String {
        let start = from.min(self.chunks.len().saturating_sub(1));
        let mut message = json!({
            "v": 1,
            "type": "window",
            "session": self.session,
            "total": self.chunks.len(),
            "from": start,
            "theme": look.theme,
            "wave": look.wave,
            "chunks": [],
        });
        let mut size = message.to_string().len();
        let mut chunks = Vec::new();
        for (i, chunk) in self
            .chunks
            .iter()
            .enumerate()
            .skip(start)
            .take(WINDOW_CHUNKS)
        {
            let entry = json!({
                "i": i,
                "startSec": chunk.start_sec,
                "durationSec": chunk.duration_sec,
                "text": clip(&chunk.text, CHUNK_BYTES),
            });
            let added = entry.to_string().len() + 1;
            if !chunks.is_empty() && size + added > WINDOW_BYTES {
                break;
            }
            size += added;
            chunks.push(entry);
        }
        message["chunks"] = chunks.into();
        message.to_string()
    }
}

/// Shortens `text` to at most `limit` UTF-8 bytes, ending with an ellipsis, on a
/// character boundary. Display only; the audio is unaffected.
fn clip(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut end = limit - '…'.len_utf8();
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", text[..end].trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn book(count: usize, text: impl Fn(usize) -> String) -> Book {
        let chunks = (0..count)
            .map(|i| Chunk {
                start_sec: i as f64 * 2.0,
                duration_sec: 2.0,
                text: text(i),
            })
            .collect();
        Book::new("abc".into(), chunks).unwrap()
    }
    fn parse(message: &str) -> Value {
        serde_json::from_str(message).unwrap()
    }

    #[test]
    fn sends_up_to_30_chunks_from_the_requested_one_clamped_to_the_book() {
        let b = book(100, |i| format!("Chunk {i}"));
        let window = parse(&b.window(40, Look::default()));
        assert_eq!(window["v"], 1);
        assert_eq!(window["type"], "window");
        assert_eq!(window["session"], "abc");
        assert_eq!(window["total"], 100);
        assert_eq!(window["from"], 40);
        assert_eq!(
            (window["theme"].clone(), window["wave"].clone()),
            ("dark".into(), "still".into())
        );
        let indexes: Vec<u64> = window["chunks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["i"].as_u64().unwrap())
            .collect();
        assert_eq!(indexes, (40..70).collect::<Vec<_>>());
        assert_eq!(
            parse(&b.window(98, Look::default()))["chunks"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            parse(&book(5, |_| "x".into()).window(99, Look::default()))["from"],
            4
        );
    }

    #[test]
    fn stays_under_48_kb_and_clips_a_huge_chunk_for_display_only() {
        let b = book(30, |_| "ب".repeat(10_000));
        let message = b.window(0, Look::default());
        assert!(message.len() <= WINDOW_BYTES);
        let chunks = parse(&message)["chunks"].as_array().unwrap().clone();
        assert!(!chunks.is_empty());
        let text = chunks[0]["text"].as_str().unwrap();
        assert!(text.ends_with('…'));
        assert!(text.len() <= CHUNK_BYTES);
    }

    #[test]
    fn maps_a_playback_time_to_the_chunk_being_read() {
        let b = book(10, |_| String::new());
        assert_eq!(b.index_at(7.5), 3);
        assert_eq!(b.index_at(999.0), 9);
        assert_eq!(b.index_at(-1.0), 0);
        assert_eq!(book(0, |_| String::new()).index_at(3.0), 0);
    }

    #[test]
    fn a_section_holds_whole_chunks_around_the_listener_on_its_own_clock() {
        let b = book(1000, |i| format!("Chunk {i}"));
        assert_eq!(b.seconds(), 2000.0);
        let section = b.section(1000.5, 101.0, Look::default());
        assert_eq!((section.start, section.seconds), (700.0, 100.0));
        let text = parse(&section.text);
        assert_eq!(text["chunks"].as_array().unwrap().len(), 50);
        assert_eq!(text["chunks"][0]["i"], 350);
        assert_eq!(text["chunks"][1]["startSec"], 2.0);
        // Near the start and the end of the book: what there is.
        assert_eq!(b.section(100.0, 50.0, Look::default()).start, 0.0);
        let last = b.section(1999.0, 9000.0, Look::default());
        assert_eq!(last.start + last.seconds, 2000.0);
    }

    #[test]
    fn rejects_bad_timing_and_oversized_books() {
        let chunk = |start: f64| Chunk {
            start_sec: start,
            duration_sec: 1.0,
            text: String::new(),
        };
        assert!(Book::new("s".into(), vec![chunk(f64::NAN)]).is_err());
        assert!(Book::new("s".into(), vec![chunk(-1.0)]).is_err());
        assert!(
            Book::new("s".into(), vec![chunk(5.0), chunk(1.0)]).is_err(),
            "out of order"
        );
        let huge = Chunk {
            text: "a".repeat(MAX_TEXT_BYTES + 1),
            ..chunk(0.0)
        };
        assert!(Book::new("s".into(), vec![huge]).is_err());
    }

    #[test]
    fn look_parses_the_frontend_strings() {
        let look: Look = serde_json::from_str(r#"{"theme":"light","wave":"moving"}"#).unwrap();
        assert_eq!(
            look,
            Look {
                theme: Theme::Light,
                wave: Wave::Moving
            }
        );
        assert!(serde_json::from_str::<Look>(r#"{"theme":"pink","wave":"off"}"#).is_err());
    }
}
