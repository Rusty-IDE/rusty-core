//! The parts of a long text that a request is about. Files and web pages are read this way.

use std::sync::Arc;

use super::{
    line_range::{fit, Fitted, LineRange},
    smart_read::{ask_for_lines, lines_with_words, MOST_CHOSEN},
};
use crate::protocol::{Model, RunScope};

/// The most lines when nobody could choose better. A text with at most this many needs no choice.
pub(super) const WHOLE: usize = 300;

/// The most lines of a web page. It is wide, and much of it is not about the question.
const MOST_QUOTED: usize = 150;

/// Which lines to show.
pub(super) struct Choice {
    pub lines: Fitted,
    /// What the model should know about them.
    pub note: Option<String>,
}

impl Choice {
    pub fn plain(lines: Fitted) -> Self {
        Self { lines, note: None }
    }
}

/// Asks the small model, and looks for the words of the request when it does not help. `origin` is where the text is from.
pub(super) async fn choose_parts(
    small_model: Option<&Arc<dyn Model>>,
    origin: &str,
    request: &str,
    lines: &[&str],
    scope: &RunScope,
) -> Choice {
    let mut problem = String::new();
    if let Some(model) = small_model {
        match ask_for_lines(model.as_ref(), origin, request, lines, scope).await {
            Ok(chosen) => return Choice::plain(fit(chosen, lines.len(), MOST_CHOSEN)),
            Err(why) => problem = format!("The small model did not help: {why}. "),
        }
    }
    choose_by_words(request, lines, &problem)
}

/// The lines around the words of a request, or the first ones. `problem` says why there is nothing better.
pub(super) fn choose_by_words(request: &str, lines: &[&str], problem: &str) -> Choice {
    let total = lines.len();
    let around = fit(lines_with_words(request, lines), total, WHOLE);
    let (lines, what) = if around.shown.is_empty() {
        let what = "No word of the request is in the text, so these are the first lines.";
        (first_lines(total), what)
    } else {
        (around, "These lines have words of the request.")
    };
    Choice {
        lines,
        note: Some(format!("{problem}{what}")),
    }
}

pub(super) fn first_lines(total: usize) -> Fitted {
    fit(vec![LineRange { from: 1, to: total }], total, WHOLE)
}

/// These parts word for word, each below the numbers of its lines.
pub(super) fn quoted(shown: &[LineRange], lines: &[&str]) -> Vec<String> {
    let part = |range: &LineRange| {
        let heading = format!("[lines {}-{}]", range.from, range.to);
        let own = lines[range.from - 1..range.to].iter();
        std::iter::once(heading).chain(own.map(|line| (*line).into()))
    };
    shown.iter().flat_map(part).collect()
}

/// What a page says about a request, word for word, so that nothing in it is made up.
pub(crate) async fn quote_parts(
    small_model: Option<&Arc<dyn Model>>,
    origin: &str,
    request: &str,
    page: &str,
    scope: &RunScope,
) -> String {
    let lines: Vec<_> = page.lines().collect();
    let Choice { lines: found, note } =
        choose_parts(small_model, origin, request, &lines, scope).await;
    let found = fit(found.shown, lines.len(), MOST_QUOTED);
    let mut parts = quoted(&found.shown, &lines);
    parts.extend(note.map(|note| format!("[{note}]")));
    parts.join("\n")
}
