//! Everything about the network. It runs on the second core, so that a slow network
//! never holds up the picture, the touch, or the sound on the first one. The two cores
//! only share the channels and signals below.

use crate::backend::Client;
use crate::painter::Mark;
use crate::portal;
use crate::protocol::{Reply, TurnError};
use crate::setup::{MAX_NETWORKS, Network, Settings};
use crate::store::Store;
use crate::voice::Recording;
use core::cell::Cell;
use core::net::Ipv4Addr;
use core::sync::atomic::{AtomicPtr, AtomicU8, Ordering::Relaxed};
use embassy_executor::Spawner;
use embassy_futures::{
    join::join,
    select::{Either, select},
};
use embassy_net::{Runner, Stack, StackResources};
use embassy_sync::{
    blocking_mutex::{Mutex, raw::CriticalSectionRawMutex as Raw},
    channel::Channel,
    signal::Signal,
};
use embassy_time::{Duration, Instant, Timer, with_timeout};
use esp_hal::peripherals::{CPU_CTRL, FLASH, TIMG0, WIFI};
use esp_hal::{rng::Trng, timer::timg::TimerGroup};
use esp_radio::wifi::{
    AuthenticationMethodConfig, Config, ConnectionError, ControllerConfig, Interface,
    WifiController,
    scan::{AccessPointInfo, ScanConfig},
    sta::StationConfig,
};
use heapless::{String, Vec};
use log::{info, warn};
use mbedtls_rs::Tls;
use static_cell::StaticCell;

/// What somebody said, on its way to the backend. Whoever has it owns the memory, so
/// only one core can use it at a time.
pub struct Question {
    pub turn: u32,
    pub recording: Recording<'static>,
}

/// The same memory on its way back, now with the sound of the reply.
pub struct Answer {
    pub turn: u32,
    pub recording: Recording<'static>,
    pub result: Result<(Reply, Instant), TurnError>,
}

pub enum Command {
    /// With a new number, so that an old answer cannot end a new setup.
    OpenSetup(u32),
    CloseSetup,
    ForgetNetworks,
}

/// What to show during setup.
pub enum Screen {
    Code(String<64>),
    Done,
    Failed,
}

pub static QUESTIONS: Channel<Raw, Question, 1> = Channel::new();
pub static ANSWERS: Channel<Raw, Answer, 1> = Channel::new();
/// The number of a turn that nobody wants to hear any more.
pub static CANCELLED: Signal<Raw, u32> = Signal::new();
pub static COMMANDS: Channel<Raw, Command, 4> = Channel::new();
/// Only the newest one counts.
pub static SCREENS: Signal<Raw, (u32, Screen)> = Signal::new();

static MARK: AtomicU8 = AtomicU8::new(Mark::Offline as u8);
static SERVER: Mutex<Raw, Cell<Option<Ipv4Addr>>> = Mutex::new(Cell::new(None));
/// A turn failed, so the connection needs a new check.
static DOUBT: Signal<Raw, ()> = Signal::new();

pub const STACK_BYTES: usize = 24 * 1024;
static STACK: StaticCell<esp_hal::system::Stack<STACK_BYTES>> = StaticCell::new();
static STACK_BOTTOM: AtomicPtr<u32> = AtomicPtr::new(core::ptr::null_mut());
const RETRY: Duration = Duration::from_secs(10);
const LONGEST_RETRY: Duration = Duration::from_secs(60);

pub fn mark() -> Mark {
    [Mark::Offline, Mark::Connecting, Mark::Ready]
        .into_iter()
        .find(|mark| *mark as u8 == MARK.load(Relaxed))
        .unwrap_or_default()
}

fn show(mark: Mark) {
    MARK.store(mark as u8, Relaxed);
}

/// Starts the scheduler on both cores and the network on the second one.
pub fn start(
    client: &'static crate::backend::Backend,
    timer: TIMG0<'static>,
    cpu: CPU_CTRL<'static>,
    wifi: WIFI<'static>,
    flash: FLASH<'static>,
) {
    esp_rtos::start(TimerGroup::new(timer).timer0);
    let stack = STACK.init_with(esp_hal::system::Stack::new);
    let bottom = stack.bottom();
    crate::stack::mark_second(bottom, STACK_BYTES);
    STACK_BOTTOM.store(bottom, Relaxed);
    esp_rtos::start_second_core(cpu, stack, move || {
        static EXECUTOR: StaticCell<esp_rtos::embassy::Executor> = StaticCell::new();
        EXECUTOR
            .init(esp_rtos::embassy::Executor::new())
            .run(|spawner| spawn(spawner, client, wifi, flash));
    });
}

fn spawn(
    spawner: Spawner,
    backend: &'static crate::backend::Backend,
    wifi: WIFI<'static>,
    flash: FLASH<'static>,
) {
    static RANDOM: StaticCell<Trng> = StaticCell::new();
    static TLS: StaticCell<Tls<'static>> = StaticCell::new();
    static HOME: StaticCell<StackResources<5>> = StaticCell::new();
    static SETUP: StaticCell<StackResources<4>> = StaticCell::new();

    spawner.spawn(measure_stack().unwrap());
    let (store, settings) = Store::open(flash);
    let controller = match WifiController::new(wifi, ControllerConfig::default()) {
        Ok(controller) => controller,
        Err(error) => {
            // Tick stays offline, but everything else works.
            warn!("The radio does not start: {error:?}");
            spawner.spawn(answer(None).unwrap());
            spawner.spawn(refuse_setup().unwrap());
            return;
        }
    };
    // The radio gives the random numbers their quality, so it comes first.
    let random = RANDOM.init(Trng::try_new().unwrap());
    let seed = || (u64::from(random.random()) << 32) | u64::from(random.random());
    let (stack, runner) = embassy_net::new(
        Interface::station(),
        embassy_net::Config::dhcpv4(Default::default()),
        HOME.init_with(StackResources::new),
        seed(),
    );
    let (setup_stack, setup_runner) = embassy_net::new(
        Interface::access_point(),
        portal::address(),
        SETUP.init_with(StackResources::new),
        seed(),
    );
    let client = Client {
        backend,
        stack,
        tls: TLS.init(Tls::new(random).unwrap()),
    };
    spawner.spawn(run(runner, setup_runner).unwrap());
    spawner.spawn(answer(Some(client)).unwrap());
    spawner.spawn(link(controller, client, setup_stack, store, settings).unwrap());
}

/// Both networks in one task: the radio can only wake one task when it can send again.
#[embassy_executor::task]
async fn run(mut home: Runner<'static, Interface>, mut setup: Runner<'static, Interface>) {
    join(home.run(), setup.run()).await;
}

#[embassy_executor::task]
async fn measure_stack() {
    loop {
        crate::stack::measure_second(STACK_BOTTOM.load(Relaxed), STACK_BYTES);
        Timer::after(Duration::from_secs(5)).await;
    }
}

/// Without a radio there is no setup.
#[embassy_executor::task]
async fn refuse_setup() {
    loop {
        if let Command::OpenSetup(setup) = COMMANDS.receive().await {
            SCREENS.signal((setup, Screen::Failed));
        }
    }
}

/// Answers every question, because the memory must always come back.
#[embassy_executor::task]
async fn answer(client: Option<Client>) {
    loop {
        let Question {
            turn,
            mut recording,
        } = QUESTIONS.receive().await;
        let result = match client {
            Some(client) if mark() == Mark::Ready => {
                let cancelled = async { while CANCELLED.wait().await != turn {} };
                let server = SERVER.lock(Cell::get);
                client.ask(server, &mut recording, cancelled).await
            }
            _ => Err(TurnError::Offline),
        };
        if let Err(error) = result {
            info!("No reply: {error:?}");
            if matches!(
                error,
                TurnError::Connection | TurnError::TimedOut | TurnError::Unauthorized
            ) {
                show(Mark::Connecting);
                DOUBT.signal(());
            }
        }
        ANSWERS
            .send(Answer {
                turn,
                recording,
                result,
            })
            .await;
    }
}

/// Owns the radio and the saved networks.
#[embassy_executor::task]
async fn link(
    mut controller: WifiController<'static>,
    client: Client,
    setup_stack: Stack<'static>,
    mut store: Store,
    mut settings: Settings,
) {
    loop {
        SERVER.lock(|server| server.set(settings.server.parse().ok()));
        let work = stay_connected(&mut controller, client, &settings);
        let Either::Second(command) = select(work, COMMANDS.receive()).await;
        show(Mark::Offline);
        match command {
            Command::OpenSetup(setup) => {
                let _ = controller.disconnect_async().await;
                // Ready when setup should end: with forgetting everything, or without.
                let closed = async {
                    loop {
                        match COMMANDS.receive().await {
                            Command::OpenSetup(_) => {}
                            Command::CloseSetup => break false,
                            Command::ForgetNetworks => break true,
                        }
                    }
                };
                let end = select(
                    closed,
                    portal::open(
                        &mut controller,
                        setup_stack,
                        &mut store,
                        &mut settings,
                        setup,
                    ),
                )
                .await;
                // This also ends Tick's own network.
                let _ = controller.set_config(&Config::Station(StationConfig::default()));
                let is_good = match end {
                    Either::First(true) => forget(&mut store, &mut settings),
                    Either::First(false) => true,
                    Either::Second(is_good) => is_good,
                };
                let screen = if is_good {
                    Screen::Done
                } else {
                    Screen::Failed
                };
                SCREENS.signal((setup, screen));
            }
            Command::CloseSetup => {}
            // Setup ended by itself in the same moment.
            Command::ForgetNetworks => {
                forget(&mut store, &mut settings);
            }
        }
    }
}

fn forget(store: &mut Store, settings: &mut Settings) -> bool {
    *settings = Settings::default();
    // Not inside the log line, which is not evaluated at every log level.
    let is_forgotten = store.forget();
    info!("Networks forgotten: {is_forgotten}");
    is_forgotten
}

/// Keeps joining the strongest saved network, for ever.
async fn stay_connected(
    controller: &mut WifiController<'static>,
    client: Client,
    settings: &Settings,
) -> core::convert::Infallible {
    if settings.networks.is_empty() {
        core::future::pending::<()>().await;
    }
    let mut pause = RETRY;
    loop {
        show(Mark::Connecting);
        if join_any(controller, client.stack, settings).await {
            let _ = select(controller.wait_for_disconnect_async(), stay_ready(client)).await;
            info!("The network is gone");
            pause = RETRY;
        }
        show(Mark::Offline);
        Timer::after(pause).await;
        pause = (pause * 2).min(LONGEST_RETRY);
    }
}

async fn join_any(
    controller: &mut WifiController<'static>,
    stack: Stack<'static>,
    settings: &Settings,
) -> bool {
    // Scanning needs the radio in this mode.
    if controller
        .set_config(&Config::Station(StationConfig::default()))
        .is_err()
    {
        return false;
    }
    let Ok(found) = controller.scan_async(&ScanConfig::default()).await else {
        return false;
    };
    let mut known: Vec<(i8, &Network), MAX_NETWORKS> = settings
        .networks
        .iter()
        .filter_map(|network| {
            let same = |point: &&AccessPointInfo| point.ssid.as_bytes() == network.name.as_bytes();
            let strengths = found.iter().filter(same).map(|point| point.signal_strength);
            Some((strengths.max()?, network))
        })
        .collect();
    known.sort_unstable_by_key(|(strength, _)| core::cmp::Reverse(*strength));
    info!("{} of {} networks are known", known.len(), found.len());
    // The strongest one may have a new password, so try the others too.
    for (strength, network) in known {
        if join_network(controller, stack, network, strength).await {
            return true;
        }
    }
    false
}

async fn join_network(
    controller: &mut WifiController<'static>,
    stack: Stack<'static>,
    network: &Network,
    strength: i8,
) -> bool {
    let started = Instant::now();
    // The name and the password never go to the log.
    info!("Joining a saved network with {strength} dBm");
    let (Ok(name), Ok(password)) = (
        network.name.as_str().try_into(),
        network.password.as_str().try_into(),
    ) else {
        return false;
    };
    let config = StationConfig::default()
        .with_ssid(name)
        .with_authentication(AuthenticationMethodConfig::Wpa2Personal(password));
    if controller.set_config(&Config::Station(config)).is_err() {
        return false;
    }
    match with_timeout(Duration::from_secs(15), controller.connect_async()).await {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => {
            // Only the reason, because the rest contains the name of the network.
            match error {
                ConnectionError::Failed(info) => warn!("Could not join: {:?}", info.reason),
                ConnectionError::WifiError(error) => warn!("Could not join: {error:?}"),
                _ => warn!("Could not join"),
            }
            return false;
        }
        Err(_) => {
            warn!("Joining took too long");
            let _ = controller.disconnect_async().await;
            return false;
        }
    }
    let has_address = with_timeout(Duration::from_secs(15), stack.wait_config_up()).await;
    // The network library stops the whole program when it has to use such a gateway.
    // shortcut: only checked here, not when a lease is renewed; fix it in the library.
    let is_good = has_address.is_ok()
        && stack.config_v4().is_some_and(|config| {
            !config.gateway.is_some_and(|gateway| {
                gateway.is_unspecified() || gateway.is_broadcast() || gateway.is_multicast()
            })
        });
    info!(
        "Joined after {} ms, good address: {is_good}",
        started.elapsed().as_millis()
    );
    if !is_good {
        let _ = controller.disconnect_async().await;
    }
    is_good
}

/// Checks the backend now, after a failed turn, and until it answers.
async fn stay_ready(client: Client) {
    loop {
        show(Mark::Connecting);
        match client.check(SERVER.lock(Cell::get)).await {
            Ok(()) => {
                info!("The backend is ready");
                DOUBT.reset();
                show(Mark::Ready);
                DOUBT.wait().await;
            }
            Err(error) => {
                warn!("The backend is not ready: {error:?}");
                show(Mark::Offline);
                Timer::after(RETRY).await;
            }
        }
    }
}
