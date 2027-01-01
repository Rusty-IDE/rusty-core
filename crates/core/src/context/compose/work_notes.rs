//! Works out what a chat has worked on.

use std::fmt;

use crate::{
    context::conversation::{is_undone, skill_opened_by, text_of, StoredConversation},
    goals::whole_goal,
    protocol::{
        DoneStep, Entry, Fact, FileNote, FilePart, GoalChange, OpenGoal, OpenWorkflow, SavedEntry,
        TaskState, Timestamp, WorkNotes, WorkspacePath,
    },
    workflows::whole_workflow,
};

/// How many files and searches are named, the latest ones.
const FILES: usize = 30;
const SEARCHES: usize = 10;

impl StoredConversation {
    /// What the chat has worked on, without what was undone.
    pub fn work_notes(&self) -> WorkNotes {
        let counts = |saved: &&SavedEntry| !is_undone(&self.entries, saved.number);
        work_notes(self.entries.iter().filter(counts))
    }
}

/// The task list, explored files, searches and the open skill, from the facts in these entries.
///
/// The model reads them with a summary, so a summary cannot lose them. Without one it still sees the entries.
pub(in crate::context) fn work_notes<'a>(
    entries: impl Iterator<Item = &'a SavedEntry>,
) -> WorkNotes {
    let mut notes = WorkNotes::default();
    for saved in entries {
        match &saved.entry {
            Entry::ToolResult { outcome, .. } => {
                note_all(&mut notes, outcome.facts(), saved.at);
                if skill_opened_by(outcome).is_some() {
                    notes.skill = Some(text_of(outcome).into());
                }
            }
            Entry::JobFinished(job) => note_all(&mut notes, job.outcome.facts(), saved.at),
            Entry::SkillChosen(_) => notes.skill = None,
            Entry::WorkflowStarted(workflow) => {
                notes.workflow = Some(OpenWorkflow::new(workflow.clone()));
            }
            Entry::WorkflowLeft => notes.workflow = None,
            Entry::CarriedOver(earlier) => notes = (**earlier).clone(),
            Entry::Goal(GoalChange::Set) => notes.goal = Some(OpenGoal::default()),
            Entry::Goal(GoalChange::Left) => notes.goal = None,
            Entry::Goal(GoalChange::Reviewed(review)) => {
                if let Some(goal) = &mut notes.goal {
                    goal.add(review.clone());
                }
            }
            Entry::User(message) => {
                if let Some(goal) = &mut notes.goal {
                    goal.hear(message);
                }
            }
            Entry::Reply(_) | Entry::Advice(_) | Entry::Undone(_) => {}
        }
    }
    notes.files.truncate(FILES);
    notes.searches.truncate(SEARCHES);
    notes
}

fn note_all(notes: &mut WorkNotes, facts: &[Fact], at: Timestamp) {
    if let Some(goal) = &mut notes.goal {
        goal.note(facts);
    }
    for fact in facts {
        match fact {
            Fact::FileRead { path, part, .. } => {
                let file = note_file(notes, path);
                if !file.read.contains(part) {
                    file.read.push(*part);
                }
            }
            Fact::FileChanged { path, .. } | Fact::FileDeleted { path } => {
                note_file(notes, path).changed = true;
            }
            Fact::Searched { text } => {
                notes.searches.retain(|known| known != text);
                notes.searches.insert(0, text.clone());
            }
            Fact::TasksSet { tasks } => notes.tasks.clone_from(tasks),
            Fact::WorkflowStepEnded(step) => {
                if let Some(open) = &mut notes.workflow {
                    open.done.push(DoneStep {
                        ended: Some(at),
                        ..step.clone()
                    });
                }
            }
            Fact::PictureTaken(_)
            | Fact::AppTried { .. }
            | Fact::WorkflowWaits
            | Fact::UserAnswered { .. }
            | Fact::SkillOpened { .. }
            | Fact::CaseSaved { .. }
            | Fact::CommandRan { .. }
            | Fact::CheckRan { .. }
            | Fact::GuidelineBroken { .. } => {}
        }
    }
}

/// The note about a file, which is now the latest one.
fn note_file<'a>(notes: &'a mut WorkNotes, path: &WorkspacePath) -> &'a mut FileNote {
    let known = notes.files.iter().position(|file| file.path == *path);
    let note = match known {
        Some(place) => notes.files.remove(place),
        None => FileNote {
            path: path.clone(),
            read: Vec::new(),
            changed: false,
        },
    };
    notes.files.insert(0, note);
    &mut notes.files[0]
}

/// What the model reads. Empty when there is nothing to tell.
impl fmt::Display for WorkNotes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.tasks.is_empty() {
            writeln!(f, "Task list at that time:")?;
        }
        for task in &self.tasks {
            let state = match task.state {
                TaskState::Open => "open",
                TaskState::Started => "started",
                TaskState::Done => "done",
                TaskState::Waiting => "waiting",
                TaskState::Cancelled => "cancelled",
            };
            writeln!(f, "- [{state}] {}", task.text)?;
        }
        if !self.files.is_empty() {
            writeln!(f, "Files read or changed, the latest first:")?;
        }
        for file in &self.files {
            writeln!(f, "- {}{}", file.path.as_str(), about(file))?;
        }
        if !self.searches.is_empty() {
            writeln!(f, "Searched for: {}", self.searches.join("; "))?;
        }
        if let Some(skill) = &self.skill {
            writeln!(f, "{skill}")?;
        }
        let workflow = self.workflow.as_ref();
        if let Some(open) = workflow.filter(|open| open.current().is_some()) {
            writeln!(f, "{}", whole_workflow(open))?;
        }
        if let Some(goal) = self.goal.as_ref().filter(|goal| goal.is_open()) {
            writeln!(f, "{}", whole_goal(goal))?;
        }
        Ok(())
    }
}

fn about(file: &FileNote) -> String {
    let mut about: Vec<_> = file.changed.then(|| "changed".into()).into_iter().collect();
    if !file.read.contains(&FilePart::Whole) {
        about.extend(file.read.iter().filter_map(|part| match part {
            FilePart::Whole => None,
            FilePart::Lines { from, to } => Some(format!("lines {from}-{to}")),
        }));
    }
    if about.is_empty() {
        String::new()
    } else {
        format!(" ({})", about.join(", "))
    }
}
