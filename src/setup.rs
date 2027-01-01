//! The page on which a phone gives Tick its Wi-Fi networks, and the bytes in which they
//! are saved. The firmware moves the bytes; here they are only written and checked.

use core::fmt::Write;
use heapless::{String, Vec};

pub const MAX_NETWORKS: usize = 4;
pub const RECORD_BYTES: usize = 512;
/// A request for the page must fit in this many bytes.
pub const MAX_REQUEST: usize = 2048;
const MAGIC: &[u8; 4] = b"TIK1";

/// Letters and digits that are hard to mix up. There are 32, so that every random
/// number gives each of them equally often.
const ALPHABET: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
/// 80 random bits.
pub type Secret = String<16>;

pub fn secret(random: [u8; 16]) -> Secret {
    random
        .iter()
        .map(|byte| ALPHABET[usize::from(byte % 32)] as char)
        .collect()
}

#[derive(Clone, PartialEq)]
pub struct Network {
    pub name: String<32>,
    pub password: String<63>,
}

/// Everything that Tick remembers while it is off.
#[derive(Clone, Default, PartialEq)]
pub struct Settings {
    /// The newest is last.
    pub networks: Vec<Network, MAX_NETWORKS>,
    /// Where the backend is, if its name cannot be looked up. Used at home, where the
    /// backend is a computer. The certificate is checked in any case.
    pub server: String<15>,
}

impl Settings {
    /// Adds a network, or replaces the password of a known one. The oldest makes room.
    pub fn remember(&mut self, network: Network) {
        self.networks.retain(|known| known.name != network.name);
        if self.networks.is_full() {
            self.networks.remove(0);
        }
        let _ = self.networks.push(network); // there is room now
    }

    /// `number` grows with every save, so that the newest of two copies is known.
    pub fn encode(&self, number: u32) -> [u8; RECORD_BYTES] {
        let mut record = Vec::<u8, RECORD_BYTES>::new();
        let mut add = |bytes: &[u8]| record.extend_from_slice(bytes).unwrap(); // 408 at most
        add(MAGIC);
        add(&number.to_le_bytes());
        add(&[self.networks.len() as u8]);
        let texts = self
            .networks
            .iter()
            .flat_map(|network| [network.name.as_str(), network.password.as_str()]);
        for text in texts.chain([self.server.as_str()]) {
            add(&[text.len() as u8]);
            add(text.as_bytes());
        }
        let sum = checksum(&record);
        record.extend_from_slice(&sum.to_le_bytes()).unwrap();
        record.resize(RECORD_BYTES, 0xFF).unwrap();
        record.into_array().unwrap_or([0; RECORD_BYTES])
    }

    /// `None` if the record is empty or damaged.
    pub fn decode(record: &[u8; RECORD_BYTES]) -> Option<(u32, Self)> {
        let mut rest = record.strip_prefix(MAGIC)?;
        let number = u32::from_le_bytes(take(&mut rest, 4)?.try_into().ok()?);
        let count = take(&mut rest, 1)?[0];
        let mut settings = Self::default();
        for _ in 0..count {
            let network = Network {
                name: text(&mut rest)?,
                password: text(&mut rest)?,
            };
            settings.networks.push(network).ok()?;
        }
        settings.server = text(&mut rest)?;
        let used = &record[..record.len() - rest.len()];
        let sum = u32::from_le_bytes(take(&mut rest, 4)?.try_into().ok()?);
        (sum == checksum(used)).then_some((number, settings))
    }
}

fn take<'a>(rest: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
    let (taken, left) = rest.split_at_checked(count)?;
    *rest = left;
    Some(taken)
}

fn text<const N: usize>(rest: &mut &[u8]) -> Option<String<N>> {
    let length = take(rest, 1)?[0];
    let bytes = take(rest, usize::from(length))?;
    core::str::from_utf8(bytes).ok()?.try_into().ok()
}

/// CRC-32. It finds damage, not attacks.
fn checksum(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
            (sum >> 1) ^ (0xEDB8_8320 & (sum & 1).wrapping_neg())
        })
    })
}

/// What the phone asked for.
#[derive(PartialEq)]
pub enum Request {
    ShowPage,
    /// The server address is empty if it should not change.
    Save(Network, String<15>),
    /// The form has a mistake. The text is for the person.
    Mistake(&'static str),
    /// Not the secret address, so the phone cannot see Tick's screen.
    Stranger,
}

/// Reads one request for the page at `/<secret>`. `None` means that more bytes are
/// needed.
pub fn read_request(bytes: &[u8], secret: &str) -> Option<Request> {
    let mut headers = [httparse::EMPTY_HEADER; 32];
    let mut request = httparse::Request::new(&mut headers);
    let is_full = bytes.len() >= MAX_REQUEST;
    let start = match request.parse(bytes) {
        Ok(httparse::Status::Complete(start)) => start,
        Ok(httparse::Status::Partial) if !is_full => return None,
        _ => return Some(Request::Stranger),
    };
    if request.path.and_then(|path| path.strip_prefix('/')) != Some(secret) {
        return Some(Request::Stranger);
    }
    if request.method != Some("POST") {
        return Some(Request::ShowPage);
    }
    let length = request
        .headers
        .iter()
        .find(|header| header.name.eq_ignore_ascii_case("Content-Length"))
        .and_then(|header| core::str::from_utf8(header.value).ok()?.parse().ok());
    let Some(length) = length else {
        return Some(Request::Mistake("The browser sent an incomplete form."));
    };
    match bytes[start..].get(..length) {
        Some(form) => Some(read_form(form)),
        None if is_full || length > MAX_REQUEST => Some(Request::Mistake("The form is too long.")),
        None => None,
    }
}

fn read_form(form: &[u8]) -> Request {
    let name = field(form, "name");
    let password = field(form, "password");
    let server = field(form, "server");
    let (Some(name), Some(password)) = (name, password) else {
        return Request::Mistake("The name or the password is too long.");
    };
    if name.is_empty() {
        return Request::Mistake("The name of the network is missing.");
    }
    if password.len() < 8 {
        return Request::Mistake("The password needs at least 8 characters.");
    }
    match server {
        Some(server) if server.is_empty() || server.parse::<core::net::Ipv4Addr>().is_ok() => {
            Request::Save(Network { name, password }, server)
        }
        _ => Request::Mistake("The server address must look like 192.168.1.20."),
    }
}

/// One field of a form as browsers send it. Empty if it is not there, and `None` if it
/// does not fit or is not text.
fn field<const N: usize>(form: &[u8], name: &str) -> Option<String<N>> {
    let value = form
        .split(|byte| *byte == b'&')
        .find_map(|pair| pair.strip_prefix(name.as_bytes())?.strip_prefix(b"="))
        .unwrap_or_default();
    let mut decoded = Vec::<u8, N>::new();
    let mut bytes = value.iter();
    while let Some(byte) = bytes.next() {
        let byte = match byte {
            b'+' => b' ',
            b'%' => {
                let mut digit = || (*bytes.next()? as char).to_digit(16);
                (digit()? * 16 + digit()?) as u8
            }
            byte => *byte,
        };
        decoded.push(byte).ok()?;
    }
    let text = String::from_utf8(decoded).ok()?;
    (!text.contains('\0')).then_some(text)
}

/// What the camera of a phone understands as "join this network". The secrets have no
/// characters with a special meaning.
pub fn join_code(name: &str, password: &str) -> String<64> {
    let mut code = String::new();
    let _ = write!(code, "WIFI:T:WPA;S:{name};P:{password};;");
    code
}

/// The page, with a short message for the person at the top.
pub fn page(message: &str, has_form: bool) -> String<2048> {
    let mut page = String::new();
    // Never contains what somebody typed, so nothing must be escaped.
    let _ = write!(
        page,
        "<!doctype html><html lang=en><meta charset=utf-8>\
        <meta name=viewport content=\"width=device-width,initial-scale=1\">\
        <title>BMO setup</title><style>\
        body{{font:18px system-ui;max-width:26em;margin:2em auto;padding:0 1em;\
        background:#a3e6c1;color:#123636}}\
        label,input,button{{display:block;width:100%;box-sizing:border-box}}\
        label{{margin-top:1em}}\
        input,button{{font:inherit;min-height:44px;padding:.5em;border:2px solid #123636;\
        border-radius:.5em;background:#fff;color:#123636}}\
        button{{margin-top:1.5em;background:#123636;color:#fff}}</style>\
        <h1>BMO setup</h1><p role=status>{message}</p>"
    );
    if !has_form {
        return page;
    }
    let _ = write!(
        page,
        "<form method=post>\
        <label for=n>Wi-Fi name</label>\
        <input id=n name=name maxlength=32 required autocapitalize=off autocorrect=off>\
        <label for=p>Wi-Fi password</label>\
        <input id=p name=password type=password minlength=8 maxlength=63 required>\
        <label for=s>Address of the test server</label>\
        <input id=s name=server inputmode=decimal placeholder=\"like 192.168.1.20\">\
        <button>Save</button></form>\
        <p>Only 2.4 GHz networks work. For an iPhone hotspot, turn on \
        \"Maximize Compatibility\".</p>"
    );
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network(name: &str, password: &str) -> Network {
        Network {
            name: name.try_into().unwrap(),
            password: password.try_into().unwrap(),
        }
    }

    fn full() -> Settings {
        let mut settings = Settings::default();
        for letter in ["a", "b", "c", "d"] {
            settings.remember(network(&letter.repeat(32), &letter.repeat(63)));
        }
        settings.server = "255.255.255.255".try_into().unwrap();
        settings
    }

    fn post(form: &str) -> Vec<u8, 4096> {
        let text = format!(
            "POST /secret HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{form}",
            form.len()
        );
        Vec::from_slice(text.as_bytes()).unwrap()
    }

    #[test]
    fn secrets_use_only_the_alphabet() {
        assert_eq!(secret([0; 16]), "aaaaaaaaaaaaaaaa");
        assert_eq!(secret([255; 16]), "9999999999999999");
        assert_eq!(secret([32; 16]), secret([0; 16]));
    }

    #[test]
    fn settings_survive_saving() {
        for settings in [Settings::default(), full()] {
            let record = settings.encode(7);
            assert!(Settings::decode(&record) == Some((7, settings)));
        }
    }

    #[test]
    fn damaged_records_are_refused() {
        assert!(Settings::decode(&[0xFF; RECORD_BYTES]).is_none());
        assert!(Settings::decode(&[0; RECORD_BYTES]).is_none());
        let record = full().encode(1);
        let used = record.iter().rposition(|byte| *byte != 0xFF).unwrap();
        for at in 0..=used {
            for bit in 0..8 {
                let mut damaged = record;
                damaged[at] ^= 1 << bit;
                assert!(Settings::decode(&damaged).is_none(), "byte {at}, bit {bit}");
            }
        }
    }

    #[test]
    fn a_known_network_is_replaced_and_the_oldest_makes_room() {
        let mut settings = full();
        settings.remember(network(&"b".repeat(32), "new password"));
        assert_eq!(settings.networks.len(), 4);
        assert_eq!(settings.networks[3].password, "new password");

        settings.remember(network("home", "12345678"));
        assert_eq!(settings.networks.len(), 4);
        assert!(
            !settings
                .networks
                .iter()
                .any(|known| known.name.starts_with('a'))
        );
        assert_eq!(settings.networks[3].name, "home");
    }

    #[test]
    fn the_form_is_decoded() {
        let form = "name=Tom%27s+%F0%9F%8D%8E&password=a%2Bb%26c%3Dd+e%25&server=192.168.1.20";
        let request = read_request(&post(form), "secret");
        let expected = network("Tom's 🍎", "a+b&c=d e%");
        assert!(request == Some(Request::Save(expected, "192.168.1.20".try_into().unwrap())));

        let request = read_request(&post("name=home&password=12345678"), "secret");
        assert!(request == Some(Request::Save(network("home", "12345678"), String::new())));
    }

    #[test]
    fn a_wrong_form_is_a_mistake() {
        for form in [
            "",
            "name=&password=12345678",
            "name=home&password=1234567",
            "name=home&password=1234567%",
            "name=home&password=1234567%zz",
            "name=home%00&password=12345678",
            "name=%ff%fe&password=12345678",
            "name=home&password=12345678&server=example.com",
            "name=home&password=12345678&server=1.2.3.400",
            &format!("name={}&password=12345678", "n".repeat(33)),
            &format!("name=home&password={}", "p".repeat(64)),
            &format!("name=home&password={}", "p".repeat(3000)),
        ] {
            let request = read_request(&post(form), "secret");
            assert!(matches!(request, Some(Request::Mistake(_))), "{form}");
        }
        let request = read_request(b"POST /secret HTTP/1.1\r\n\r\n", "secret");
        assert!(matches!(request, Some(Request::Mistake(_))));
    }

    #[test]
    fn only_the_secret_address_shows_the_page() {
        let get =
            |path: &str| read_request(format!("GET {path} HTTP/1.1\r\n\r\n").as_bytes(), "secret");
        assert!(get("/secret") == Some(Request::ShowPage));
        for path in ["/", "/secre", "/secret2", "/Secret", "secret", "//secret"] {
            assert!(get(path) == Some(Request::Stranger), "{path}");
        }
        let form = "POST / HTTP/1.1\r\nContent-Length: 27\r\n\r\nname=home&password=12345678";
        assert!(read_request(form.as_bytes(), "secret") == Some(Request::Stranger));
    }

    #[test]
    fn a_request_may_arrive_in_pieces() {
        let whole = post("name=home&password=12345678");
        for length in 0..whole.len() {
            assert!(
                read_request(&whole[..length], "secret").is_none(),
                "{length}"
            );
        }
        assert!(read_request(&[b'a'; MAX_REQUEST], "secret").is_some());
    }

    #[test]
    fn the_page_is_complete() {
        let message = "Not saved yet: please also enter the address of the test server.";
        let form = page(message, true);
        assert!(form.ends_with("</p>"));
        assert!(form.contains(message) && form.contains("<button>Save"));
        assert!(form.capacity() - form.len() > 100);
        // After saving, the form must not look as if nothing had happened.
        let done = page("Saved!", false);
        assert!(done.contains("Saved!") && !done.contains("<form"));
    }

    #[test]
    fn the_join_code_fits() {
        let code = join_code("BMO-setup", &secret([255; 16]));
        assert_eq!(code, "WIFI:T:WPA;S:BMO-setup;P:9999999999999999;;");
    }
}
