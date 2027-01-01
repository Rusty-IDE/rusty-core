//! Whether the run tried out what it changed.

use async_trait::async_trait;

use crate::{
    protocol::{AppTriedBy, CheckName, CheckResult, Fact, RunScope, WorkspacePath},
    run::{FinishCheck, WorkDone},
};

/// The name of the check, for requests that ask for it.
pub const WORK_TESTED: &str = "work_tested";

/// Files that no test can say anything about.
const NOT_CODE: [&str; 17] = [
    "md", "mdx", "txt", "rst", "adoc", "lock", "yml", "yaml", "png", "jpg", "jpeg", "gif", "ico",
    "webp", "pdf", "csv", "log",
];

/// Files that decide how a page looks or what a user can do on it.
const SEEN_ON_PAGES: [&str; 17] = [
    "html", "htm", "css", "scss", "sass", "less", "tsx", "jsx", "vue", "svelte", "astro", "erb",
    "ejs", "hbs", "twig", "cshtml", "razor",
];

/// Words in the command of a test run.
const TEST_WORDS: [&str; 12] = [
    "test",
    "tests",
    "pytest",
    "jest",
    "vitest",
    "nextest",
    "rspec",
    "phpunit",
    "playwright",
    "cypress",
    "ctest",
    "tox",
];

/// Programs that only handle files, also when those are tests.
const HANDLE_FILES: [&str; 13] = [
    "git", "cat", "ls", "grep", "rg", "rm", "cp", "mv", "mkdir", "touch", "sed", "find", "head",
];

/// Whether this run can open pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PagesCanOpen {
    /// There is a browser.
    Yes,
    /// There is none, or the run may not use it.
    No,
}

/// Passes when the run tested its code after the last change of it, and looked at the app in the browser after the last change
/// of a page. Applies only when code changed.
///
/// A project check called `test`, a command that runs tests, and trying the app all count as a test. Whether the tests are
/// good is not its business, and a test that failed is that of `no_failed_check`.
///
/// It sends the agent back only once, because some things cannot be tried here. Then the agent says so, and the user reads that
/// it was not tested.
///
/// Known weaknesses: a file that a command changed is not noticed. What a user sees is guessed from the kind of the file, and the
/// windows of desktop apps are not pages, so for those the tests are enough.
pub struct WorkTested {
    name: CheckName,
    pages: PagesCanOpen,
}

impl WorkTested {
    /// Made for each run, because only some can open pages.
    pub fn new(pages: PagesCanOpen) -> Self {
        Self {
            name: CheckName(WORK_TESTED.into()),
            pages,
        }
    }
}

#[async_trait]
impl FinishCheck for WorkTested {
    fn name(&self) -> &CheckName {
        &self.name
    }

    fn sends_back_once(&self) -> bool {
        true
    }

    fn applies(&self, work: &WorkDone<'_>) -> bool {
        work.facts.iter().any(|fact| changed(fact, is_code))
    }

    async fn check(&self, work: &WorkDone<'_>, _: &RunScope) -> CheckResult {
        let last = |fits: &dyn Fn(&Fact) -> bool| work.facts.iter().rposition(fits);
        // Nothing at all comes before everything.
        let is_untested = last(&|fact| changed(fact, is_code)) > last(&is_test);
        let is_unseen = self.pages == PagesCanOpen::Yes
            && last(&|fact| changed(fact, is_seen)) > last(&is_page_tried);
        let mut missing = Vec::new();
        if is_untested {
            missing.push(
                "- You changed code after you last tested it, or never tested it. Run the tests that cover it with \
                 run_check, and write them when there are none. When it is a server, also try it with run_app.",
            );
        }
        if is_unseen {
            missing.push(
                "- You changed what a user sees, and did not try it since. Start the app with run_app, open the page with \
                 open_page, and do with use_page what a user would do, with expect for what should be there afterwards. \
                 When the looks changed, take a picture with look_at_page.",
            );
        }
        if missing.is_empty() {
            return CheckResult::Passed;
        }
        CheckResult::NotFinished {
            text: format!(
                "Your work is not tested:\n{}\nCorrect what you find. If something cannot be tested here, say in your answer \
                 what, why, and what the user should try. You are told this only once.",
                missing.join("\n")
            ),
        }
    }
}

fn changed(fact: &Fact, fits: fn(&WorkspacePath) -> bool) -> bool {
    if let Fact::FileChanged { path, .. } | Fact::FileDeleted { path } = fact {
        fits(path)
    } else {
        false
    }
}

/// The ending of its name, in small letters. Empty for one without.
fn ending(path: &WorkspacePath) -> String {
    let name = path.as_str().rsplit('/').next().unwrap_or_default();
    // A name that begins with the only dot, such as `.gitignore`, is a setting.
    let ending = name.rsplit_once('.').map(|(_, ending)| ending);
    ending.unwrap_or_default().to_lowercase()
}

fn is_code(path: &WorkspacePath) -> bool {
    let ending = ending(path);
    let is_setting = path.as_str().starts_with(".rusty/") || ending.ends_with("ignore");
    !is_setting && !ending.is_empty() && !NOT_CODE.contains(&ending.as_str())
}

/// The tests of a page are not on it.
fn is_seen(path: &WorkspacePath) -> bool {
    let name = path.as_str().to_lowercase();
    let is_test = ["test", "spec", "stories"]
        .iter()
        .any(|part| name.contains(&format!(".{part}.")));
    !is_test && SEEN_ON_PAGES.contains(&ending(path).as_str())
}

fn is_test(fact: &Fact) -> bool {
    if let Fact::CommandRan { command, exit } = fact {
        return *exit == Some(0) && runs_tests(command);
    }
    let is_check = matches!(fact, Fact::CheckRan { name, .. } if name == "test");
    is_check || matches!(fact, Fact::AppTried { .. })
}

fn is_page_tried(fact: &Fact) -> bool {
    matches!(
        fact,
        Fact::AppTried {
            by: AppTriedBy::Page | AppTriedBy::Window
        }
    )
}

fn runs_tests(command: &str) -> bool {
    let program = command.split_whitespace().next().unwrap_or_default();
    let mut words = command.split(|letter: char| !letter.is_alphanumeric());
    !HANDLE_FILES.contains(&program) && words.any(|word| TEST_WORDS.contains(&word))
}
