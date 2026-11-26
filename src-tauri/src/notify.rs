use crate::model::AgentStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyKind {
    NeedsInput,
    Finished,
}

pub fn decide(prev: AgentStatus, next: AgentStatus) -> Option<NotifyKind> {
    use AgentStatus::*;
    if next == Blocked && prev != Blocked {
        Some(NotifyKind::NeedsInput)
    } else if prev == Working && matches!(next, Idle | Done) {
        Some(NotifyKind::Finished)
    } else {
        None
    }
}

pub fn suppress(window_focused: bool, pane_visible: bool) -> bool {
    window_focused && pane_visible
}

pub fn notification_text(kind: NotifyKind, session: &str, space: &str, desc: &str) -> (String, String) {
    let title = match kind {
        NotifyKind::NeedsInput => "Agent butuh kamu",
        NotifyKind::Finished => "Agent selesai",
    };
    (title.to_string(), format!("{session} › {space}\n{desc}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules() {
        use AgentStatus::*;
        assert_eq!(decide(Working, Blocked), Some(NotifyKind::NeedsInput));
        assert_eq!(decide(Blocked, Blocked), None);
        assert_eq!(decide(Working, Done), Some(NotifyKind::Finished));
        assert_eq!(decide(Idle, Done), None);
        assert!(suppress(true, true));
        assert!(!suppress(true, false));
        assert!(!suppress(false, true));
    }

    #[test]
    fn text() {
        let (t, b) = notification_text(NotifyKind::NeedsInput, "s", "sp", "d");
        assert_eq!(t, "Agent butuh kamu");
        assert_eq!(b, "s › sp\nd");
        let (t, _) = notification_text(NotifyKind::Finished, "s", "sp", "d");
        assert_eq!(t, "Agent selesai");
    }
}
