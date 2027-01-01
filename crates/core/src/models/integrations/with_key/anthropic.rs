//! Anthropic.

use serde_json::Value;

use super::service::{listed, Service, USUAL_EFFORTS};
use crate::{
    models::formats::{messages::ClaudeThinking, DataFormat},
    protocol::{Effort, ModelInfo},
};

pub struct Anthropic;

impl Service for Anthropic {
    fn address(&self) -> &str {
        "https://api.anthropic.com/v1"
    }

    fn list_format(&self) -> DataFormat {
        DataFormat::Messages(ClaudeThinking::Adaptive)
    }

    /// Without a number it gives only twenty.
    fn list_path(&self) -> &str {
        "/models?limit=1000"
    }

    fn read(&self, entry: &Value) -> Option<ModelInfo> {
        let (window, longest) = (&entry["max_input_tokens"], &entry["max_tokens"]);
        let mut info = listed(entry, &entry["display_name"], window, longest);
        let can = &entry["capabilities"];
        let has = |ability: &Value| ability["supported"] == true;
        let mut thinking = ClaudeThinking::Adaptive;
        if can.is_object() {
            info.can.think = has(&can["thinking"]);
            info.can.see_pictures = has(&can["image_input"]);
            info.can.answer_in_json = has(&can["structured_outputs"]);
            if !has(&can["thinking"]["types"]["adaptive"]) {
                thinking = ClaudeThinking::Budget;
            }
            let all = USUAL_EFFORTS
                .into_iter()
                .chain([Effort::ExtraHigh, Effort::Max]);
            info.efforts = all
                .filter(|effort| has(&can["effort"][effort.name()]))
                .collect();
        } else {
            // Every model it still offers can think and see.
            info.can.think = true;
            info.can.see_pictures = true;
        }
        // The size of a budget follows from the effort, so these models have efforts for us.
        if info.can.think && info.efforts.is_empty() {
            info.efforts = USUAL_EFFORTS.into();
        }
        info.route = Some(DataFormat::Messages(thinking).name().into());
        Some(info)
    }
}
