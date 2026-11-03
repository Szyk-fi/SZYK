//! The control contract, as checks. Every app is held to the same few rules
//! so that one gesture means one thing everywhere (docs/CONTROL_CONTRACT.md).
//! The pure checks live here with no dependencies, so the shell can run them
//! on a live app and show a notice; `registry.rs` runs the heavy ones on
//! every installed app in the test suite.

/// Longest hint that fits one line of the screen (12 px mono, 640 px).
pub const HINT_MAX: usize = 80;

/// Why an app's hint line breaks the contract. Empty means it passes.
pub fn hint_problems(hint: &str) -> Vec<String> {
    let mut out = Vec::new();
    if hint.trim().is_empty() {
        out.push("no hint line".into());
        return out;
    }
    if hint.chars().count() > HINT_MAX {
        out.push(format!("hint is {} characters, the line fits {HINT_MAX}", hint.chars().count()));
    }
    // The F bar already names F1..F4 live, so the hint must not repeat them.
    let words: Vec<&str> = hint.split(|c: char| !c.is_alphanumeric()).collect();
    if let Some(f) = words.iter().find(|w| matches!(**w, "F1" | "F2" | "F3" | "F4")) {
        out.push(format!("hint repeats {f}, which the F bar already shows"));
    }
    if hint.to_uppercase().contains("HOLD SELECT") {
        out.push("hint names hold-SELECT, which the device does not have".into());
    }
    if hint.contains("L/R") || hint.contains("U/D") {
        out.push("hint uses its own wording (L/R, U/D) instead of the shared arrows".into());
    }
    out
}

/// The one-line notice the shell shows when an app fails.
pub fn notice(app: &str, problems: &[String]) -> String {
    match problems {
        [] => String::new(),
        [one] => format!("{app} FAILED THE CONTROL CHECK: {one}"),
        [first, rest @ ..] => format!("{app} FAILED THE CONTROL CHECK: {first} (+{} MORE)", rest.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_hints_pass() {
        for h in [crate::app::hints::HOME, crate::app::hints::LIST, crate::app::hints::MENU_OF_PLAY_APP, crate::app::hints::play("CONTROLS"), crate::app::hints::play("NOTES")] {
            assert!(hint_problems(h).is_empty(), "{h:?}: {:?}", hint_problems(h));
        }
    }

    #[test]
    fn bad_hints_are_caught_and_worded_for_the_screen() {
        assert_eq!(hint_problems(""), vec!["no hint line".to_string()]);
        assert!(hint_problems("F2 PADS \u{B7} R1 MENU").iter().any(|p| p.contains("F2")));
        assert!(hint_problems("HOLD SELECT RESET").iter().any(|p| p.contains("does not have")));
        assert!(hint_problems("L/R: dial").iter().any(|p| p.contains("shared arrows")));
        let n = notice("Plaits", &hint_problems("F2 PADS \u{B7} L/R DIAL"));
        assert!(n.starts_with("Plaits FAILED THE CONTROL CHECK") && n.contains("+1 MORE"), "{n}");
    }
}
