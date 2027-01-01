//! What can be done on a page, one step after another.

use std::time::Duration;

use schemars::JsonSchema;
use serde::Deserialize;
use tokio::time::{sleep, Instant};

use super::{
    outline::{in_words, quoted},
    pages::{why, Pages},
};
use crate::tools::{Act, BrowserError, ElementId, ElementState, PageNode, PageTree, Reading};

/// How long to wait for something when the model does not say: what should be true now, and what it waits for.
const USUAL_WAITS: [Duration; 2] = [Duration::from_secs(5), Duration::from_secs(30)];

/// The longest wait of one step.
const LONGEST_WAIT: Duration = Duration::from_secs(120);

/// How often the page is looked at while waiting.
const LOOK: Duration = Duration::from_millis(250);

/// One step.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// What to do. `type` puts text in the place of what is in a field. `choose` takes an option of a plain list. `expect`
    /// checks that something is so, and `wait_for` is the same with more time.
    #[serde(rename = "do")]
    what: What,
    /// With what: a short name from the outline such as `e3`, or what it is and its name, such as `button "Save"`. Without it,
    /// `press` goes to what has the focus, `scroll` moves the page, and `expect` looks at all text of the page.
    on: Option<String>,
    /// For `type` the text, for `press` the key such as `Enter` or `Control+a`, for `choose` the option, and for `expect` the
    /// text that should be there.
    text: Option<String>,
    /// For `expect`: how it should be. `shown` when left out.
    is: Option<Should>,
    /// For `scroll` without `on`: how many pixels down. Less than 0 goes up.
    pixels: Option<i32>,
    /// For `expect` and `wait_for`: how long it may take. 5 and 30 when left out, and at most 120.
    seconds: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum What {
    Click,
    Type,
    Press,
    Choose,
    Hover,
    Scroll,
    Expect,
    WaitFor,
}

/// How something should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Should {
    Shown,
    Gone,
    Enabled,
    Disabled,
    Checked,
    Unchecked,
    Expanded,
    Collapsed,
    Selected,
    Focused,
}

/// Why a step was not done.
pub enum NotDone {
    /// The model can read why, and do something else.
    Because(String),
    /// There is no page to go on with.
    Browser(BrowserError),
}

impl NotDone {
    /// Why, for the user.
    pub fn why(&self) -> String {
        match self {
            Self::Because(text) => text.clone(),
            Self::Browser(error) => why(error),
        }
    }
}

impl From<String> for NotDone {
    fn from(why: String) -> Self {
        Self::Because(why)
    }
}

impl From<BrowserError> for NotDone {
    fn from(error: BrowserError) -> Self {
        match error {
            BrowserError::Failed(why) => Self::Because(why),
            other @ (BrowserError::NoPage | BrowserError::Cancelled | BrowserError::Refused(_)) => {
                Self::Browser(other)
            }
        }
    }
}

impl Step {
    /// Whether it says how something should be. Only that shows that the app did the right thing.
    pub fn checks(&self) -> bool {
        matches!(self.what, What::Expect | What::WaitFor)
    }

    /// The step in a few words.
    pub fn title(&self) -> String {
        let what = match self.what {
            What::Click => "click",
            What::Type => "type",
            What::Press => "press",
            What::Choose => "choose",
            What::Hover => "hover",
            What::Scroll => "scroll",
            What::Expect => "expect",
            What::WaitFor => "wait_for",
        };
        let on = self.on.as_ref().map(|on| format!(" {on}"));
        let text = self.text.as_ref().map(|text| format!(" {}", quoted(text)));
        let is = self.is.map(|is| format!(" {is:?}").to_lowercase());
        [Some(what.into()), on, text, is]
            .into_iter()
            .flatten()
            .collect()
    }

    /// Does it.
    pub async fn carry_out(&self, pages: &Pages) -> Result<(), NotDone> {
        let usual = match self.what {
            What::Expect => USUAL_WAITS[0],
            What::WaitFor => USUAL_WAITS[1],
            What::Click | What::Type | What::Press | What::Choose | What::Hover | What::Scroll => {
                let act = self.act(pages).await?;
                return Ok(pages.browser.act(act).await?);
            }
        };
        let longest = self.seconds.map_or(usual, Duration::from_secs);
        self.wait(longest.min(LONGEST_WAIT), pages).await
    }

    async fn act(&self, pages: &Pages) -> Result<Act, NotDone> {
        let element = match &self.on {
            Some(on) => {
                let tree = pages.look().await?;
                pages.find(on, &tree)?.element
            }
            None => None,
        };
        let on = || element.ok_or_else(|| "Say with what, in on.".to_owned());
        let text = || {
            let text = self.text.clone();
            text.ok_or_else(|| "This step needs text.".to_owned())
        };
        Ok(match self.what {
            What::Click => Act::Click(on()?),
            What::Hover => Act::Hover(on()?),
            What::Type => Act::Type {
                into: on()?,
                text: text()?,
            },
            What::Press => Act::Press {
                key: text()?,
                on: element,
            },
            What::Choose => Act::Choose {
                from: on()?,
                option: text()?,
            },
            What::Scroll | What::Expect | What::WaitFor => self.scroll(element)?,
        })
    }

    fn scroll(&self, to: Option<ElementId>) -> Result<Act, String> {
        match (to, self.pixels) {
            (Some(element), _) => Ok(Act::ScrollTo(element)),
            (None, Some(pixels)) => Ok(Act::ScrollBy(pixels)),
            (None, None) => Err("Say where to scroll, in on or pixels.".into()),
        }
    }

    /// Looks until it is as it should be.
    async fn wait(&self, longest: Duration, pages: &Pages) -> Result<(), NotDone> {
        if self.on.is_none() && self.text.is_none() {
            return Err("Say what should be there, in on or text.".to_owned().into());
        }
        let latest = Instant::now() + longest;
        loop {
            let why = match self.is_met(pages).await {
                Ok(()) => return Ok(()),
                // The page may just be loading.
                Err(NotDone::Because(why)) => why,
                Err(other @ NotDone::Browser(_)) => return Err(other),
            };
            if Instant::now() >= latest {
                let waited = longest.as_secs();
                return Err(format!("Not so after {waited} seconds. {why}").into());
            }
            sleep(LOOK).await;
        }
    }

    async fn is_met(&self, pages: &Pages) -> Result<(), NotDone> {
        let should = self.is.unwrap_or(Should::Shown);
        let Some(on) = &self.on else {
            let text = self.text.as_deref().unwrap_or_default();
            let all = pages.browser.read(Reading::Text).await?;
            return Ok(text_is(text, &all, should)?);
        };
        let tree: PageTree = pages.look().await?;
        match (pages.find(on, &tree), should) {
            (Err(_), Should::Gone) => Ok(()),
            (Err(why), _) => Err(why.into()),
            (Ok(_), Should::Gone) => Err(format!("{on} is still there.").into()),
            (Ok(node), _) => Ok(is_as_it_should(node, should, self.text.as_deref())?),
        }
    }
}

fn text_is(text: &str, all: &str, should: Should) -> Result<(), String> {
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let is_there = words(all).contains(&words(text));
    match (should, is_there) {
        (Should::Shown, true) | (Should::Gone, false) => Ok(()),
        (Should::Shown, false) => Err(format!("There is no text {text:?}.")),
        (Should::Gone, true) => Err(format!("The text {text:?} is still there.")),
        _ => Err("Only something named in on can be that. A text is shown or gone.".into()),
    }
}

fn is_as_it_should(node: &PageNode, should: Should, text: Option<&str>) -> Result<(), String> {
    let has = |state| node.states.contains(&state);
    let is_so = match should {
        Should::Shown => true,
        Should::Gone => false,
        Should::Enabled => !has(ElementState::Disabled),
        Should::Disabled => has(ElementState::Disabled),
        Should::Checked => has(ElementState::Checked) || has(ElementState::Pressed),
        Should::Unchecked => !has(ElementState::Checked) && !has(ElementState::Pressed),
        Should::Expanded => has(ElementState::Expanded),
        Should::Collapsed => !has(ElementState::Expanded),
        Should::Selected => has(ElementState::Selected),
        Should::Focused => has(ElementState::Focused),
    };
    if !is_so {
        let states: Vec<_> = node.states.iter().map(|state| in_words(*state)).collect();
        let states = if states.is_empty() {
            "nothing special".into()
        } else {
            states.join(", ")
        };
        return Err(format!("It is {states}."));
    }
    match text {
        Some(text) if !says(node, text) => {
            let value = node.value.as_deref().unwrap_or(&node.name);
            Err(format!(
                "It does not have this text, but {}.",
                quoted(value)
            ))
        }
        _ => Ok(()),
    }
}

/// Whether the text is in it or in something inside it.
fn says(node: &PageNode, text: &str) -> bool {
    let value = node.value.as_deref().unwrap_or_default();
    // A field that should be empty is.
    if text.is_empty() {
        return value.is_empty();
    }
    node.name.contains(text)
        || value.contains(text)
        || node.children.iter().any(|child| says(child, text))
}
