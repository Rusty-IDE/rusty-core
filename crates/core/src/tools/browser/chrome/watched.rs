//! What is known about the page without asking for it.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use tokio::time::{sleep, Instant};

use crate::tools::{LogKind, LogLine};

/// How many lines are kept. A page can print for ever.
const KEPT: usize = 1_000;

/// The longest line that is kept, in letters.
const LONGEST_LINE: usize = 2_000;

/// How long nothing may be loading before the page counts as settled. Scripts often need a moment before they ask for more.
const QUIET: Duration = Duration::from_millis(300);

/// How often that is looked at.
const LOOK: Duration = Duration::from_millis(50);

/// A request that is not over.
pub struct OpenRequest {
    pub title: String,
    pub began: Instant,
    /// The status, once it is known.
    pub status: Option<u64>,
}

/// What happened on the page, and what it may do. Shared by who listens to Chrome and who sends it commands.
pub struct Watched(Mutex<State>);

pub struct State {
    /// The page we show. Other ones are closed.
    pub target: Option<String>,
    /// The ports that pages may come from.
    pub ports: HashSet<u16>,
    /// What to answer when the page asks something.
    pub say_yes: bool,
    pub requests: HashMap<String, OpenRequest>,
    last_change: Instant,
    log: VecDeque<LogLine>,
    next: u64,
}

impl Default for Watched {
    fn default() -> Self {
        Self(Mutex::new(State {
            target: None,
            ports: HashSet::new(),
            say_yes: false,
            requests: HashMap::new(),
            last_change: Instant::now(),
            log: VecDeque::new(),
            next: 1,
        }))
    }
}

impl Watched {
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn log(&self, after: u64) -> Vec<LogLine> {
        let state = self.state();
        let new = state.log.iter().filter(|line| line.number > after);
        new.cloned().collect()
    }

    /// Waits until nothing was loading for a moment, at most this long. Some pages never stop loading.
    pub async fn settled(&self, longest: Duration) {
        let latest = Instant::now() + longest;
        self.state().touch();
        loop {
            sleep(LOOK).await;
            let now = Instant::now();
            let state = self.state();
            let quiet = state.requests.is_empty() && now - state.last_change >= QUIET;
            if quiet || now >= latest {
                return;
            }
        }
    }
}

impl State {
    /// Something is going on, so the page has not settled.
    pub fn touch(&mut self) {
        self.last_change = Instant::now();
    }

    pub fn add(&mut self, kind: LogKind, text: &str) {
        let mut line: String = text.chars().take(LONGEST_LINE).collect();
        if line.len() < text.len() {
            line += " […]";
        }
        self.log.push_back(LogLine {
            number: self.next,
            kind,
            text: line,
        });
        self.next += 1;
        if self.log.len() > KEPT {
            self.log.pop_front();
        }
    }
}
