//! One of the three formats, with what the provider does differently.

use std::sync::Arc;

use super::service::Service;
use crate::{
    models::{
        formats::{adjust, error, DataFormat},
        Adjustments, Bridge, ReplyDecoder, WireFailure, WireRequest,
    },
    protocol::{IntegrationName, ModelError, ModelInfo, ModelInput},
};

/// The bridge of every provider with a key.
pub struct KeyBridge {
    pub integration: IntegrationName,
    pub service: Arc<dyn Service>,
    pub format: DataFormat,
}

/// Headers that belong to a format.
pub fn format_headers(format: DataFormat) -> Option<(String, String)> {
    let is_messages = matches!(format, DataFormat::Messages(_));
    is_messages.then(|| ("anthropic-version".into(), "2023-06-01".into()))
}

impl Bridge for KeyBridge {
    fn request(
        &self,
        input: &ModelInput,
        info: &ModelInfo,
        adjustments: &Adjustments,
    ) -> Result<WireRequest, ModelError> {
        let mut body = self
            .format
            .body(input, info, adjustments, &self.integration)?;
        self.service.adapt(&mut body, input);
        let mut headers = self.service.headers(input);
        headers.extend(format_headers(self.format));
        let path = match self.format {
            DataFormat::Messages(_) => "/messages",
            DataFormat::Responses => "/responses",
            DataFormat::ChatCompletions => "/chat/completions",
        };
        Ok(WireRequest {
            url: format!("{}{path}", self.service.address()),
            headers,
            body: Some(body),
            starts_slowly: self.service.starts_slowly(),
        })
    }

    fn adjust(&self, failure: &WireFailure, adjustments: &Adjustments) -> Option<Adjustments> {
        adjust(failure, adjustments)
    }

    fn decoder(&self, info: &ModelInfo) -> Box<dyn ReplyDecoder> {
        self.format.decoder(&self.integration, info)
    }

    fn error(&self, failure: &WireFailure) -> ModelError {
        error(failure)
    }
}
