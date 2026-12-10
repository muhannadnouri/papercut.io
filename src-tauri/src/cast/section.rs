//! The part of an audiobook the TV holds in memory, so it plays on with the app
//! asleep or gone: up to `SECONDS` of the track as Ogg Opus, plus its text.
//!
//! Flow: the session worker picks a start (`reader::Book::section`), encodes it
//! here on a background thread while the TV streams the WAV, serves both, and tells
//! the TV to `hold` them ("Holding A Section" in `docs/chromecast-casting.md`).
//!
//! Nothing is kept on disk. Encoding splits across CPU cores and is far faster than
//! real time (a 40-minute book took 1.8 s on an 8-core PC).
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

/// The longest section: at 32 kbit/s about 59 MB. A Chromecast 3rd gen played
/// 60 MB from memory and failed at 80 MB; the receiver page refuses over 61 MB.
pub const SECONDS: f64 = 4.0 * 3600.0;
/// Opus input rate. Other tracks are resampled to it.
const RATE: u32 = 24_000;
/// 20 ms, Opus' usual frame. Counted at `RATE`; Ogg counts at 48 kHz.
const FRAME: usize = RATE as usize / 50;
const FRAME_48K: u64 = 960;
const BITRATE: i32 = 32_000;
/// Encoder effort, 0–10. 5 is a third of the default's time for speech.
const COMPLEXITY: i32 = 5;
/// Frames each core encodes and throws away before its own, so the decoder finds
/// no seam where two cores' work meets.
const PREROLL: usize = 10;
/// Frames per Ogg page: one second.
const PAGE: usize = 50;

/// Encodes up to `seconds` of the WAV at `track`, from `start` seconds, as Ogg Opus.
/// Fails for anything but 16-bit mono PCM, and once `stop` is set.
///
/// Example: `encode(track, 300.0, SECONDS, &stop)?` → bytes of a 4-hour `.ogg`.
pub fn encode(track: &Path, start: f64, seconds: f64, stop: &AtomicBool) -> io::Result<Vec<u8>> {
    let wav = Wav::open(track)?;
    let left = (wav.seconds() - start).min(seconds).max(0.0);
    // Ogg's end position, in 48 kHz samples: players skip PRE_SKIP of them.
    let playable = (left * 48_000.0).round() as u64;
    let end = playable + u64::from(PRE_SKIP);
    let frames = end.div_ceil(FRAME_48K) as usize;
    if playable == 0 {
        return Err(invalid("nothing to encode"));
    }
    let cores = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8);
    let share = frames.div_ceil(cores);
    let parts = thread::scope(|scope| {
        let jobs: Vec<_> = (0..frames)
            .step_by(share)
            .map(|from| {
                let count = share.min(frames - from);
                let wav = &wav;
                scope.spawn(move || encode_frames(track, wav, start, from, count, stop))
            })
            .collect();
        jobs.into_iter()
            .map(|job| {
                job.join()
                    .unwrap_or_else(|_| Err(invalid("encoder panicked")))
            })
            .collect::<io::Result<Vec<_>>>()
    })?;
    mux(parts, wav.rate, end, stop)
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Where a WAV's samples are and how fast they play.
#[derive(Debug, PartialEq)]
struct Wav {
    rate: u32,
    data_at: u64,
    samples: u64,
}

impl Wav {
    /// Reads the `fmt ` and `data` chunk headers; see `encode` for what is accepted.
    fn open(path: &Path) -> io::Result<Self> {
        let mut file = BufReader::new(File::open(path)?);
        let mut head = [0u8; 12];
        file.read_exact(&mut head)?;
        if &head[..4] != b"RIFF" || &head[8..] != b"WAVE" {
            return Err(invalid("not a WAV"));
        }
        let mut rate = None;
        loop {
            let mut chunk = [0u8; 8];
            file.read_exact(&mut chunk)?;
            let size = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
            match &chunk[..4] {
                b"fmt " if size >= 16 => {
                    let mut fmt = [0u8; 16];
                    file.read_exact(&mut fmt)?;
                    let word = |at: usize| u16::from_le_bytes([fmt[at], fmt[at + 1]]);
                    // PCM (1), or extensible (0xFFFE); one channel; 16 bits.
                    if !matches!(word(0), 1 | 0xFFFE) || word(2) != 1 || word(14) != 16 {
                        return Err(invalid("not 16-bit mono PCM"));
                    }
                    rate = Some(u32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]))
                        .filter(|rate| (8_000..=192_000).contains(rate));
                    file.seek_relative(i64::from(size - 16 + size % 2))?;
                }
                b"data" => {
                    let data_at = file.stream_position()?;
                    return Ok(Self {
                        rate: rate.ok_or_else(|| invalid("no usable format"))?,
                        data_at,
                        samples: u64::from(size) / 2,
                    });
                }
                _ => file.seek_relative(i64::from(size) + i64::from(size % 2))?,
            }
        }
    }

    fn seconds(&self) -> f64 {
        self.samples as f64 / f64::from(self.rate)
    }
}

/// `count` encoded frames, from frame `from` after `start` seconds: the packets end
/// to end, and each one's size.
fn encode_frames(
    track: &Path,
    wav: &Wav,
    start: f64,
    from: usize,
    count: usize,
    stop: &AtomicBool,
) -> io::Result<(Vec<u8>, Vec<u16>)> {
    let preroll = PREROLL.min(from);
    let mut encoder = Encoder::new()?;
    let mut source = Samples::open(track, wav, start, (from - preroll) * FRAME)?;
    let mut bytes = Vec::with_capacity(count * 90);
    let mut sizes = Vec::with_capacity(count);
    let mut pcm = [0i16; FRAME];
    for frame in 0..preroll + count {
        if stop.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        source.fill(&mut pcm)?;
        let packet = encoder.encode(&pcm)?;
        if frame >= preroll {
            bytes.extend_from_slice(packet);
            sizes.push(packet.len() as u16);
        }
    }
    Ok((bytes, sizes))
}

/// The track's samples at `RATE`, read in order from one place; silence past the end.
/// shortcut: linear resampling, enough for speech; use a filter if a voice sounds harsh.
struct Samples {
    file: io::Take<BufReader<File>>,
    /// Source samples per output sample.
    step: f64,
    /// Where the next output sample falls between `pair`, in source samples.
    phase: f64,
    pair: [i16; 2],
}

impl Samples {
    /// Starts `skip` output samples after `start` seconds.
    fn open(track: &Path, wav: &Wav, start: f64, skip: usize) -> io::Result<Self> {
        let step = f64::from(wav.rate) / f64::from(RATE);
        let at = start * f64::from(wav.rate) + skip as f64 * step;
        let first = (at as u64).min(wav.samples);
        let mut file = BufReader::with_capacity(64 * 1024, File::open(track)?);
        file.seek(SeekFrom::Start(wav.data_at + first * 2))?;
        let mut samples = Self {
            file: file.take((wav.samples - first) * 2),
            step,
            phase: at.fract(),
            pair: [0; 2],
        };
        samples.pair = [samples.next()?, samples.next()?];
        Ok(samples)
    }

    fn next(&mut self) -> io::Result<i16> {
        // Past the end; a file shorter than its header says is an error instead.
        if self.file.limit() == 0 {
            return Ok(0);
        }
        let mut sample = [0u8; 2];
        self.file.read_exact(&mut sample)?;
        Ok(i16::from_le_bytes(sample))
    }

    fn fill(&mut self, out: &mut [i16]) -> io::Result<()> {
        for sample in out {
            let [a, b] = self.pair.map(f64::from);
            *sample = (a + (b - a) * self.phase) as i16;
            self.phase += self.step;
            while self.phase >= 1.0 {
                self.phase -= 1.0;
                self.pair = [self.pair[1], self.next()?];
            }
        }
        Ok(())
    }
}

/// libopus (translated to Rust, so every platform builds it without a C toolchain).
struct Encoder {
    raw: *mut unsafe_libopus::OpusEncoder,
    /// Room for the largest packet Opus makes for one 20 ms frame.
    packet: [u8; 1275],
}

impl Encoder {
    fn new() -> io::Result<Self> {
        use unsafe_libopus::{
            opus_encoder_create, opus_encoder_ctl, OPUS_APPLICATION_AUDIO, OPUS_OK,
            OPUS_SET_BITRATE_REQUEST, OPUS_SET_COMPLEXITY_REQUEST,
        };
        let mut error = OPUS_OK;
        // SAFETY: plain constructor; a null result or an error code is refused below,
        // and Drop frees the encoder. The settings are within Opus' ranges.
        unsafe {
            let raw = opus_encoder_create(RATE as i32, 1, OPUS_APPLICATION_AUDIO, &mut error);
            if raw.is_null() || error != OPUS_OK {
                return Err(invalid("no Opus encoder"));
            }
            opus_encoder_ctl!(raw, OPUS_SET_BITRATE_REQUEST, BITRATE);
            opus_encoder_ctl!(raw, OPUS_SET_COMPLEXITY_REQUEST, COMPLEXITY);
            Ok(Self {
                raw,
                packet: [0; 1275],
            })
        }
    }

    fn encode(&mut self, pcm: &[i16; FRAME]) -> io::Result<&[u8]> {
        // SAFETY: `raw` is live until Drop, `pcm` holds exactly the FRAME samples
        // passed, and the packet buffer's real size is passed as its limit.
        let size = unsafe {
            unsafe_libopus::opus_encode(
                self.raw,
                pcm.as_ptr(),
                FRAME as i32,
                self.packet.as_mut_ptr(),
                self.packet.len() as i32,
            )
        };
        usize::try_from(size)
            .ok()
            .and_then(|size| self.packet.get(..size))
            .ok_or_else(|| invalid("Opus encoding failed"))
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: created by `new`, freed once.
        unsafe { unsafe_libopus::opus_encoder_destroy(self.raw) }
    }
}

/// Opus' usual encoder delay at 48 kHz, which players skip (6.5 ms).
const PRE_SKIP: u16 = 312;

/// Wraps encoded frames in an Ogg Opus file (RFC 7845): two header pages, then a
/// page a second, each ending at `granule` 48 kHz samples and the last at `end`.
/// Fails once `stop` is set.
fn mux(
    parts: Vec<(Vec<u8>, Vec<u16>)>,
    rate: u32,
    end: u64,
    stop: &AtomicBool,
) -> io::Result<Vec<u8>> {
    let mut head = b"OpusHead\x01\x01".to_vec();
    head.extend(PRE_SKIP.to_le_bytes());
    head.extend(rate.to_le_bytes());
    head.extend([0, 0, 0]); // no gain, mono/stereo mapping
    let mut tags = b"OpusTags\x08\0\0\0Papercut".to_vec();
    tags.extend([0; 4]); // no comments

    let mut out = Vec::with_capacity(parts.iter().map(|(b, _)| b.len() + b.len() / 40).sum());
    let mut number = 0;
    write_page(&mut out, &mut number, 2, 0, &[&head]);
    write_page(&mut out, &mut number, 0, 0, &[&tags]);
    let mut granule = 0;
    let last_part = parts.len() - 1;
    for (part, (bytes, sizes)) in parts.into_iter().enumerate() {
        let mut rest = &bytes[..];
        let pages = sizes.len().div_ceil(PAGE);
        for (page, sizes) in sizes.chunks(PAGE).enumerate() {
            if stop.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let packets: Vec<&[u8]> = sizes
                .iter()
                .map(|size| {
                    let (packet, after) = rest.split_at(usize::from(*size));
                    rest = after;
                    packet
                })
                .collect();
            granule += packets.len() as u64 * FRAME_48K;
            let last = part == last_part && page == pages - 1;
            write_page(
                &mut out,
                &mut number,
                if last { 4 } else { 0 },
                if last { end } else { granule },
                &packets,
            );
        }
    }
    Ok(out)
}

/// Appends one Ogg page (RFC 3533) of whole packets. `kind` is its header type: 2 for
/// the first page, 4 for the last.
fn write_page(out: &mut Vec<u8>, number: &mut u32, kind: u8, granule: u64, packets: &[&[u8]]) {
    let at = out.len();
    let mut lacing = Vec::new();
    for packet in packets {
        lacing.resize(lacing.len() + packet.len() / 255, 255);
        lacing.push((packet.len() % 255) as u8);
    }
    out.extend(b"OggS\0");
    out.push(kind);
    out.extend(granule.to_le_bytes());
    out.extend(1u32.to_le_bytes()); // stream serial number
    out.extend(number.to_le_bytes());
    out.extend([0; 4]); // checksum, below
    out.push(lacing.len() as u8);
    out.extend(lacing);
    for packet in packets {
        out.extend_from_slice(packet);
    }
    let checksum = crc(&out[at..]);
    out[at + 22..at + 26].copy_from_slice(&checksum.to_le_bytes());
    *number += 1;
}

/// Ogg's CRC-32: polynomial 0x04C11DB7, not reflected, starting at 0.
fn crc(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let mut value = (i as u32) << 24;
            let mut bit = 0;
            while bit < 8 {
                value = (value << 1) ^ (0x04C1_1DB7 * (value >> 31));
                bit += 1;
            }
            table[i] = value;
            i += 1;
        }
        table
    };
    bytes.iter().fold(0, |crc, byte| {
        (crc << 8) ^ TABLE[((crc >> 24) as u8 ^ byte) as usize]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a WAV of `seconds` of a 440 Hz tone and returns its path.
    fn tone(name: &str, rate: u32, seconds: u32, channels: u16) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("papercut-{}-{name}.wav", std::process::id()));
        let data: Vec<u8> = (0..rate * seconds)
            .flat_map(|i| {
                let t = f64::from(i) / f64::from(rate);
                (((t * 440.0 * std::f64::consts::TAU).sin() * 8000.0) as i16).to_le_bytes()
            })
            .collect();
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0".to_vec();
        wav.extend(channels.to_le_bytes());
        wav.extend(rate.to_le_bytes());
        wav.extend((rate * 2).to_le_bytes());
        wav.extend([2, 0, 16, 0]);
        wav.extend(b"data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(data);
        std::fs::write(&path, wav).unwrap();
        path
    }

    /// Walks an Ogg file, checking every checksum and page number; returns the last
    /// page's granule and the packets.
    fn demux(ogg: &[u8]) -> (u64, Vec<Vec<u8>>) {
        let (mut at, mut page, mut granule, mut packets) = (0, 0u32, 0, vec![Vec::new()]);
        while at < ogg.len() {
            let head = &ogg[at..];
            assert_eq!(&head[..5], b"OggS\0");
            assert_eq!(head[18..22], page.to_le_bytes());
            granule = u64::from_le_bytes(head[6..14].try_into().unwrap());
            let lacing = &head[27..27 + usize::from(head[26])];
            let mut body = 27 + lacing.len();
            for size in lacing {
                let size = usize::from(*size);
                packets.last_mut().unwrap().extend(&head[body..body + size]);
                body += size;
                if size < 255 {
                    packets.push(Vec::new());
                }
            }
            let mut copy = head[..body].to_vec();
            copy[22..26].fill(0);
            assert_eq!(head[22..26], crc(&copy).to_le_bytes());
            (at, page) = (at + body, page + 1);
        }
        packets.pop();
        (granule, packets)
    }

    #[test]
    fn encodes_the_asked_part_of_a_track_as_ogg_opus() {
        assert_eq!(crc(b"123456789"), 0x89A1_897F);
        for rate in [RATE, 22_050] {
            let track = tone(&format!("section-{rate}"), rate, 12, 1);
            let ogg = encode(&track, 2.0, 7.0, &AtomicBool::new(false)).unwrap();
            let (granule, packets) = demux(&ogg);
            assert_eq!(granule - u64::from(PRE_SKIP), 7 * 48_000);
            assert!(packets[0].starts_with(b"OpusHead") && packets[1].starts_with(b"OpusTags"));
            // One more frame than 7 seconds, for what players skip.
            assert_eq!(packets.len(), 2 + 7 * 50 + 1);
            assert!(ogg.len() < 7 * 6_000, "compressed: {}", ogg.len());
            // Past the end: what is left.
            let tail = encode(&track, 11.0, 7.0, &AtomicBool::new(false)).unwrap();
            assert_eq!(demux(&tail).0 - u64::from(PRE_SKIP), 48_000);
            // Not a whole number of frames.
            let odd = encode(&track, 0.0, 1.005, &AtomicBool::new(false)).unwrap();
            assert_eq!(demux(&odd).0 - u64::from(PRE_SKIP), 48_240);
            std::fs::remove_file(track).unwrap();
        }
    }

    #[test]
    fn refuses_other_formats_and_stops_when_told() {
        let stereo = tone("stereo", RATE, 1, 2);
        assert!(encode(&stereo, 0.0, 1.0, &AtomicBool::new(false)).is_err());
        std::fs::write(&stereo, b"RIFFshort").unwrap();
        assert!(encode(&stereo, 0.0, 1.0, &AtomicBool::new(false)).is_err());
        std::fs::remove_file(stereo).unwrap();
        let track = tone("stopped", RATE, 1, 1);
        assert!(encode(&track, 0.0, 1.0, &AtomicBool::new(true)).is_err());
        assert!(encode(&track, 5.0, 1.0, &AtomicBool::new(false)).is_err());
        let part = (vec![0; 3], vec![3]);
        assert!(mux(vec![part], RATE, 960, &AtomicBool::new(true)).is_err());
        // Shorter than its header says.
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&track)
            .unwrap();
        file.set_len(44 + u64::from(RATE)).unwrap();
        assert!(encode(&track, 0.0, 1.0, &AtomicBool::new(false)).is_err());
        std::fs::remove_file(track).unwrap();
    }

    /// Owner check: encodes a real track to listen to.
    /// `PAPERCUT_WAV=… PAPERCUT_OGG=… cargo test manual_section -- --ignored`
    #[test]
    #[ignore]
    fn manual_section() {
        let env = |name| std::env::var(name).unwrap();
        let started = std::time::Instant::now();
        let ogg = encode(
            Path::new(&env("PAPERCUT_WAV")),
            0.0,
            SECONDS,
            &AtomicBool::new(false),
        )
        .unwrap();
        println!("{} bytes in {:?}", ogg.len(), started.elapsed());
        std::fs::write(env("PAPERCUT_OGG"), ogg).unwrap();
    }
}
