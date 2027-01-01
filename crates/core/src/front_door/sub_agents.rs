//! Starts sub-agents, which are runs like any other.

use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::Semaphore;
use uuid::Uuid;

use super::{
    connections::Connections,
    parts::CoreParts,
    pick_model::picked_in,
    run_clock::RunClock,
    start_run::prepare,
    working_run::{broken, work},
    StartError,
};
use crate::{
    gate::ParentRun,
    protocol::{
        AgentAnswer, AgentNotStarted, Clock, ContextDraft, ContextName, ConversationId, Limits,
        MessagePart, ModelChoice, ModelRef, Reason, RunEvent, RunId, RunOutcome, RunScope,
        SavedEvent, Sequence, StoreError, SubAgents, UsageMeter, UserMessage,
    },
    recipe::{Recipe, RecipeBuilder, WantedTools},
    run::{what_is_left, RunEnd},
    tools::{LastingJobs, Workspace},
};

/// How many work at the same time. The others wait for a place.
const AT_ONCE: usize = 4;

/// How often one may ask its model. One that finds nothing would go on for ever otherwise.
const MOST_TURNS: u32 = 40;

/// What a sub-agent takes over from the run that starts it.
pub(super) struct TakenOver {
    pub parent: ParentRun,
    /// The same files, so that it sees the drafts of virtual mode.
    pub workspace: Workspace,
}

/// The sub-agents of one run.
pub(super) struct StartedAgents {
    core: Arc<CoreParts>,
    /// What the run itself was asked. Its sub-agents use the same models.
    request: Recipe,
    workspace: Workspace,
    clock: Arc<RunClock>,
    /// What they used, for the limits of the run.
    used: Arc<UsageMeter>,
    places: Semaphore,
}

impl StartedAgents {
    pub fn of_run(
        request: &Recipe,
        workspace: &Workspace,
        connections: &Connections,
        core: &Arc<CoreParts>,
    ) -> Arc<dyn SubAgents> {
        Arc::new(Self {
            core: core.clone(),
            request: request.clone(),
            workspace: workspace.clone(),
            clock: connections.clock.clone(),
            used: connections.used_by_agents.clone(),
            places: Semaphore::new(AT_ONCE),
        })
    }

    /// Waits for a place, and for the answer. `model` is another one than that of the run.
    async fn answer(
        &self,
        task: String,
        model: Option<&ModelRef>,
        scope: &RunScope,
    ) -> Result<AgentAnswer, AgentNotStarted> {
        let _place = self.places.acquire().await;
        if scope.cancel.is_cancelled() {
            return Ok(AgentAnswer {
                outcome: RunOutcome::Cancelled,
                text: String::new(),
            });
        }
        let end = self.start(task, model, scope).await.map_err(not_started)?;
        Ok(AgentAnswer {
            outcome: end.outcome,
            text: end.answer,
        })
    }

    async fn start(
        &self,
        task: String,
        model: Option<&ModelRef>,
        scope: &RunScope,
    ) -> Result<RunEnd, StartError> {
        let events = self.core.events.read(scope.run, Sequence(0)).await?;
        let models = match model {
            Some(model) => ModelChoice::One(model.clone()),
            None => self.models(&events),
        };
        let request = self.request_for(task.clone(), scope.run, models);
        let taken_over = TakenOver {
            parent: self.parent(&events)?,
            workspace: self.workspace.clone(),
        };
        // It is stopped with the call that started it, and its clock stands still when that of the run does.
        let cancel = scope.cancel.child_token();
        let connections = Connections::stopped_by(
            cancel,
            request.conversation,
            self.clock.clone(),
            // It only reads, so it starts none.
            LastingJobs::default(),
        );
        let (run, conversation) = (connections.scope.run, request.conversation);
        let prepared = prepare(request, Some(taken_over), connections, &self.core);
        let (ready, lease, _) = prepared.await?;
        let started = RunEvent::AgentStarted {
            call: scope.call.clone(),
            run,
            conversation,
            task,
        };
        self.tell(started, scope).await;
        // A task of its own, so that it can clean up when nobody waits for it any more.
        let end = tokio::spawn(work(ready, lease, self.core.clone())).await;
        let end = end.unwrap_or_else(|_| broken());
        self.used.add(&end.used);
        let finished = RunEvent::AgentFinished {
            run,
            outcome: end.outcome.clone(),
            usage: end.used.clone(),
        };
        self.tell(finished, scope).await;
        Ok(end)
    }

    /// The model that works on the run, also when Auto picked it.
    fn models(&self, events: &[SavedEvent]) -> ModelChoice {
        let picked = picked_in(events).map(|pick| ModelChoice::One(pick.model.clone()));
        picked.unwrap_or_else(|| self.request.models.clone())
    }

    /// With the same words of the app. What else is taken over is up to the gatekeeper.
    fn request_for(&self, task: String, parent: RunId, models: ModelChoice) -> Recipe {
        let message = UserMessage {
            parts: vec![MessagePart::Text(task)],
        };
        let context = ContextDraft {
            name: ContextName("sub-agent".into()),
            parts: self.request.context.parts.clone(),
        };
        let conversation = ConversationId(Uuid::new_v4());
        let request = RecipeBuilder::new(conversation, message, models, WantedTools::Usual)
            .context(context)
            .secrets(self.request.secrets)
            .smart_tools(self.request.smart_tools)
            .parent(parent);
        match &self.request.small_model {
            Some(small) => request.small_model(small.clone()).build(),
            None => request.build(),
        }
    }

    /// The pass is the first event of every run that was let in.
    fn parent(&self, events: &[SavedEvent]) -> Result<ParentRun, StoreError> {
        let Some(RunEvent::LetIn(pass)) = events.first().map(|first| &first.event) else {
            return Err(StoreError::Damaged("the run has no pass".into()));
        };
        let left = what_is_left(&pass.limits, events, self.clock.now());
        let turns = left.turns.unwrap_or(MOST_TURNS).min(MOST_TURNS);
        let left = Limits {
            turns: Some(turns),
            ..left
        };
        Ok(ParentRun {
            pass: (**pass).clone(),
            left,
        })
    }

    /// When this cannot be saved, neither can the next event of the run, and that ends it.
    async fn tell(&self, event: RunEvent, scope: &RunScope) {
        drop(self.core.events.append(scope.run, &event).await);
    }
}

#[async_trait]
impl SubAgents for StartedAgents {
    async fn run(&self, task: String, scope: &RunScope) -> Result<AgentAnswer, AgentNotStarted> {
        self.answer(task, None, scope).await
    }

    /// When the model for reviews cannot be used, that of the run judges. Otherwise nobody would.
    async fn review(&self, task: String, scope: &RunScope) -> Result<AgentAnswer, AgentNotStarted> {
        if let Some(reviewer) = &self.request.reviewer {
            let answer = self.answer(task.clone(), Some(reviewer), scope).await;
            let works = answer.as_ref().is_ok_and(|answer| {
                let outcome = &answer.outcome;
                !matches!(outcome, RunOutcome::Failed(_) | RunOutcome::UsedUp { .. })
            });
            if works {
                return answer;
            }
        }
        self.run(task, scope).await
    }
}

fn not_started(problem: StartError) -> AgentNotStarted {
    let StartError::Rejected(rejection) = problem else {
        return AgentNotStarted(Reason::new(problem.to_string()));
    };
    let reasons: Vec<_> = rejection.reasons.into_iter().map(|why| why.0).collect();
    AgentNotStarted(Reason(reasons.join(" ")))
}
