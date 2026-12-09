//! Cast v2 wire format: a 4-byte big-endian length, then one protobuf `CastMessage`.
//!
//! The message has seven fields, so it is encoded by hand instead of pulling in a
//! protobuf runtime (see the Stage 1 evidence for why `rust_cast` was rejected):
//!
//! ```text
//! 1 protocol_version  varint   always 0 (CASTV2_1_0)
//! 2 source_id         string   e.g. "sender-0"
//! 3 destination_id    string   "receiver-0" or an app's transportId
//! 4 namespace         string   e.g. "urn:x-cast:com.google.cast.media"
//! 5 payload_type      varint   0 = UTF-8 JSON, 1 = binary
//! 6 payload_utf8      string   the JSON body
//! 7 payload_binary    bytes    only used by device authentication, ignored here
//! ```
//!
//! Every length read from the network is bounded by `MAX_FRAME` before allocating.
use std::io;

/// The Cast transport's message size limit; larger frames are a protocol violation.
pub const MAX_FRAME: usize = 64 * 1024;

/// One decoded Cast message. Binary payloads are dropped: Papercut never uses them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastMessage {
    pub source: String,
    pub destination: String,
    pub namespace: String,
    pub payload: String,
}

/// Encodes `message` as a complete frame (length prefix included), ready to write.
///
/// Example: a CONNECT from `sender-0` to `receiver-0` on the connection namespace
/// encodes to about 90 bytes. Fails if the encoded message exceeds `MAX_FRAME`.
pub fn encode(message: &CastMessage) -> io::Result<Vec<u8>> {
    let mut body = Vec::with_capacity(64 + message.payload.len());
    varint_field(&mut body, 1, 0);
    bytes_field(&mut body, 2, message.source.as_bytes());
    bytes_field(&mut body, 3, message.destination.as_bytes());
    bytes_field(&mut body, 4, message.namespace.as_bytes());
    varint_field(&mut body, 5, 0);
    bytes_field(&mut body, 6, message.payload.as_bytes());
    if body.len() > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Cast message too large",
        ));
    }
    let mut frame = (body.len() as u32).to_be_bytes().to_vec();
    frame.extend_from_slice(&body);
    Ok(frame)
}

/// Pops one complete frame off the front of `buffer`, if one has fully arrived.
///
/// TLS reads arrive in arbitrary pieces, so the reader appends to `buffer` and calls
/// this until it returns `Ok(None)`. A frame over `MAX_FRAME` or one that does not
/// decode is an error: the connection is then out of sync and must be closed.
pub fn take_frame(buffer: &mut Vec<u8>) -> io::Result<Option<CastMessage>> {
    if buffer.len() < 4 {
        return Ok(None);
    }
    let length = u32::from_be_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]) as usize;
    if length > MAX_FRAME {
        return Err(invalid("Cast frame too large"));
    }
    if buffer.len() < 4 + length {
        return Ok(None);
    }
    let message = decode(&buffer[4..4 + length])?;
    buffer.drain(..4 + length);
    Ok(Some(message))
}

/// Decodes one protobuf `CastMessage` body, skipping unknown fields as protobuf
/// requires. Missing required strings decode as empty and are rejected by callers.
fn decode(mut body: &[u8]) -> io::Result<CastMessage> {
    let mut message = CastMessage {
        source: String::new(),
        destination: String::new(),
        namespace: String::new(),
        payload: String::new(),
    };
    while !body.is_empty() {
        let key = read_varint(&mut body)?;
        let (field, wire) = (key >> 3, key & 7);
        match wire {
            0 => {
                read_varint(&mut body)?;
            }
            2 => {
                // Compare as u64: `as usize` first would truncate on 32-bit targets.
                let length = read_varint(&mut body)?;
                if length > body.len() as u64 {
                    return Err(invalid("truncated Cast field"));
                }
                let (value, rest) = body.split_at(length as usize);
                body = rest;
                let text = || {
                    String::from_utf8(value.to_vec())
                        .map_err(|_| invalid("Cast field is not UTF-8"))
                };
                match field {
                    2 => message.source = text()?,
                    3 => message.destination = text()?,
                    4 => message.namespace = text()?,
                    6 => message.payload = text()?,
                    _ => {}
                }
            }
            1 if body.len() >= 8 => body = &body[8..],
            5 if body.len() >= 4 => body = &body[4..],
            _ => return Err(invalid("unsupported Cast wire type")),
        }
    }
    Ok(message)
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

fn write_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// Reads a base-128 varint, rejecting encodings longer than 10 bytes and a tenth
/// byte above 1, both of which would overflow u64 (the shift would drop bits).
fn read_varint(input: &mut &[u8]) -> io::Result<u64> {
    let mut value = 0u64;
    for shift in (0..70).step_by(7) {
        let (&byte, rest) = input
            .split_first()
            .ok_or_else(|| invalid("truncated varint"))?;
        *input = rest;
        if shift == 63 && byte > 1 {
            return Err(invalid("varint overflows u64"));
        }
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(invalid("varint too long"))
}

fn varint_field(out: &mut Vec<u8>, field: u64, value: u64) {
    write_varint(out, field << 3);
    write_varint(out, value);
}

fn bytes_field(out: &mut Vec<u8>, field: u64, value: &[u8]) {
    write_varint(out, (field << 3) | 2);
    write_varint(out, value.len() as u64);
    out.extend_from_slice(value);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(payload: &str) -> CastMessage {
        CastMessage {
            source: "sender-0".into(),
            destination: "receiver-0".into(),
            namespace: "urn:x-cast:com.google.cast.tp.connection".into(),
            payload: payload.into(),
        }
    }

    #[test]
    fn frames_round_trip_across_split_reads() {
        let first = encode(&message(r#"{"type":"CONNECT"}"#)).unwrap();
        let second = encode(&message(&"é".repeat(300))).unwrap();
        let stream = [first.clone(), second].concat();
        let mut buffer = Vec::new();
        let mut decoded = Vec::new();
        for byte in stream {
            buffer.push(byte);
            while let Some(frame) = take_frame(&mut buffer).unwrap() {
                decoded.push(frame);
            }
        }
        assert_eq!(
            decoded,
            vec![message(r#"{"type":"CONNECT"}"#), message(&"é".repeat(300))]
        );
        assert!(buffer.is_empty());
        // Matches the protobuf layout other Cast clients produce for the same message.
        assert_eq!(&first[4..7], &[0x08, 0x00, 0x12]);
    }

    #[test]
    fn hostile_frames_fail_closed() {
        let mut oversized = ((MAX_FRAME + 1) as u32).to_be_bytes().to_vec();
        assert!(take_frame(&mut oversized).is_err());
        assert!(encode(&message(&"x".repeat(MAX_FRAME))).is_err());
        for body in [
            &[0x12, 0x05, b'a'][..], // length past the end
            &[0x12, 0x01, 0xff],     // not UTF-8
            &[
                0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01,
            ], // varint too long
            &[
                0x32, 0x81, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x02, b'a',
            ], // length 2^64 + 1 would wrap to 1 and swallow the 'a'
            &[0x0b],                 // wire type 3 (groups) unsupported
        ] {
            let mut frame = (body.len() as u32).to_be_bytes().to_vec();
            frame.extend_from_slice(body);
            assert!(take_frame(&mut frame).is_err(), "{body:?}");
        }
    }

    #[test]
    fn unknown_fields_and_binary_payloads_are_skipped() {
        let mut body = Vec::new();
        bytes_field(&mut body, 4, b"ns");
        varint_field(&mut body, 9, 300);
        bytes_field(&mut body, 7, &[0, 1, 2]);
        body.extend_from_slice(&[(10 << 3) | 1, 1, 2, 3, 4, 5, 6, 7, 8]);
        let decoded = decode(&body).unwrap();
        assert_eq!(decoded.namespace, "ns");
        assert!(decoded.payload.is_empty());
    }
}
