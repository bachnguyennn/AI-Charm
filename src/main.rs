#[cfg(test)] // used by the firmware, tested here
mod audio;
mod clock;
mod display;
mod event;
mod face;
mod geometry;
#[cfg(test)] // used by the firmware, tested here
mod gesture;
mod lettering;
mod motion;
mod painter;
#[cfg(test)] // used by the firmware, tested here
#[allow(dead_code)]
mod protocol;
mod qr;
mod raster;
#[cfg(test)] // used by the firmware, tested here
mod setup;
mod simulator;
mod state;
mod studio;
#[cfg(test)] // used by the firmware, tested here
mod voice;

// The old clock theme. Nothing uses it, but its tests still run.
#[cfg(test)]
mod animation;
#[cfg(test)]
mod character;
#[cfg(test)]
mod expression;
#[cfg(test)]
#[allow(dead_code)]
mod eyes;
#[cfg(test)]
#[allow(dead_code)]
mod sprite;

use display::display_state;
use event::CharmEvent;
use state::{CharmState, handle_event};
use std::io::{self, Write};

fn run_terminal() {
    println!("Welcome to AI Charm!\n");

    let mut current_state = CharmState::Idle;

    loop {
        display_state(&current_state);
        println!();
        print!("Enter command: ");
        io::stdout().flush().expect("Failed to flush output");

        let mut command = String::new();
        let bytes_read = io::stdin()
            .read_line(&mut command)
            .expect("Failed to read input");

        if bytes_read == 0 {
            println!("Goodbye!");
            break;
        }

        let event = match command.trim() {
            "press" => Some(CharmEvent::ButtonPressed),
            "release" => Some(CharmEvent::ButtonReleased),
            "response" => Some(CharmEvent::ResponseReceived),
            "finish" => Some(CharmEvent::AudioFinished),
            "tap" => Some(CharmEvent::Tap),
            "fail" => Some(CharmEvent::AudioFailed),
            "qr" => Some(CharmEvent::DoubleTap),
            "timeout" => Some(CharmEvent::Timeout),
            "exit" => {
                println!("Goodbye!");
                break;
            }
            _ => {
                println!("Unknown command.");
                None
            }
        };

        if let Some(event) = event
            && !handle_event(&mut current_state, event)
        {
            println!("Unhandled event: {:?} in state: {:?}", event, current_state);
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    match arguments.next().as_deref() {
        Some("--terminal") => {
            run_terminal();
            Ok(())
        }
        Some("--faces") => studio::run_preview(),
        Some("--export") => {
            let folder = arguments.next().ok_or("Usage: --export <folder>")?;
            Ok(studio::export(folder.as_ref())?)
        }
        _ => simulator::run_simulator(),
    }
}
