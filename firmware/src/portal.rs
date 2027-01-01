//! Tick's own Wi-Fi network, on which a phone can open the setup page. The network, its
//! password, and the address of the page exist only until setup ends, and only
//! somebody who sees the screen knows them.

use crate::backend::BACKEND;
use crate::net::{SCREENS, Screen};
use crate::setup::{MAX_REQUEST, Request, Secret, Settings, join_code, page, read_request, secret};
use crate::store::Store;
use core::cell::{Cell, RefCell};
use core::fmt::Write as _;
use core::net::Ipv4Addr;
use edge_dhcp::{
    DhcpOption, Packet,
    server::{Server, ServerOptions},
};
use embassy_futures::select::{select, select3};
use embassy_net::{
    IpAddress, Ipv4Cidr, Stack, StaticConfigV4,
    tcp::TcpSocket,
    udp::{PacketMetadata, UdpSocket},
};
use embassy_time::{Duration, Instant, Timer, with_timeout};
use embedded_io_async::Write;
use esp_hal::rng::Rng;
use esp_radio::wifi::{
    AuthenticationMethodConfig, Config, WifiController,
    ap::{AccessPointConfig, EventInfo},
};
use heapless::{String, Vec};
use log::{info, warn};

const NAME: &str = "BMO-setup";
const ADDRESS: Ipv4Addr = Ipv4Addr::new(192, 168, 4, 1);
const OPEN_TIME: Duration = Duration::from_secs(5 * 60);
/// Requests without the secret address. A phone sends a few by itself.
const MAX_STRANGERS: u32 = 30;

pub fn address() -> embassy_net::Config {
    embassy_net::Config::ipv4_static(StaticConfigV4 {
        address: Ipv4Cidr::new(ADDRESS, 24),
        gateway: None,
        dns_servers: Default::default(),
    })
}

fn new_secret() -> Secret {
    let mut random = [0; 16];
    Rng::new().read(&mut random); // the radio is on, so these are truly random
    secret(random)
}

/// Where to save, and whether that has happened.
type Saved<'a> = RefCell<(&'a mut Store, &'a mut Settings, bool)>;

/// Returns after somebody saved a network, or too much time or too many wrong requests.
/// `false` means that the setup network did not start. `setup` is its number.
pub async fn open(
    controller: &mut WifiController<'static>,
    stack: Stack<'static>,
    store: &mut Store,
    settings: &mut Settings,
    setup: u32,
) -> bool {
    let (password, path) = (new_secret(), new_secret());
    let (Ok(name), Ok(key)) = (NAME.try_into(), password.as_str().try_into()) else {
        return false;
    };
    let config = AccessPointConfig::default()
        .with_ssid(name)
        .with_authentication(AuthenticationMethodConfig::Wpa2Personal(key))
        .with_channel(6)
        .with_max_connections(1);
    if let Err(error) = controller.set_config(&Config::AccessPoint(config)) {
        warn!("The setup network does not start: {error:?}");
        return false;
    }
    info!("Setup is open");
    SCREENS.signal((setup, Screen::Code(join_code(NAME, &password))));

    let strangers = Cell::new(0);
    let saved = RefCell::new((store, settings, false));
    // Two at once, because phones like to open a connection before they need it.
    let forms = select(
        serve(stack, &path, &strangers, &saved),
        serve(stack, &path, &strangers, &saved),
    );
    let help = select(
        give_addresses(stack),
        show_page_code(controller, &path, &password, setup),
    );
    select3(forms, help, Timer::after(OPEN_TIME)).await;
    info!("Setup is closed");
    true
}

/// The first code joins the network. Once a phone is there, the second one opens the
/// page.
async fn show_page_code(
    controller: &WifiController<'static>,
    path: &str,
    password: &str,
    setup: u32,
) {
    loop {
        let code = match controller
            .wait_for_access_point_connected_event_async()
            .await
        {
            Ok(EventInfo::Connected(_)) => {
                let mut address = String::new();
                let _ = write!(address, "http://{ADDRESS}/{path}");
                address
            }
            Ok(EventInfo::Disconnected(_)) => join_code(NAME, password),
            Err(_) => continue,
        };
        SCREENS.signal((setup, Screen::Code(code)));
    }
}

/// Gives the phone an address.
async fn give_addresses(stack: Stack<'static>) {
    let (mut receive_meta, mut send_meta) =
        ([PacketMetadata::EMPTY; 2], [PacketMetadata::EMPTY; 2]);
    let (mut receive, mut send) = ([0; 1200], [0; 1200]);
    let mut socket = UdpSocket::new(
        stack,
        &mut receive_meta,
        &mut receive,
        &mut send_meta,
        &mut send,
    );
    if socket.bind(67).is_err() {
        warn!("No addresses for phones");
        return core::future::pending().await;
    }
    // More than one phone can try, one after the other.
    let mut leases = Server::<_, 16>::new(|| Instant::now().as_secs(), ADDRESS);
    let options = ServerOptions::new(ADDRESS, None);
    let (mut request, mut reply) = ([0; 600], [0; 600]);
    loop {
        let Ok((length, _)) = socket.recv_from(&mut request).await else {
            continue;
        };
        let mut buffer = [DhcpOption::Message(""); 8];
        let answer = Packet::decode(&request[..length])
            .ok()
            .and_then(|packet| leases.handle_request(&mut buffer, &options, &packet));
        if let Some(answer) = answer
            && let Ok(bytes) = answer.encode(&mut reply)
        {
            let everybody = (IpAddress::Ipv4(Ipv4Addr::BROADCAST), 68);
            let _ = socket.send_to(bytes, everybody).await;
        }
    }
}

/// Shows the page until a network is saved, or after too many requests without the
/// secret address.
async fn serve(stack: Stack<'static>, path: &str, strangers: &Cell<u32>, saved: &Saved<'_>) {
    let (mut receive, mut send) = ([0; 1024], [0; 1024]);
    loop {
        let mut socket = TcpSocket::new(stack, &mut receive, &mut send);
        socket.set_timeout(Some(Duration::from_secs(5)));
        if socket.accept(80).await.is_err() {
            continue;
        }
        let request = with_timeout(Duration::from_secs(5), read(&mut socket, path)).await;
        let (mut is_saved, mut message) = (false, "Give BMO a Wi-Fi network.");
        match request {
            Ok(Some(Request::ShowPage)) => {}
            Ok(Some(Request::Mistake(mistake))) => message = mistake,
            // The other connection was faster. It also ends setup.
            Ok(Some(Request::Save(..))) if saved.borrow().2 => message = "Already saved.",
            Ok(Some(Request::Save(network, server))) => {
                // Before the answer, so that it is true.
                let (store, settings, is_done) = &mut *saved.borrow_mut();
                let mut new = settings.clone();
                new.remember(network);
                if !server.is_empty() {
                    new.server = server;
                }
                // No router knows such a name.
                let needs_address = new.server.is_empty()
                    && BACKEND.is_some_and(|backend| backend.name.to_bytes().ends_with(b".local"));
                is_saved = !needs_address && store.save(&new);
                *is_done = is_saved;
                if needs_address {
                    message = "Not saved yet: please also enter the address of the test server.";
                } else if is_saved {
                    **settings = new;
                    message = "Saved! BMO now joins your network. You can close this page.";
                } else {
                    warn!("The network could not be saved");
                    message = "BMO could not save this. Please try again.";
                }
            }
            Ok(Some(Request::Stranger)) => {
                strangers.set(strangers.get() + 1);
                if strangers.get() > MAX_STRANGERS {
                    warn!("Setup closed after too many wrong addresses");
                    return;
                }
                let _ = socket
                    .write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .await;
                end(socket).await;
                continue;
            }
            Ok(None) | Err(_) => {
                socket.abort();
                let _ = socket.flush().await;
                continue;
            }
        }
        let page = page(message, !saved.borrow().2);
        let mut head = String::<192>::new();
        let _ = write!(
            head,
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
            page.len()
        );
        let _ = socket.write_all(head.as_bytes()).await;
        let _ = socket.write_all(page.as_bytes()).await;
        end(socket).await;
        if is_saved {
            // The phone gets time to show it before its network disappears.
            Timer::after(Duration::from_secs(2)).await;
            return;
        }
    }
}

async fn read(socket: &mut TcpSocket<'_>, path: &str) -> Option<Request> {
    let mut bytes = Vec::<u8, MAX_REQUEST>::new();
    loop {
        let mut part = [0; 256];
        let space = part.len().min(MAX_REQUEST - bytes.len());
        match socket.read(&mut part[..space]).await {
            Ok(count) if count > 0 => bytes.extend_from_slice(&part[..count]).ok()?,
            _ => return None,
        }
        if let Some(request) = read_request(&bytes, path) {
            return Some(request);
        }
    }
}

/// Lets the phone receive everything before the connection ends.
async fn end(mut socket: TcpSocket<'_>) {
    socket.close();
    let _ = with_timeout(Duration::from_secs(1), socket.flush()).await;
    Timer::after(Duration::from_millis(100)).await;
    socket.abort();
    let _ = with_timeout(Duration::from_millis(200), socket.flush()).await;
}
