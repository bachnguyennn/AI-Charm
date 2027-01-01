//! Talks to the backend over HTTPS, as described in `docs/PROTOCOL.md`.

use crate::net::News;
use crate::protocol::{
    MAX_HEAD, PIECE, Part, ReplyReader, TurnError, chunk, read_health, read_reply, request_id,
    time_answer, time_question, unix_time,
};
use alloc::vec;
use core::ffi::{CStr, c_int, c_void};
use core::fmt::Write as _;
use core::net::Ipv4Addr;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use embassy_futures::select::{Either3, select3};
use embassy_net::{
    IpAddress, Stack,
    dns::DnsQueryType,
    tcp::TcpSocket,
    udp::{PacketMetadata, UdpSocket},
};
use embassy_time::{Duration, Instant, with_timeout};
use embedded_io_async::Write;
use esp_hal::rng::Rng;
use heapless::{String, Vec};
use log::{info, warn};
use mbedtls_rs::sys::mbedtls_x509_crt;
use mbedtls_rs::{
    Certificate, ClientSessionConfig, Session, SessionConfig, SessionError, Tls, VerifyCallback,
};

pub struct Backend {
    /// Must be in the certificate.
    pub name: &'static CStr,
    pub port: u16,
    pub secret: &'static str,
    /// The only authority that Tick trusts.
    pub ca: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/backend.rs"));

impl Backend {
    /// In the home network there is a name that only the certificate knows. Any other
    /// server is in the cloud, where it sleeps when nobody needs it.
    pub fn is_cloud(&self) -> bool {
        !self.name.to_bytes().ends_with(b".local")
    }

    /// Time for a server in the cloud to wake up first.
    fn wake_time(&self) -> Duration {
        Duration::from_secs(if self.is_cloud() { 30 } else { 0 })
    }
}

const HEALTH_TIME: Duration = Duration::from_secs(15);
/// For finding the server, reaching it, and checking its certificate. It usually takes
/// 0.6 seconds. A computer that is off often does not answer at all.
const CONNECT_TIME: Duration = Duration::from_secs(10);
/// For a whole turn, from the connection to the last sample, with 15 seconds to speak.
const TURN_TIME: Duration = Duration::from_secs(45);
const SOCKET_BYTES: usize = 8 * 1024;
const READ_BYTES: usize = 2 * 1024;
const TIME_SERVERS: [&str; 2] = ["time.cloudflare.com", "pool.ntp.org"];

/// Unix time at the start of the board, or 0 if unknown. Good until 2106.
static STARTED_AT: AtomicU32 = AtomicU32::new(0);

/// Seconds since 1970, if known.
pub fn now() -> Option<i64> {
    let started = STARTED_AT.load(Relaxed);
    (started != 0).then(|| i64::from(started) + Instant::now().as_secs() as i64)
}

fn random() -> [u32; 4] {
    // The radio is on, so these are truly random.
    [(); 4].map(|_| Rng::new().random())
}

#[derive(Clone, Copy)]
pub struct Client {
    pub backend: &'static Backend,
    pub stack: Stack<'static>,
    pub tls: &'static Tls<'static>,
}

impl Client {
    /// Checks that this is the real backend and that it accepts Tick. `server` is used
    /// instead of looking up the name.
    pub async fn check(&self, server: Option<Ipv4Addr>) -> Result<(), TurnError> {
        if now().is_none() {
            self.ask_for_time().await?;
        }
        let limit = HEALTH_TIME + self.backend.wake_time();
        self.connect(server, limit, core::future::pending(), async |session| {
            let backend = self.backend;
            let mut head = String::<512>::new();
            write!(
                head,
                "GET /api/v2/health HTTP/1.1\r\nHost: {}\r\nX-Device-Secret: {}\r\nConnection: close\r\n\r\n",
                backend.name.to_str().unwrap_or_default(),
                backend.secret
            )
            .map_err(|_| TurnError::Invalid)?;
            session.write_all(head.as_bytes()).await?;
            session.flush().await?;
            let mut head = Vec::new();
            read_start(session, &mut head, read_health).await
        })
        .await
    }

    /// Sends what `hear` gives while somebody speaks, until it gives nothing. Then tells
    /// everything that arrives. Stops when `cancelled` is ready.
    pub async fn ask(
        &self,
        server: Option<Ipv4Addr>,
        mut hear: impl AsyncFnMut() -> Option<Vec<i16, PIECE>>,
        tell: impl AsyncFn(News),
        cancelled: impl Future<Output = ()>,
    ) -> Result<(), TurnError> {
        let id = request_id(random());
        let limit = TURN_TIME + self.backend.wake_time();
        self.connect(server, limit, cancelled, async |session| {
            let mut head = String::<768>::new();
            write!(
                head,
                "POST /api/v3/voice HTTP/1.1\r\nHost: {}\r\nX-Device-Secret: {}\r\nX-Request-ID: {id}\r\nContent-Type: audio/pcm\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
                self.backend.name.to_str().unwrap_or_default(),
                self.backend.secret,
            )
            .map_err(|_| TurnError::Invalid)?;
            session.write_all(head.as_bytes()).await?;
            let mut count = 0;
            while let Some(samples) = hear().await {
                session.write_all(&chunk(&samples)).await?;
                count += samples.len();
            }
            tell(News::Asked).await;
            let started = Instant::now();
            session.write_all(&chunk(&[])).await?;
            session.flush().await?;
            info!("Sent {count} samples, the last ones after {} ms", started.elapsed().as_millis());

            let mut head = Vec::new();
            let (start, reply) = read_start(session, &mut head, |head| read_reply(head, &id)).await?;
            info!("{reply:?} after {} ms", started.elapsed().as_millis());
            tell(News::Reply(reply, Instant::now())).await;

            // The first sentences can already be in `head`.
            let mut early = &head[start..];
            let mut reader = ReplyReader::default();
            let mut bytes = vec![0; READ_BYTES];
            let mut count = 0;
            loop {
                let mut arrived = if early.is_empty() {
                    &bytes[..count]
                } else {
                    core::mem::take(&mut early)
                };
                while let Some(part) = reader.next(&mut arrived)? {
                    match part {
                        Part::Sound { samples, ends_sentence } => {
                            tell(News::Sound(samples)).await;
                            if ends_sentence {
                                tell(News::SentenceEnd).await;
                            }
                        }
                        Part::End => return Ok(()),
                    }
                }
                count = session.read(&mut bytes).await?;
                if count == 0 {
                    return Err(TurnError::Invalid); // cut short
                }
            }
        })
        .await
    }

    /// Opens a checked connection for `work`, and always ends it.
    async fn connect<T>(
        &self,
        server: Option<Ipv4Addr>,
        limit: Duration,
        cancelled: impl Future<Output = ()>,
        work: impl AsyncFnOnce(&mut Session<'_, &mut TcpSocket<'_>>) -> Result<T, TurnError>,
    ) -> Result<T, TurnError> {
        let (mut receive, mut send) = (vec![0; SOCKET_BYTES], vec![0; SOCKET_BYTES]);
        let mut socket = TcpSocket::new(self.stack, &mut receive, &mut send);
        let job = with_timeout(limit, async {
            let started = Instant::now();
            let connected = with_timeout(CONNECT_TIME, async {
                let address = match server {
                    Some(address) => IpAddress::Ipv4(address),
                    None => {
                        self.look_up(self.backend.name.to_str().unwrap_or_default())
                            .await?
                    }
                };
                socket
                    .connect((address, self.backend.port))
                    .await
                    .map_err(|error| {
                        warn!("The server does not answer: {error:?}");
                        TurnError::Connection
                    })?;
                let config = SessionConfig::Client(ClientSessionConfig {
                    ca_chain: Some(
                        Certificate::new_no_copy(self.backend.ca)
                            .map_err(|_| TurnError::Connection)?,
                    ),
                    server_name: Some(self.backend.name),
                    verify_callback: Some(VerifyCallback {
                        f: check_dates,
                        p_ctx: core::ptr::null_mut(),
                    }),
                    ..ClientSessionConfig::new()
                });
                let mut session = Session::new(self.tls.reference(), &mut socket, &config)?;
                session.connect().await?;
                Ok(session)
            });
            let mut session = connected.await.unwrap_or_else(|_| {
                warn!("The server does not answer in time");
                Err(TurnError::Connection)
            })?;
            info!(
                "Secure connection after {} ms",
                started.elapsed().as_millis()
            );
            work(&mut session).await
        });
        // In this order, because the first one that is ready wins.
        let result = match select3(cancelled, self.stack.wait_link_down(), job).await {
            Either3::First(()) => Err(TurnError::Cancelled),
            Either3::Second(()) => Err(TurnError::Connection),
            Either3::Third(result) => result.unwrap_or(Err(TurnError::TimedOut)),
        };
        // Otherwise the server would not notice that Tick is gone.
        socket.abort();
        let _ = with_timeout(Duration::from_millis(200), socket.flush()).await;
        result
    }

    async fn look_up(&self, name: &str) -> Result<IpAddress, TurnError> {
        let addresses = self.stack.dns_query(name, DnsQueryType::A).await;
        addresses
            .ok()
            .and_then(|addresses| addresses.first().copied())
            .ok_or_else(|| {
                warn!("The name of a server was not found");
                TurnError::Connection
            })
    }

    /// The board has no clock that runs while it is off. Without the time no
    /// certificate is accepted.
    /// shortcut: asked once after a start, so the clock can be off by some seconds after
    /// days; ask again every day if that shows.
    pub async fn ask_for_time(&self) -> Result<(), TurnError> {
        let (mut receive_meta, mut send_meta) =
            ([PacketMetadata::EMPTY; 2], [PacketMetadata::EMPTY; 2]);
        let (mut receive, mut send) = ([0; 128], [0; 128]);
        let mut socket = UdpSocket::new(
            self.stack,
            &mut receive_meta,
            &mut receive,
            &mut send_meta,
            &mut send,
        );
        socket.bind(0).map_err(|_| TurnError::Connection)?;
        for name in TIME_SERVERS {
            let Ok(Ok(address)) = with_timeout(Duration::from_secs(5), self.look_up(name)).await
            else {
                continue;
            };
            let [a, b, ..] = random();
            let nonce = ((u64::from(a) << 32) | u64::from(b)).to_be_bytes();
            let _ = socket.send_to(&time_question(nonce), (address, 123)).await;
            let mut packet = [0; 128];
            let answer = with_timeout(Duration::from_secs(3), socket.recv_from(&mut packet)).await;
            if let Ok(Ok((length, from))) = answer
                && from.endpoint.addr == address
                && let Some(time) = time_answer(&packet[..length], nonce)
                // It cannot be earlier than the build.
                && time >= BUILT_AT
            {
                STARTED_AT.store((time - Instant::now().as_secs() as i64) as u32, Relaxed);
                info!("The time is known");
                return Ok(());
            }
        }
        warn!("No time server answered");
        Err(TurnError::Connection)
    }
}

impl From<SessionError> for TurnError {
    fn from(error: SessionError) -> Self {
        warn!("Connection: {error}");
        Self::Connection
    }
}

/// Reads until `parse` understands the start of the response. More bytes can follow it
/// in `head`.
async fn read_start<T>(
    session: &mut Session<'_, &mut TcpSocket<'_>>,
    head: &mut Vec<u8, MAX_HEAD>,
    parse: impl Fn(&[u8]) -> Result<Option<T>, TurnError>,
) -> Result<T, TurnError> {
    loop {
        let mut part = [0; 256];
        let space = part.len().min(MAX_HEAD - head.len());
        let count = session.read(&mut part[..space]).await?;
        let _ = head.extend_from_slice(&part[..count]); // there is space
        if let Some(found) = parse(head)? {
            return Ok(found);
        }
        if count == 0 {
            return Err(TurnError::Invalid);
        }
    }
}

/// mbedTLS was built without a clock, so it checks everything except the dates.
///
/// # Safety
/// Called by mbedTLS with a valid certificate and valid flags.
unsafe extern "C" fn check_dates(
    _context: *mut c_void,
    certificate: *mut mbedtls_x509_crt,
    _depth: c_int,
    flags: *mut u32,
) -> c_int {
    let (from, to) = unsafe { ((*certificate).valid_from, (*certificate).valid_to) };
    let [from, to] =
        [from, to].map(|at| unix_time([at.year, at.mon, at.day], [at.hour, at.min, at.sec]));
    if !now().is_some_and(|now| (from..=to).contains(&now)) {
        warn!("A certificate is not valid at this time");
        // The time itself may be wrong, so ask again before the next try.
        STARTED_AT.store(0, Relaxed);
        unsafe { *flags |= mbedtls_rs::sys::MBEDTLS_X509_BADCERT_EXPIRED };
    }
    0
}
