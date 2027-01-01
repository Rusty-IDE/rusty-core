//! What many runs of one command show.

use std::time::{Duration, Instant};

use crate::{
    protocol::{Fact, RunScope, ToolOutcome},
    tools::built_in::{running::AnsweredCommand, shape::shape},
};

/// The most different failures that are shown.
const SHOWN: usize = 3;

/// How sure it should be that something was corrected: 95 %.
const DOUBT: f64 = 0.05;

/// The runs of one command.
pub(super) struct Runs {
    command: AnsweredCommand,
    /// How long those took that passed.
    passed: Vec<Duration>,
    failures: Vec<Failure>,
}

/// One kind of failure.
struct Failure {
    /// What its output looks like without its numbers.
    shape: String,
    /// What the model reads of it.
    text: String,
    exit: Option<i32>,
    first_run: u32,
    times: usize,
}

impl Runs {
    pub fn new(command: AnsweredCommand) -> Self {
        Self {
            command,
            passed: Vec::new(),
            failures: Vec::new(),
        }
    }

    pub fn name(&self) -> String {
        self.command.name()
    }

    /// Runs it once more. Run 0 only warms up. An outcome when nothing can come of more runs.
    pub async fn run_once(&mut self, number: u32, scope: &RunScope) -> Result<(), ToolOutcome> {
        let start = Instant::now();
        let outcome = self.command.answer(scope).await;
        let took = start.elapsed();
        let exit = outcome.facts().iter().find_map(|fact| {
            if let Fact::CommandRan { exit, .. } = fact {
                Some(*exit)
            } else {
                None
            }
        });
        let (Some(exit), ToolOutcome::Done { text, .. } | ToolOutcome::Failed { text, .. }) =
            (exit, &outcome)
        else {
            return Err(outcome);
        };
        if exit == Some(0) {
            self.passed.extend((number > 0).then_some(took));
            return Ok(());
        }
        let shape = shape(text);
        let same = self.failures.iter_mut().find(|known| known.shape == shape);
        match same {
            Some(known) => known.times += 1,
            None => self.failures.push(Failure {
                shape,
                text: text.clone(),
                exit,
                first_run: number,
                times: 1,
            }),
        }
        Ok(())
    }

    pub fn have_failed(&self) -> bool {
        !self.failures.is_empty()
    }

    /// How the command ended, for the checks of the run. One failure counts more than all that passed.
    pub fn fact(&self) -> Fact {
        Fact::CommandRan {
            command: self.name(),
            exit: self
                .failures
                .first()
                .map_or(Some(0), |failure| failure.exit),
        }
    }

    /// What the model reads.
    pub fn text(&self) -> String {
        let failed: usize = self.failures.iter().map(|failure| failure.times).sum();
        let all = self.passed.len() + failed;
        let mut parts = vec![format!(
            "{}: {} of {all} runs passed, {failed} failed.",
            self.name(),
            self.passed.len()
        )];
        if let Some([fastest, middle, slowest]) = self.spread() {
            parts.push(format!(
                "A run that passed took {middle:.2?}, the fastest {fastest:.2?} and the slowest {slowest:.2?}."
            ));
        }
        parts.push(what_it_proves(failed, all));
        for (number, failure) in (1..).zip(&self.failures).take(SHOWN) {
            parts.push(format!(
                "\nFailure {number}, {} times, first in run {}:\n{}",
                failure.times, failure.first_run, failure.text
            ));
        }
        if self.failures.len() > SHOWN {
            let more = self.failures.len() - SHOWN;
            parts.push(format!("\n[{more} more kinds of failure]"));
        }
        parts.join("\n")
    }

    /// The fastest, the middle and the slowest time.
    fn spread(&self) -> Option<[Duration; 3]> {
        let times = self.sorted();
        let (fastest, slowest) = (times.first()?, times.last()?);
        Some([*fastest, times[times.len() / 2], *slowest])
    }

    fn sorted(&self) -> Vec<Duration> {
        let mut times = self.passed.clone();
        times.sort();
        times
    }
}

/// What can be said after this many failures, so that nobody takes luck for a correction.
fn what_it_proves(failed: usize, all: usize) -> String {
    let (failures, runs) = (failed as f64, all as f64);
    if failed == all {
        return "It always fails, so repeating it is not needed.".into();
    }
    if failed == 0 {
        // The chance that something with this rate never shows in so many runs is 5 %.
        let hidden = 100.0 * (1.0 - DOUBT.powf(1.0 / runs));
        return format!("What fails in less than {hidden:.0} of 100 runs may not have shown.");
    }
    let needed = DOUBT.ln() / (1.0 - failures / runs).ln();
    format!(
        "After a correction, {:.0} runs in a row have to pass before you can believe it.",
        needed.ceil()
    )
}

/// Which of the two is faster. `None` when one of them never passed.
pub(super) fn compared(one: &Runs, other: &Runs) -> Option<String> {
    let [_, middle, _] = one.spread()?;
    let [_, other_middle, _] = other.spread()?;
    let (faster, slower) = if middle <= other_middle {
        (one, other)
    } else {
        (other, one)
    };
    let (quick, slow) = (faster.sorted(), slower.sorted());
    // Three of four runs of the one are faster than three of four of the other.
    let is_clear = quick[(quick.len() * 3 / 4).min(quick.len() - 1)] < slow[slow.len() / 4];
    let times = middle.max(other_middle).as_secs_f64() / middle.min(other_middle).as_secs_f64();
    Some(if is_clear {
        format!("{} is {times:.2} times as fast.", faster.name())
    } else {
        "The times overlap, so no difference is proven. More runs, or a larger input, may show one."
            .into()
    })
}
