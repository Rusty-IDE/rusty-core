//! Asks the user before a command starts.

use std::{
    convert::Infallible,
    future::pending,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use async_trait::async_trait;
use tokio::sync::mpsc;

use super::{
    copies::moves_a_copy,
    debugger_of,
    risk::{offered_grant, rate},
    CommandError, CommandResult, Commands, Line, Talk,
};
use crate::protocol::{
    Access, Action, Approval, ApprovalRequest, Approver, CallId, Command, Reason, Risk, RunScope,
};

/// Wraps the real commands. The session gives tools only this, so no tool, check or background job can start a
/// command without it.
///
/// It refuses a command when the call has to do without `RunCommands`. Otherwise it rates the command, asks, and only then
/// runs it. This is looked at here and not when the tool is called, because a tool such as `run_check` finds out only while
/// it works which command it needs.
///
/// A yes counts for the whole tool call, so a tool that runs the same command again and again asks once. Nobody is asked about
/// what moves a copy of the project to another commit, because the user's files are not touched.
///
/// Known weakness: what a program does once it runs is not seen here. A script can start anything, and so can a
/// line typed into a debugger, about which nobody is asked.
pub struct AskingCommands {
    real: Arc<dyn Commands>,
    approver: Arc<dyn Approver>,
    /// What was allowed, for each call.
    allowed: Mutex<Vec<(CallId, Command)>>,
}

impl AskingCommands {
    /// Asks this approver before running these commands.
    pub fn new(real: Arc<dyn Commands>, approver: Arc<dyn Approver>) -> Self {
        Self {
            real,
            approver,
            allowed: Mutex::default(),
        }
    }
}

impl AskingCommands {
    /// `Ok` when the command may start.
    async fn may_run(&self, command: &Command, scope: &RunScope) -> Result<(), CommandError> {
        if scope.without.contains(&Access::RunCommands) {
            let why = Reason::new("this tool may not start commands in this run");
            return Err(CommandError::Refused(Some(why)));
        }
        let this = scope.call.clone().map(|call| (call, command.clone()));
        if moves_a_copy(command)
            || this
                .as_ref()
                .is_some_and(|this| self.allowed().contains(this))
        {
            return Ok(());
        }
        let request = ApprovalRequest {
            call: scope.call.clone(),
            action: Action::RunCommand(command.clone()),
            risk: rate(command),
            grant: Some(offered_grant(command)),
        };
        self.ask(request, scope).await?;
        self.allowed().extend(this);
        Ok(())
    }

    fn allowed(&self) -> MutexGuard<'_, Vec<(CallId, Command)>> {
        self.allowed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn ask(&self, request: ApprovalRequest, scope: &RunScope) -> Result<(), CommandError> {
        let approval = self.approver.approve(request, scope).await;
        if scope.cancel.is_cancelled() {
            return Err(CommandError::Cancelled);
        }
        match approval {
            Approval::Once | Approval::ForSession => Ok(()),
            Approval::Refused(why) => Err(CommandError::Refused(why)),
        }
    }

    /// Asks about each line and passes on those that may be typed, for as long as the program runs.
    async fn ask_about_lines(
        &self,
        program: String,
        mut lines: mpsc::Receiver<Line>,
        allowed: mpsc::Sender<Line>,
    ) -> Infallible {
        while let Some(line) = lines.recv().await {
            let request = ApprovalRequest {
                call: line.scope.call.clone(),
                action: Action::TypeLine {
                    program: program.clone(),
                    line: line.text.clone(),
                },
                risk: Risk::Elevated,
                grant: None,
            };
            // Neither can fail while somebody still waits for the answer.
            match self.ask(request, &line.scope).await {
                Ok(()) => drop(allowed.send(line).await),
                Err(refused) => drop(line.typed.send(Err(refused))),
            }
        }
        drop(allowed);
        pending().await
    }
}

#[async_trait]
impl Commands for AskingCommands {
    async fn run(&self, command: Command, scope: &RunScope) -> Result<CommandResult, CommandError> {
        self.may_run(&command, scope).await?;
        self.real.run(command, scope).await
    }

    async fn talk(
        &self,
        command: Command,
        talk: Talk,
        scope: &RunScope,
    ) -> Result<CommandResult, CommandError> {
        self.may_run(&command, scope).await?;
        if debugger_of(&command).is_some() {
            return self.real.talk(command, talk, scope).await;
        }
        let (allowed, lines) = mpsc::channel(1);
        let asking = self.ask_about_lines(command.in_one_line(), talk.lines, allowed);
        let talk = Talk { lines, ..talk };
        tokio::select! {
            result = self.real.talk(command, talk, scope) => result,
            never = asking => match never {},
        }
    }
}
