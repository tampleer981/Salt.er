use std::time::{Duration, Instant};

/// The severity of a toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    /// Something worked.
    Success,
    /// Something failed.
    Error,
}

/// The transient message at the bottom of the flyout; it hides 2.4 s after the last one was shown.
#[derive(Default)]
pub struct Toast {
    message: String,
    error: bool,
    until: Option<Instant>,
}

impl Toast {
    /// How long a toast stays visible.
    pub const DURATION: Duration = Duration::from_millis(2400);

    /// Shows a message, replacing one that is still visible.
    pub fn show(&mut self, message: impl Into<String>, kind: ToastKind, now: Instant) {
        self.message = message.into();
        self.error = kind == ToastKind::Error;
        self.until = Some(now + Self::DURATION);
    }

    /// The current or last message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The severity of the current or last message.
    pub fn kind(&self) -> ToastKind {
        if self.error { ToastKind::Error } else { ToastKind::Success }
    }

    /// Whether the toast is visible.
    pub fn is_visible(&self, now: Instant) -> bool {
        self.until.is_some_and(|until| now < until)
    }

    /// When the toast hides, if it is visible.
    pub fn deadline(&self, now: Instant) -> Option<Instant> {
        self.until.filter(|until| now < *until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_after_2400_ms_and_restarts() {
        let mut toast = Toast::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert!(!toast.is_visible(start));
        toast.show("one", ToastKind::Success, start);
        assert!(toast.is_visible(at(2399)) && !toast.is_visible(at(2400)));
        toast.show("two", ToastKind::Error, at(2000));
        assert_eq!((toast.message(), toast.kind()), ("two", ToastKind::Error));
        assert!(toast.is_visible(at(4399)) && !toast.is_visible(at(4400)));
        assert_eq!(toast.deadline(at(2000)), Some(at(4400)));
        assert_eq!(toast.deadline(at(4400)), None);
    }
}
