use crate::state::CharmState;

pub fn display_state(state: &CharmState) {
    print!("Current state: ");
    match state {
        CharmState::Error => println!("Error"),
        CharmState::Idle => println!("Idle"),
        CharmState::Listening => println!("Listening"),
        CharmState::Thinking => println!("Thinking"),
        CharmState::ShowingQR => println!("ShowingQR"),
        CharmState::SettingUp => println!("SettingUp"),
        CharmState::Offline => println!("Offline"),
        CharmState::Speaking => println!("Speaking"),
    }
}
