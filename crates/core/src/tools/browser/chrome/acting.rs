//! Does what a user would do with the mouse and the keyboard.

use serde_json::{json, Value};

use super::{keys::key, window::Window};
use crate::tools::{Act, BrowserError, ElementId};

/// The one script that runs in pages. Real clicks and keys are sent by Chrome itself, so the page cannot tell them from a user's.
const IN_PAGE: &str = include_str!("in_page.js");

impl Window {
    /// Does it, without waiting for what the page does then.
    pub(super) async fn act(&self, act: Act) -> Result<(), BrowserError> {
        match act {
            Act::Click(element) => {
                let place = self.in_page(element, "click", "").await?;
                self.mouse("mouseMoved", &place).await?;
                self.mouse("mousePressed", &place).await?;
                self.mouse("mouseReleased", &place).await
            }
            Act::Hover(element) => {
                let place = self.in_page(element, "hover", "").await?;
                self.mouse("mouseMoved", &place).await
            }
            Act::Type { into, text } => self.fill(into, &text).await,
            Act::Press { key: name, on } => {
                let pressed = key(&name).map_err(BrowserError::Failed)?;
                if let Some(element) = on {
                    self.in_page(element, "focus", "").await?;
                }
                self.press(pressed).await
            }
            Act::Choose { from, option } => {
                self.in_page(from, "choose", &option).await?;
                Ok(())
            }
            Act::ScrollTo(element) => {
                self.in_page(element, "scroll", "").await?;
                Ok(())
            }
            Act::ScrollBy(pixels) => self.scroll(pixels).await,
            Act::AnswerDialogs { yes } => {
                self.watched.state().say_yes = yes;
                Ok(())
            }
        }
    }

    /// Everything about an element, in words.
    pub(super) async fn describe(&self, element: ElementId) -> Result<String, BrowserError> {
        let answer = self.in_page(element, "describe", "").await?;
        Ok(answer["text"].as_str().unwrap_or_default().into())
    }

    /// Runs the script for an element. What it cannot do is an error.
    pub(super) async fn in_page(
        &self,
        element: ElementId,
        what: &str,
        text: &str,
    ) -> Result<Value, BrowserError> {
        let with = json!({ "backendNodeId": element.0 });
        let found = self.ask("DOM.resolveNode", with).await;
        let found = found.map_err(|why| match why {
            BrowserError::Failed(_) => {
                BrowserError::Failed("It is not on the page any more.".into())
            }
            other @ (BrowserError::NoPage | BrowserError::Cancelled | BrowserError::Refused(_)) => {
                other
            }
        })?;
        let call = json!({
            "functionDeclaration": IN_PAGE,
            "objectId": found["object"]["objectId"],
            "arguments": [{ "value": what }, { "value": text }],
            "returnByValue": true,
        });
        let mut answer = self.ask("Runtime.callFunctionOn", call).await?;
        if let Some(why) = answer["exceptionDetails"]["exception"]["description"].as_str() {
            return Err(BrowserError::Failed(why.into()));
        }
        let answer = answer["result"]["value"].take();
        match answer["why"].as_str() {
            Some(why) => Err(BrowserError::Failed(why.into())),
            None => Ok(answer),
        }
    }

    async fn mouse(&self, what: &str, place: &Value) -> Result<(), BrowserError> {
        let mut with = json!({ "type": what, "x": place["x"], "y": place["y"] });
        if what != "mouseMoved" {
            with["button"] = "left".into();
            with["clickCount"] = 1.into();
        }
        self.ask("Input.dispatchMouseEvent", with).await.map(drop)
    }

    async fn fill(&self, field: ElementId, text: &str) -> Result<(), BrowserError> {
        let answer = self.in_page(field, "type", text).await?;
        if answer["done"] == true {
            return Ok(());
        }
        if text.is_empty() {
            let delete = key("Delete").map_err(BrowserError::Failed)?;
            return self.press(delete).await;
        }
        let with = json!({ "text": text });
        self.ask("Input.insertText", with).await.map(drop)
    }

    async fn press(&self, mut pressed: Value) -> Result<(), BrowserError> {
        let types = pressed["text"].is_string();
        pressed["type"] = if types { "keyDown" } else { "rawKeyDown" }.into();
        self.ask("Input.dispatchKeyEvent", pressed.clone()).await?;
        pressed["type"] = "keyUp".into();
        if let Some(fields) = pressed.as_object_mut() {
            fields.remove("text");
        }
        self.ask("Input.dispatchKeyEvent", pressed).await.map(drop)
    }

    /// Turns the wheel in the middle of the page.
    async fn scroll(&self, pixels: i32) -> Result<(), BrowserError> {
        let showing = self.showing();
        let with = json!({
            "type": "mouseWheel",
            "x": showing.width / 2,
            "y": showing.height / 2,
            "deltaX": 0,
            "deltaY": pixels,
        });
        self.ask("Input.dispatchMouseEvent", with).await.map(drop)
    }
}
