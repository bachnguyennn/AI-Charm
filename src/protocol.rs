//! What Tick and the backend say to each other. See `docs/PROTOCOL.md`. The firmware
//! moves the bytes; here they are only written and checked.

use crate::face::Expression;
use crate::voice::{MAX_SAMPLES, SAMPLE_RATE};
use core::fmt::Write;
use core::time::Duration;
use heapless::String;

pub const WAV_HEADER: usize = 44;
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

/// The only WAV header that is sent and accepted: 16-bit mono sound at 16 kHz.
pub fn wav_header(samples: usize) -> [u8; WAV_HEADER] {
    let bytes = samples as u32 * 2;
    let mut header = [0; WAV_HEADER];
    let parts: [&[u8]; 13] = [
        b"RIFF",
        &(bytes + 36).to_le_bytes(),
        b"WAVE",
        b"fmt ",
        &16u32.to_le_bytes(),
        &1u16.to_le_bytes(), // plain samples
        &1u16.to_le_bytes(), // one channel
        &SAMPLE_RATE.to_le_bytes(),
        &(SAMPLE_RATE * 2).to_le_bytes(),
        &2u16.to_le_bytes(),
        &16u16.to_le_bytes(),
        b"data",
        &bytes.to_le_bytes(),
    ];
    let mut at = 0;
    for part in parts {
        header[at..at + part.len()].copy_from_slice(part);
        at += part.len();
    }
    header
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
    pub samples: usize,
    pub action: Action,
    /// Only changes the face.
    pub mood: Expression,
    pub expires_in: Duration,
    /// Made up by the test backend, not an answer.
    pub is_mock: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TurnError {
    /// There is no checked connection to the backend.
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

type Headers<'h, 'b> = &'h [httparse::Header<'b>];

/// Reads the start of a response. `None` means that more bytes are needed. Otherwise
/// returns the length of the headers, the length of the body, and the headers.
fn read_head<'h, 'b>(
    head: &'b [u8],
    headers: &'h mut [httparse::Header<'b>],
) -> Result<Option<(usize, usize, Headers<'h, 'b>)>, TurnError> {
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
    let headers = &*response.headers;
    if headers
        .iter()
        .any(|header| header.name.eq_ignore_ascii_case("Transfer-Encoding"))
    {
        return Err(TurnError::Invalid);
    }
    let body = number(only(headers, "Content-Length")?)? as usize;
    Ok(Some((length, body, headers)))
}

/// Reads the start of a health response, which is good if there is no error. Its body
/// adds nothing: the certificate proves the backend, and 200 that it accepts Tick.
pub fn read_health(head: &[u8]) -> Result<Option<()>, TurnError> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    Ok(read_head(head, &mut headers)?.map(|_| ()))
}

/// Reads the start of a voice response, and checks that it belongs to `id`. `None`
/// means that more bytes are needed. Also returns where the WAV file begins.
pub fn read_reply(head: &[u8], id: &str) -> Result<Option<(usize, Reply)>, TurnError> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let Some((length, body, headers)) = read_head(head, &mut headers)? else {
        return Ok(None);
    };
    let sound = body.checked_sub(WAV_HEADER).ok_or(TurnError::Invalid)?;
    if only(headers, "X-Request-ID")? != id
        || only(headers, "Content-Type")? != "audio/wav"
        || !sound.is_multiple_of(2)
        || sound / 2 > MAX_SAMPLES
    {
        return Err(TurnError::Invalid);
    }
    let reply = Reply {
        samples: sound / 2,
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
    const GOOD: &str = "HTTP/1.1 200 OK\r\ncontent-type: audio/wav\r\ncontent-length: 104\r\n\
        x-request-id: 00000001000000020000000300000004\r\nx-action: show_qr\r\n\
        x-emotion: happy\r\nx-expires-in: 30\r\nx-reply-source: mock\r\n\r\n";

    #[test]
    fn request_id_has_every_digit() {
        assert_eq!(request_id([1, 2, 3, 4]), ID);
        assert_eq!(request_id([u32::MAX; 4]).len(), 32);
    }

    #[test]
    fn wav_header_has_the_standard_layout() {
        let header = wav_header(3);
        assert_eq!(&header[..4], b"RIFF");
        assert_eq!(header[4..8], 42u32.to_le_bytes());
        assert_eq!(&header[8..16], b"WAVEfmt ");
        assert_eq!(header[20..24], [1, 0, 1, 0]);
        assert_eq!(header[24..28], 16_000u32.to_le_bytes());
        assert_eq!(header[28..32], 32_000u32.to_le_bytes());
        assert_eq!(header[32..36], [2, 0, 16, 0]);
        assert_eq!(&header[36..40], b"data");
        assert_eq!(header[40..], 6u32.to_le_bytes());
    }

    #[test]
    fn a_good_reply_is_understood() {
        let (start, reply) = read_reply(GOOD.as_bytes(), ID).unwrap().unwrap();
        assert_eq!(start, GOOD.len());
        assert_eq!(
            reply,
            Reply {
                samples: 30,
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
            ("audio/wav", "audio/mpeg"),
            ("content-length: 104", "content-length: 105"), // half a sample
            ("content-length: 104", "content-length: 43"),
            ("content-length: 104", "content-length: 480046"),
            ("content-length: 104", "content-length: +104"),
            (
                "content-length: 104",
                "content-length: 99999999999999999999",
            ),
            ("content-length: 104\r\n", ""),
            (
                "content-length: 104",
                "content-length: 104\r\ncontent-length: 104",
            ),
            (
                "content-length: 104",
                "content-length: 104\r\ntransfer-encoding: chunked",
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
}
