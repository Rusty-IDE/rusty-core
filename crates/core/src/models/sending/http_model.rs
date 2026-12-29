//! A model reached over HTTP.

use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;

use super::draft::Draft;
use crate::models::{Adjustments, Bridge, SignIn, Transport, WireFailure, WireFrames};
use crate::protocol::{
    CredentialName, LiveEvent, Model, ModelError, ModelInfo, ModelInput, Reply, RunScope,
};

/// Joins a bridge and a transport into a [`Model`], so no integration has to write the sending itself.
///
/// When the provider refuses a setting, it asks the bridge for an adjustment and sends the input once more. This is
/// not a retry: nothing was shown yet. It keeps the adjustment for its later calls.
///
/// Known weakness: it lives as long as a run, so the next run may be refused once again.
pub struct HttpModel {
    info: ModelInfo,
    bridge: Arc<dyn Bridge>,
    transport: Arc<dyn Transport>,
    sign_in: Arc<dyn SignIn>,
    credential: CredentialName,
    adjustments: Mutex<Adjustments>,
}

impl HttpModel {
    /// Joins the parts. Uses no network.
    pub fn new(
        info: ModelInfo,
        bridge: Arc<dyn Bridge>,
        transport: Arc<dyn Transport>,
        sign_in: Arc<dyn SignIn>,
        credential: CredentialName,
    ) -> Self {
        Self {
            info,
            bridge,
            transport,
            sign_in,
            credential,
            adjustments: Mutex::default(),
        }
    }

    async fn send(
        &self,
        input: &ModelInput,
        scope: &RunScope,
    ) -> Result<Box<dyn WireFrames>, ModelError> {
        loop {
            let adjustments = self.adjustments();
            let request = self.bridge.request(input, &self.info, &adjustments)?;
            let headers = tokio::select! {
                () = scope.cancel.cancelled() => return Err(ModelError::Cancelled),
                headers = self.sign_in.headers(&self.credential) => headers?,
            };
            let failure = match self.transport.send(request, &headers, scope).await {
                Ok(frames) => return Ok(frames),
                Err(failure) => failure,
            };
            let better = self.bridge.adjust(&failure, &adjustments);
            let better = better.ok_or_else(|| self.bridge.error(&failure))?;
            *self
                .adjustments
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = better;
        }
    }

    fn adjustments(&self) -> Adjustments {
        let adjustments = self.adjustments.lock();
        adjustments.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

#[async_trait]
impl Model for HttpModel {
    fn info(&self) -> &ModelInfo {
        &self.info
    }

    async fn reply(&self, input: &ModelInput, scope: &RunScope) -> Result<Reply, ModelError> {
        let mut frames = self.send(input, scope).await?;
        let mut decoder = self.bridge.decoder(&self.info);
        let mut draft = Draft::default();
        while let Some(frame) = frames.next().await {
            let frame = match frame {
                Ok(frame) => frame,
                Err(WireFailure::Cancelled) => {
                    return draft.stopped().ok_or(ModelError::Cancelled);
                }
                Err(failure) => return Err(self.bridge.error(&failure)),
            };
            for event in decoder.feed(&frame)? {
                draft.add(&event);
                scope.live.send(LiveEvent::Reply(event));
            }
        }
        Ok(draft.finish(decoder.finish()?))
    }
}
