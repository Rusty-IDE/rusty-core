//! What Codex does differently from the Responses format.

use super::{headers, ADDRESS};
use crate::{
    models::{
        formats::{adjust, error, responses},
        Adjustments, Bridge, ReplyDecoder, WireFailure, WireRequest,
    },
    protocol::{IntegrationName, ModelError, ModelInfo, ModelInput},
};

/// The Responses format at the address of the subscription.
pub struct CodexBridge {
    integration: IntegrationName,
}

impl CodexBridge {
    pub fn new(integration: IntegrationName) -> Self {
        Self { integration }
    }
}

impl Bridge for CodexBridge {
    fn request(
        &self,
        input: &ModelInput,
        info: &ModelInfo,
        adjustments: &Adjustments,
    ) -> Result<WireRequest, ModelError> {
        let mut headers = headers();
        // The cache is found by these, not by the text alone.
        let conversation = input.cache_key.0.to_string();
        headers.push(("session_id".into(), conversation.clone()));
        headers.push(("conversation_id".into(), conversation));
        Ok(WireRequest {
            url: format!("{ADDRESS}/codex/responses"),
            headers,
            body: Some(responses::body(
                input,
                info,
                adjustments,
                &self.integration,
            )?),
            starts_slowly: false,
        })
    }

    fn adjust(&self, failure: &WireFailure, adjustments: &Adjustments) -> Option<Adjustments> {
        adjust(failure, adjustments)
    }

    fn decoder(&self, info: &ModelInfo) -> Box<dyn ReplyDecoder> {
        Box::new(responses::ResponsesDecoder::new(&self.integration, info))
    }

    fn error(&self, failure: &WireFailure) -> ModelError {
        error(failure)
    }
}
