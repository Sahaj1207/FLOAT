//! What another program can ask of the running FLOAT, on its command line:
//! `float.exe --timer 600 "Tea"` and `float.exe --note "Buy milk"`. TIDE does.

use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// The longest timer, a second under a day.
const LONGEST: u32 = 24 * 3600 - 1;
const LABEL_CHARS: usize = 60;
const NOTE_CHARS: usize = 20_000;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase", tag = "kind")]
pub enum Ask {
    Timer { seconds: u32, label: String },
    Note { text: String },
}

/// What the arguments ask for, if anything.
pub fn read(args: &[String]) -> Option<Ask> {
    let after = |name: &str| args.iter().position(|a| a == name).map(|i| &args[i + 1..]);
    if let Some(rest) = after("--timer") {
        let seconds = rest.first()?.parse::<u32>().ok().filter(|s| (1..=LONGEST).contains(s))?;
        let label = rest.get(1).filter(|l| !l.starts_with("--")).map(|l| tidy(l, LABEL_CHARS)).unwrap_or_default();
        return Some(Ask::Timer { seconds, label });
    }
    let text = tidy(after("--note")?.first()?, NOTE_CHARS);
    (!text.is_empty()).then_some(Ask::Note { text })
}

fn tidy(s: &str, most: usize) -> String {
    s.trim().chars().take(most).collect()
}

/// Pass it to the island, which does it without opening.
pub fn pass_on(app: &AppHandle, ask: Ask) {
    let _ = app.emit_to("main", "ask", ask);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(args: &[&str]) -> Option<Ask> {
        read(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn timers() {
        let t = |seconds, label: &str| Some(Ask::Timer { seconds, label: label.into() });
        assert_eq!(asked(&["float.exe", "--timer", "600", "Tea"]), t(600, "Tea"));
        assert_eq!(asked(&["float.exe", "--timer", "5"]), t(5, ""));
        assert_eq!(asked(&["float.exe", "--timer", "5", "--open"]), t(5, ""));
        assert_eq!(asked(&["float.exe", "--timer", "0"]), None);
        assert_eq!(asked(&["float.exe", "--timer", "90000"]), None);
        assert_eq!(asked(&["float.exe", "--timer", "soon"]), None);
        assert_eq!(asked(&["float.exe", "--timer"]), None);
    }

    #[test]
    fn notes() {
        assert_eq!(asked(&["float.exe", "--note", " Buy milk "]), Some(Ask::Note { text: "Buy milk".into() }));
        assert_eq!(asked(&["float.exe", "--note", " "]), None);
        assert_eq!(asked(&["float.exe", "--note"]), None);
        assert_eq!(asked(&["float.exe"]), None);
    }
}
