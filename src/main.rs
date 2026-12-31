mod animation;
#[cfg(test)] // used by the firmware, tested here
mod audio;
mod character;
mod display;
mod event;
mod expression;
mod eyes;
mod geometry;
#[cfg(test)] // used by the firmware, tested here
mod gesture;
mod qr;
mod simulator;
mod sprite;
mod state;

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
    if std::env::args().nth(1).as_deref() == Some("--terminal") {
        run_terminal();
        Ok(())
    } else {
        simulator::run_simulator()
    }
}
