//! The factory banks compiled in. A new app's bank adds one line to the match and one to `IDS`.
pub fn json(id: &str) -> Option<&'static str> {
    Some(match id {
        _ => return None,
    })
}

/// Every id that has a bank.
pub const IDS: &[&str] = &[];
