//! What really happened, as reported by tools.

use serde::{Deserialize, Serialize};

use crate::protocol::{DoneStep, Picture, SkillName, TaskItem, ToolName, WorkspacePath};

/// Identifies the content of a file at one moment. Equal versions mean equal content.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FileVersion(pub String);

/// Something a tool did.
///
/// Finish checks read facts, never the model's own words about its work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fact {
    /// A file was read.
    FileRead {
        /// The file.
        path: WorkspacePath,
        /// Its content at that moment.
        version: FileVersion,
        /// How much of it.
        part: FilePart,
    },
    /// The workspace was searched.
    Searched {
        /// What for.
        text: String,
    },
    /// The task list was set. Holds the whole list.
    TasksSet {
        /// The tasks.
        tasks: Vec<TaskItem>,
    },
    /// A file was created or changed.
    FileChanged {
        /// The file.
        path: WorkspacePath,
        /// Its content afterwards.
        version: FileVersion,
    },
    /// A file was deleted.
    FileDeleted {
        /// The file.
        path: WorkspacePath,
    },
    /// A command ended.
    CommandRan {
        /// The command as it was run.
        command: String,
        /// Its exit code, or `None` when it was stopped.
        exit: Option<i32>,
    },
    /// A project check, such as the tests, ended.
    CheckRan {
        /// The check.
        name: String,
        /// The folder of the project it was for, so that a finish check knows whether every changed project was checked.
        project: WorkspacePath,
        /// Whether it passed.
        result: CheckRanResult,
        /// How much of the project it looked at.
        covers: CheckCovers,
    },
    /// An edit broke a guideline of the project.
    GuidelineBroken {
        /// The rule.
        rule: String,
        /// The file.
        path: WorkspacePath,
        /// How serious it is.
        severity: GuidelineSeverity,
    },
    /// The user answered a question of the agent. Not used for what Auto mode answers.
    UserAnswered {
        /// What was asked.
        question: String,
        /// What they said.
        answer: String,
    },
    /// The model opened another skill.
    SkillOpened {
        /// The skill.
        skill: SkillName,
        /// The tools that came with it. When there are some, those of the skill before are gone.
        #[serde(default)]
        tools: Vec<ToolName>,
    },
    /// The case file of an investigation was written.
    CaseSaved {
        /// Its id.
        case: String,
        /// Whether it is closed.
        status: CaseStatus,
    },
    /// The current step of the open workflow ended, and the next one opened.
    WorkflowStepEnded(DoneStep),
    /// The app was tried while it ran, and did what it should as far as the tool can tell.
    AppTried {
        /// How.
        by: AppTriedBy,
    },
    /// A picture was taken, such as of a page. The model is shown it with the result. The events of a run leave it out, because
    /// the conversation has it.
    PictureTaken(Picture),
    /// The model has a question about the open workflow, and has to end its turn to ask it.
    WorkflowWaits,
}

/// How an app was tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppTriedBy {
    /// It was sent requests.
    Requests,
    /// A page of it was used and checked, or looked at on a picture.
    Page,
    /// The same with its windows.
    Window,
}

/// Where an investigation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseStatus {
    /// It goes on.
    Open,
    /// It waits for the user.
    Paused,
    /// It has an answer.
    Concluded,
}

/// How much of a file was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilePart {
    /// All of it.
    Whole,
    /// Some lines, counted from 1, both included.
    Lines {
        /// The first line.
        from: u32,
        /// The last line.
        to: u32,
    },
}

/// How much of the project a check looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckCovers {
    /// All of it.
    Everything,
    /// One test or file. It says nothing about the rest, so it never satisfies a finish check of the project.
    Part,
}

/// How serious a broken guideline is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuidelineSeverity {
    /// It should be fixed.
    Warning,
    /// It must be fixed.
    Error,
}

/// How a project check ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckRanResult {
    /// The project is fine as far as the check can tell.
    Passed,
    /// The check found a problem.
    Failed,
}
