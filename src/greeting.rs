use chrono::{Local, Timelike};

pub struct Greeting {
    pub text: String,
}

/// Time-of-day greeting (off by default, `display.show_greeting`).
pub fn generate(name: &str) -> Greeting {
    let text = match Local::now().hour() {
        0..=11 => format!("Buenos días, {}", name),
        12..=17 => format!("Buenas tardes, {}", name),
        _ => format!("Buenas noches, {}", name),
    };
    Greeting { text }
}
