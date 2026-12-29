//! The current time, behind a trait so that tests can choose it.

/// A moment in time, in UTC.
pub type Timestamp = chrono::DateTime<chrono::Utc>;

/// Tells the time.
///
/// Implementations: [`SystemClock`], one for each run that stands still while the user is asked, and fixed clocks for tests.
pub trait Clock: Send + Sync {
    /// The current time.
    fn now(&self) -> Timestamp;
}

/// The clock of the computer.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        chrono::Utc::now()
    }
}
