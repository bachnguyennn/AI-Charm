//! What Tick and the backend say to each other. See `docs/PROTOCOL.md`. The firmware
//! moves the bytes; here they are only written and checked.

use crate::face::Expression;
use crate::voice::MAX_SAMPLES;
use core::fmt::Write;
use core::time::Duration;
use heapless::{String, Vec};

/// The start of a response with its headers must fit in this many bytes.
pub const MAX_HEAD: usize = 1024;
const MAX_HEADERS: usize = 24;

/// A random name for one turn, as 32 hexadecimal digits.
pub type RequestId = String<32>;

pub fn request_id(random: [u32; 4]) -> RequestId {
    let mut id = RequestId::new();
    for word in random {
        let _ = write!(id, "{word:08x}"); // always fits
    }
    id
}

/// Some sound as one chunk of a request that is sent while somebody speaks. Without any
/// sound it is the last chunk.
pub fn chunk(samples: &[i16]) -> Vec<u8, { PIECE * 2 + 8 }> {
    let mut chunk = Vec::new();
    let _ = write!(chunk, "{:x}\r\n", samples.len() * 2);
    for sample in samples {
        let _ = chunk.extend_from_slice(&sample.to_le_bytes());
    }
    let _ = chunk.extend_from_slice(b"\r\n");
    chunk
}

/// What Tick may do after a reply. The backend can name more actions than this board
/// can do yet, and those do nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    None,
    ShowQr,
    Sleep,
}

/// A checked reply, without its sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reply {
    pub action: Action,
    /// Only changes the face.
    pub mood: Expression,
    pub expires_in: Duration,
    /// Made up by the test backend, not an answer.
    pub is_mock: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TurnError {
    /// The backend is not ready. Once a turn has ended it means that there is no Wi-Fi.
    Offline,
    /// The connection failed or was not trusted.
    Connection,
    TimedOut,
    /// The person did not want to wait.
    Cancelled,
    /// The credential is wrong.
    Unauthorized,
    /// Another error status.
    Refused(u16),
    /// The response does not follow the protocol.
    Invalid,
}

impl TurnError {
    /// The cloud answers like this for a server that is switched off.
    pub fn is_switched_off(self) -> bool {
        matches!(self, Self::Refused(404 | 502 | 504))
    }

    /// The line below a large "NO".
    pub fn missing(self) -> [u8; 12] {
        *match self {
            Self::Offline => b"WIFI        ",
            Self::Connection => b"SERVER      ",
            error if error.is_switched_off() => b"SERVER      ",
            _ => b"ANSWER      ",
        }
    }
}

type Headers<'h, 'b> = &'h [httparse::Header<'b>];

/// Reads the start of a response. `None` means that more bytes are needed. Otherwise
/// returns the length of the headers, and the headers.
fn read_head<'h, 'b>(
    head: &'b [u8],
    headers: &'h mut [httparse::Header<'b>],
) -> Result<Option<(usize, Headers<'h, 'b>)>, TurnError> {
    let mut response = httparse::Response::new(headers);
    let length = match response.parse(head) {
        Ok(httparse::Status::Complete(length)) => length,
        Ok(httparse::Status::Partial) if head.len() < MAX_HEAD => return Ok(None),
        _ => return Err(TurnError::Invalid),
    };
    let status = response.code.ok_or(TurnError::Invalid)?;
    match status {
        200 => {}
        401 => return Err(TurnError::Unauthorized),
        status => return Err(TurnError::Refused(status)),
    }
    Ok(Some((length, &*response.headers)))
}

/// Reads the start of a health response, which is good if there is no error. Its body
/// adds nothing: the certificate proves the backend, and 200 that it accepts Tick.
pub fn read_health(head: &[u8]) -> Result<Option<()>, TurnError> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    Ok(read_head(head, &mut headers)?.map(|_| ()))
}

/// Reads the start of a voice response, and checks that it belongs to `id`. `None`
/// means that more bytes are needed. Also returns where the sentences begin.
pub fn read_reply(head: &[u8], id: &str) -> Result<Option<(usize, Reply)>, TurnError> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let Some((length, headers)) = read_head(head, &mut headers)? else {
        return Ok(None);
    };
    // Nobody knows the length of the sound yet, so there can be no Content-Length.
    if only(headers, "X-Request-ID")? != id
        || only(headers, "Content-Type")? != "application/vnd.bmo.sentences"
        || !only(headers, "Transfer-Encoding")?.eq_ignore_ascii_case("chunked")
        || headers
            .iter()
            .any(|header| header.name.eq_ignore_ascii_case("Content-Length"))
    {
        return Err(TurnError::Invalid);
    }
    let reply = Reply {
        action: match only(headers, "X-Action")? {
            "show_qr" => Action::ShowQr,
            "sleep" => Action::Sleep,
            "none" | "return_idle" | "tell_time" | "dance" | "wake" => Action::None,
            _ => return Err(TurnError::Invalid),
        },
        mood: match only(headers, "X-Emotion")? {
            "neutral" => Expression::Idle,
            "happy" => Expression::Happy,
            "curious" => Expression::Curious,
            "worried" => Expression::Confused,
            _ => return Err(TurnError::Invalid),
        },
        expires_in: match number(only(headers, "X-Expires-In")?)? {
            seconds @ 1..=60 => Duration::from_secs(u64::from(seconds)),
            _ => return Err(TurnError::Invalid),
        },
        is_mock: match only(headers, "X-Reply-Source")? {
            "mock" => true,
            "ai" => false,
            _ => return Err(TurnError::Invalid),
        },
    };
    Ok(Some((length, reply)))
}

/// Samples that travel together between the two cores.
pub const PIECE: usize = 512;

#[derive(Debug, PartialEq)]
#[allow(clippy::large_enum_variant)] // there is no heap here
pub enum Part {
    /// Some of the sound. A sentence may be played once its last piece is here.
    Sound {
        samples: Vec<i16, PIECE>,
        ends_sentence: bool,
    },
    /// The reply is complete. Without this it was cut short.
    End,
}

/// Takes the body of a reply apart while it arrives: for each sentence the number of
/// samples in four bytes, then the samples. Zero samples mean the end.
#[derive(Default)]
pub struct ReplyReader {
    chunks: Chunks,
    count: Vec<u8, 4>,
    /// Samples that this sentence still needs.
    left: usize,
    total: usize,
    first_half: Option<u8>,
    piece: Vec<i16, PIECE>,
    /// The zero was there, but the body must also end here.
    has_end: bool,
}

impl ReplyReader {
    /// Call it until it returns `None`, then again with more bytes.
    pub fn next(&mut self, bytes: &mut &[u8]) -> Result<Option<Part>, TurnError> {
        while let Some(byte) = self.chunks.next(bytes)? {
            if self.has_end {
                return Err(TurnError::Invalid);
            }
            if self.left == 0 {
                let _ = self.count.push(byte); // there is space
                let Ok(count) = self.count.as_slice().try_into() else {
                    continue;
                };
                self.count.clear();
                self.left = u32::from_le_bytes(count) as usize;
                self.has_end = self.left == 0;
                self.total = self.total.saturating_add(self.left);
                if self.total > MAX_SAMPLES {
                    return Err(TurnError::Invalid);
                }
            } else if let Some(first) = self.first_half.take() {
                let _ = self.piece.push(i16::from_le_bytes([first, byte])); // never full
                self.left -= 1;
                if self.left == 0 || self.piece.is_full() {
                    return Ok(Some(Part::Sound {
                        samples: core::mem::take(&mut self.piece),
                        ends_sentence: self.left == 0,
                    }));
                }
            } else {
                self.first_half = Some(byte);
            }
        }
        match (self.chunks.state == Chunk::Over, self.has_end) {
            (true, true) => Ok(Some(Part::End)),
            (true, false) => Err(TurnError::Invalid),
            (false, _) => Ok(None),
        }
    }
}

/// Removes what HTTP adds to a body without a known length.
#[derive(Default)]
struct Chunks {
    state: Chunk,
    /// Bytes that this chunk still has.
    left: usize,
}

#[derive(Default, PartialEq)]
enum Chunk {
    #[default]
    FirstDigit,
    Digits,
    LineFeed,
    Data,
    DataReturn,
    DataLineFeed,
    /// After the empty chunk at the end.
    LastReturn,
    LastLineFeed,
    Over,
}

impl Chunks {
    fn next(&mut self, bytes: &mut &[u8]) -> Result<Option<u8>, TurnError> {
        while self.state != Chunk::Over
            && let Some((&byte, rest)) = bytes.split_first()
        {
            *bytes = rest;
            self.state = match (&self.state, byte) {
                (Chunk::Digits, b'\r') => Chunk::LineFeed,
                (Chunk::FirstDigit | Chunk::Digits, _) => {
                    let digit = char::from(byte).to_digit(16).ok_or(TurnError::Invalid)?;
                    self.left = self.left * 16 + digit as usize;
                    if self.left > 2 * MAX_SAMPLES + 1024 {
                        return Err(TurnError::Invalid);
                    }
                    Chunk::Digits
                }
                (Chunk::LineFeed, b'\n') if self.left > 0 => Chunk::Data,
                (Chunk::LineFeed, b'\n') => Chunk::LastReturn,
                (Chunk::LastReturn, b'\r') => Chunk::LastLineFeed,
                (Chunk::LastLineFeed, b'\n') => Chunk::Over,
                (Chunk::Data, _) => {
                    self.left -= 1;
                    if self.left == 0 {
                        self.state = Chunk::DataReturn;
                    }
                    return Ok(Some(byte));
                }
                (Chunk::DataReturn, b'\r') => Chunk::DataLineFeed,
                (Chunk::DataLineFeed, b'\n') => Chunk::FirstDigit,
                _ => return Err(TurnError::Invalid),
            };
        }
        Ok(None)
    }
}

/// The value of a header that must be there exactly once.
fn only<'b>(headers: &[httparse::Header<'b>], name: &str) -> Result<&'b str, TurnError> {
    let mut found = headers
        .iter()
        .filter(|header| header.name.eq_ignore_ascii_case(name));
    match (found.next(), found.next()) {
        (Some(header), None) => core::str::from_utf8(header.value).map_err(|_| TurnError::Invalid),
        _ => Err(TurnError::Invalid),
    }
}

/// Only digits, because `parse` would also take a plus sign.
fn number(text: &str) -> Result<u32, TurnError> {
    if !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(TurnError::Invalid);
    }
    text.parse().map_err(|_| TurnError::Invalid)
}

/// Seconds since 1970 for a date and time in UTC.
pub fn unix_time(date: [i32; 3], time: [i32; 3]) -> i64 {
    let [year, month, day] = date.map(i64::from);
    let [hour, minute, second] = time.map(i64::from);
    // Years that begin in March have the leap day at the end.
    let (year, month) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let days = year * 365 + year.div_euclid(4) - year.div_euclid(100)
        + year.div_euclid(400)
        + (month * 153 + 2) / 5
        + day
        - 719_469;
    ((days * 24 + hour) * 60 + minute) * 60 + second
}

pub const TIME_PACKET: usize = 48;

/// Asks a time server. `nonce` comes back in the answer, so that nobody who cannot see
/// the question can answer it.
pub fn time_question(nonce: [u8; 8]) -> [u8; TIME_PACKET] {
    let mut packet = [0; TIME_PACKET];
    packet[0] = 0x23; // version 4, from a client
    packet[40..].copy_from_slice(&nonce);
    packet
}

/// Seconds since 1970, if the answer is good.
pub fn time_answer(packet: &[u8], nonce: [u8; 8]) -> Option<i64> {
    let is_good = packet.len() >= TIME_PACKET
        && packet[0] & 0x07 == 4 // from a server
        && packet[0] >> 6 != 3 // its clock is set
        && (1..16).contains(&packet[1])
        && packet[24..32] == nonce;
    if !is_good {
        return None;
    }
    let seconds = u32::from_be_bytes(packet[40..44].try_into().ok()?);
    // Counted from 1900. The number starts again at 0 in 2036.
    let round = if seconds < 1 << 31 { 1 << 32 } else { 0 };
    Some(i64::from(seconds) + round - 2_208_988_800)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    #[test]
    fn dates_become_unix_time() {
        assert_eq!(unix_time([1970, 1, 1], [0, 0, 0]), 0);
        assert_eq!(unix_time([2000, 2, 29], [12, 0, 0]), 951_825_600);
        assert_eq!(unix_time([2026, 12, 31], [23, 59, 59]), 1_798_761_599);
        assert_eq!(unix_time([2027, 1, 1], [0, 0, 0]), 1_798_761_600);
        assert_eq!(unix_time([2100, 3, 1], [0, 0, 0]), 4_107_542_400);
    }

    #[test]
    fn only_a_matching_time_answer_counts() {
        let nonce = [1, 2, 3, 4, 5, 6, 7, 8];
        assert_eq!(time_question(nonce)[40..], nonce);
        let mut packet = [0; TIME_PACKET];
        (packet[0], packet[1]) = (0x24, 2);
        packet[24..32].copy_from_slice(&nonce);
        packet[40..44].copy_from_slice(&(2_208_988_800u32 + 1_798_761_600).to_be_bytes());
        assert_eq!(time_answer(&packet, nonce), Some(1_798_761_600));
        assert_eq!(time_answer(&packet, [0; 8]), None);
        assert_eq!(time_answer(&packet[..47], nonce), None);
        for (at, value) in [(0, 0x23), (0, 0xE4), (1, 0), (1, 16)] {
            let mut wrong = packet;
            wrong[at] = value;
            assert_eq!(time_answer(&wrong, nonce), None);
        }
        // After February 2036.
        packet[40..44].copy_from_slice(&100u32.to_be_bytes());
        assert_eq!(
            time_answer(&packet, nonce),
            Some((1 << 32) + 100 - 2_208_988_800)
        );
    }

    const ID: &str = "00000001000000020000000300000004";
    const GOOD: &str = "HTTP/1.1 200 OK\r\ncontent-type: application/vnd.bmo.sentences\r\n\
        transfer-encoding: chunked\r\n\
        x-request-id: 00000001000000020000000300000004\r\nx-action: show_qr\r\n\
        x-emotion: happy\r\nx-expires-in: 30\r\nx-reply-source: mock\r\n\r\n";

    #[test]
    fn request_id_has_every_digit() {
        assert_eq!(request_id([1, 2, 3, 4]), ID);
        assert_eq!(request_id([u32::MAX; 4]).len(), 32);
    }

    #[test]
    fn sound_is_sent_in_chunks_that_the_reader_understands() {
        assert_eq!(chunk(&[1, -2]), b"4\r\n\x01\x00\xfe\xff\r\n");
        assert_eq!(chunk(&[]), b"0\r\n\r\n");
        let whole = chunk(&[7; PIECE]);
        assert!(whole.starts_with(b"400\r\n") && whole.ends_with(b"\r\n"));
        assert_eq!(whole.len(), 5 + PIECE * 2 + 2);
    }

    #[test]
    fn a_good_reply_is_understood() {
        let (start, reply) = read_reply(GOOD.as_bytes(), ID).unwrap().unwrap();
        assert_eq!(start, GOOD.len());
        assert_eq!(
            reply,
            Reply {
                action: Action::ShowQr,
                mood: Expression::Happy,
                expires_in: Duration::from_secs(30),
                is_mock: true,
            }
        );
        // The sound after the headers does not matter here.
        let more = [GOOD.as_bytes(), &[0xFF; 50]].concat();
        assert_eq!(read_reply(&more, ID), Ok(Some((start, reply))));
    }

    #[test]
    fn every_shorter_start_needs_more_bytes() {
        for length in 0..GOOD.len() {
            assert_eq!(read_reply(&GOOD.as_bytes()[..length], ID), Ok(None));
        }
    }

    #[test]
    fn a_reply_that_breaks_the_protocol_is_refused() {
        for (old, new) in [
            ("00000004\r\n", "00000005\r\n"),
            ("application/vnd.bmo.sentences", "audio/wav"),
            ("transfer-encoding: chunked\r\n", ""),
            ("chunked", "gzip"),
            ("chunked", "chunked\r\ntransfer-encoding: chunked"),
            ("chunked", "chunked\r\ncontent-length: 104"),
            (
                "chunked",
                "chunked\r\ncontent-length: 104\r\ncontent-length: 104",
            ),
            ("show_qr", "format_disk"),
            ("happy", "angry"),
            ("x-expires-in: 30", "x-expires-in: 0"),
            ("x-expires-in: 30", "x-expires-in: 61"),
            ("mock", "human"),
            ("x-action: show_qr", "x-action: none\r\nx-action: show_qr"),
        ] {
            let head = GOOD.replace(old, new);
            assert_ne!(head, GOOD);
            assert_eq!(
                read_reply(head.as_bytes(), ID),
                Err(TurnError::Invalid),
                "{new}"
            );
        }
        assert_eq!(read_reply(&[b'x'; 50], ID), Err(TurnError::Invalid));
        let endless = format!("HTTP/1.1 200 OK\r\nx: {}", "a".repeat(MAX_HEAD));
        assert_eq!(read_reply(endless.as_bytes(), ID), Err(TurnError::Invalid));
    }

    #[test]
    fn errors_need_no_other_headers() {
        let status = |code: &str| format!("HTTP/1.1 {code} X\r\n\r\n");
        let read = |code: &str| read_reply(status(code).as_bytes(), ID);
        assert_eq!(read("401"), Err(TurnError::Unauthorized));
        assert_eq!(read("429"), Err(TurnError::Refused(429)));
        let missing = |error: TurnError| error.missing().trim_ascii().to_vec();
        assert_eq!(missing(read("502").unwrap_err()), b"SERVER");
        assert_eq!(missing(read("503").unwrap_err()), b"ANSWER");
        assert_eq!(missing(TurnError::Connection), b"SERVER");
        assert_eq!(missing(TurnError::Offline), b"WIFI");
        assert_eq!(read("302"), Err(TurnError::Refused(302)));
        assert_eq!(
            read_health(status("503").as_bytes()),
            Err(TurnError::Refused(503))
        );
        assert_eq!(
            read_health(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n"),
            Ok(Some(()))
        );
    }

    #[test]
    fn unfinished_actions_do_nothing() {
        for action in ["none", "return_idle", "tell_time", "dance", "wake"] {
            let head = GOOD.replace("show_qr", action);
            let (_, reply) = read_reply(head.as_bytes(), ID).unwrap().unwrap();
            assert_eq!(reply.action, Action::None);
        }
    }

    /// A body with these sentences, in HTTP chunks of `size` bytes.
    fn body(sentences: &[usize], is_complete: bool, size: usize) -> Vec<u8> {
        let mut plain = Vec::new();
        let mut value = 0i16;
        for count in sentences {
            plain.extend((*count as u32).to_le_bytes());
            for _ in 0..*count {
                value = value.wrapping_add(257);
                plain.extend(value.to_le_bytes());
            }
        }
        if is_complete {
            plain.extend([0; 4]);
        }
        let mut body = Vec::new();
        for chunk in plain.chunks(size) {
            body.extend(format!("{:x}\r\n", chunk.len()).bytes());
            body.extend(chunk);
            body.extend(b"\r\n");
        }
        body.extend(b"0\r\n\r\n");
        body
    }

    /// The sentences, read `step` bytes at a time, and whether the end was there.
    fn read_body(body: &[u8], step: usize) -> Result<(Vec<Vec<i16>>, bool), TurnError> {
        let mut reader = ReplyReader::default();
        let (mut sentences, mut sentence) = (Vec::new(), Vec::new());
        for mut bytes in body.chunks(step) {
            while let Some(part) = reader.next(&mut bytes)? {
                match part {
                    Part::Sound {
                        samples,
                        ends_sentence,
                    } => {
                        sentence.extend(samples);
                        if ends_sentence {
                            sentences.push(core::mem::take(&mut sentence));
                        }
                    }
                    Part::End => return Ok((sentences, true)),
                }
            }
        }
        Ok((sentences, false))
    }

    #[test]
    fn sentences_are_read_however_the_network_cuts_them() {
        let lengths = [1, 511, 512, 1_500];
        for size in [1, 3, 1_000, 100_000] {
            let body = body(&lengths, true, size);
            for step in [1, 7, 1_024, 1_000_000] {
                let (sentences, is_complete) = read_body(&body, step).unwrap();
                let found: Vec<_> = sentences.iter().map(|sentence| sentence.len()).collect();
                assert!(is_complete && found == lengths, "{size} {step}");
                let sound = sentences.concat();
                assert!(
                    sound
                        .windows(2)
                        .all(|two| two[1] == two[0].wrapping_add(257))
                );
            }
        }
        assert_eq!(read_body(&body(&[], true, 9), 5), Ok((vec![], true)));
    }

    #[test]
    fn a_body_that_breaks_the_protocol_is_refused() {
        // The server stopped in the middle, or in an orderly way without the end.
        assert_eq!(
            read_body(&body(&[9], false, 50), 8),
            Err(TurnError::Invalid)
        );
        assert_eq!(
            read_body(&body(&[9], true, 50)[..20], 8),
            Ok((vec![], false))
        );
        // Only the last byte makes it complete, and nothing may follow the zero.
        let whole = body(&[9], true, 50);
        for cut in 1..whole.len() {
            assert!(!read_body(&whole[..cut], 8).is_ok_and(|(_, is_complete)| is_complete));
        }
        let extra = b"5\r\n\0\0\0\0\0\r\n0\r\n\r\n";
        assert_eq!(read_body(extra, 8), Err(TurnError::Invalid));
        let most = body(&[MAX_SAMPLES - 1, 1], true, 60_000);
        assert!(read_body(&most, 4_096).unwrap().1);
        let more = body(&[MAX_SAMPLES, 1], true, 60_000);
        assert_eq!(read_body(&more, 4_096), Err(TurnError::Invalid));
        for body in [
            "\r\n",
            "4;x=1\r\n",
            "-4\r\n",
            "4\n",
            "4\r\n\0\0\0\x01zz",
            "ffffffffffffffffff\r\n",
        ] {
            assert_eq!(read_body(body.as_bytes(), 3), Err(TurnError::Invalid));
        }
    }
}
