# Core interfaces

Status: 2026-12-27. The interfaces are written in [crates/core](crates/core) and compile. The recipe, the
gatekeeper, the toolbox, commands, files, background jobs, the first ten tools, the loop, context,
storage and all integrations (Codex, Copilot and the providers with a key) are built and tested; the other bodies are not written yet.
[CORE_REDESIGN.md](CORE_REDESIGN.md) says what the core does and why. This document explains the interfaces, the
patterns we use and the coding standards.

**Signatures are only in the code.** What each implementation must do is summarised here; the full contract is in
the trait's documentation, which wins if the two differ.

**No component is implemented before its section here is marked Agreed.** "Written" means the interface exists
and still has to be looked over.

| Section | Status |
|---|---|
| Rules for interfaces | Agreed in outline |
| 1 Protocol | Reviewed, five changes made |
| 2 Front door | Built and tested: starting, following and stopping a run, keeping and undoing its changes, virtual mode, sub-agents, goals |
| 3 Recipe and gatekeeper | Built and tested |
| 4 Loop | Built and tested with a fake model |
| 5 Session storage | Built and tested: database, old chats, leases, closing broken runs |
| 6 Context | Built and tested |
| 7 Skills | Switching built, with `build`, `refactor` and `guidelines`; skills with tools of their own not yet |
| 8 Tools | Toolbox, commands, files, jobs and ten tools (files, commands and checks), the web tools and MCP servers built and tested; other tools not yet |
| 9 Models | Sending, the three data formats, all integrations and the catalog built. Codex was tried for real. Of Copilot, signing in and the quota were; its models only with recorded answers. So were the providers with a key, and Auto |
| 10 Host | Reviewed, changes made |
| Patterns | Proposed |
| Coding standards | Size limits agreed, the rest proposed |

## All interfaces on one page

| Component | Interface | Kind | Implementations |
|---|---|---|---|
| Front door | `Core`, `CoreBuilder`, `RunHandle` | types | one |
| Recipe | `RecipeBuilder` | type | one |
| Gatekeeper | `let_in` | function | one |
| Loop | `run` | function | one |
| | `FinishCheck` | trait | `TasksDone`, `TasksNotDropped`, `NoFailedCheck`, `CasesClosed`, `WorkflowFinished`, `WorkTested`, `CodeNotWorse` |
| Session | `EventStore`, `LeaseStore`, `ChatRemover` | traits | `Database` |
| | `ActiveRuns`, `KeptLease` | types | one |
| | `close_broken_runs` | function | one |
| Context | `ConversationContext` | trait | the core's own, a fake |
| | `ConversationStore` | trait | `Database` |
| | `OldChats` (temporary) | trait | `IdeChats`, the IDE's JSON files |
| Skills | `find_skills` | function | built-in, project folder, the IDE's JSON files |
| Tools | `Tool`, `TypedTool` | traits | one per tool, the old-tool adapter |
| | `ToolRunner` | trait | `Toolbox`, a fake |
| | `ToolSource` | trait | built-in, web, adapted |
| | `OpenServers` | type | one: the connected MCP servers. Not a `ToolSource`, because it connects after the gate |
| | `ChatChanges` | type | one: what is still open in a chat |
| | `Files` | trait | `DiskFiles`, `VirtualFiles`, `AskingFiles` in front of the first, `WithLibraries` in front of all |
| | `Commands` | trait | `LocalCommands`, `AskingCommands` around it, recorded results |
| | `Browser` | trait | `Chrome`, `AskingBrowser` around it, a fake |
| | `Desktop` | trait | `MacDesktop` in the IDE, `AskingDesktop` around it, a fake |
| | `SubAgents` | trait | the session's, fixed answers |
| | `WorkspaceFolder` | type | one: the folder of a project |
| | `Jobs`, `JobWork` | traits | the core's own, a fake |
| Models | `Model` | trait | `HttpModel`, wrappers, a fake |
| | `Integration` | trait | one per provider |
| | `Bridge`, `ReplyDecoder` | traits | one per data format of an integration |
| | `Service` | trait inside `with_key` | one per provider with a key: only what it does differently |
| | `SignIn` | trait | `KeySignIn`, `TokenSignIn` |
| | `Login` (optional) | trait | Copilot. It uses `DeviceLogin`, a login with a code for any provider that offers it |
| | `TokenKind` | trait | Codex, Copilot: where the tokens are in the saved text |
| | `QuotaSource` (optional) | trait | Codex, Copilot |
| | `Transport` | trait | HTTP, recorded replies |
| | `WorkRater` (optional) | trait | JEV, others later |
| | `Decider` (optional) | trait | JEV, others later. The tool `decide` asks it |
| Analysis (optional) | `ProjectAnalysis` | trait | the IDE's, fixed answers |
| | `AnalysisTools` | type | one: a `ToolSource` with the three tools that ask it |
| | `OpenChanges` | type | one: what the run changed, for real or as drafts |
| Host | `Host`, `AskUser`, `Credentials` | traits | IDE, daemon, no screen |
| | `Approver` | trait | `RememberingApprover`, fixed answers |
| Shared | `Clock` | trait | `SystemClock`, `RunClock` for one run, fixed |

## Rules for interfaces

- **An interface is whatever another component may use:** a trait, a type or a function. It is a trait only
  when there are two real implementations, or when it hides the outside world (disk, network, time, the user)
  so tests can replace it.
- **Where it lives:** in `protocol` when another component uses it, otherwise in its own component.
- **Small:** at most five methods. A component that needs only part of an interface gets a smaller one.
- **No default method that fails or does nothing.** Today's `SessionStore` has several, so a store can compile
  and still not work.
- **Every trait has a contract:** what an implementation must do, must not do, and a test suite that every
  implementation runs. The contract is the trait's documentation in the code.

These hold for **every** trait and are not repeated below:

1. An async method stops soon after `cancel` fires, and leaves nothing running.
2. Errors are the component's own error type. Text from outside is added as detail, never used to decide.
3. Nothing panics because of input from a user, model, file or provider.
4. No secret appears in an error, event or log.
5. An implementation may be used by several runs at once, unless its method takes `&mut self`.

### What may depend on what

```text
protocol                                  depends on nothing
recipe, skills, workflows, models         depend on protocol
context, tools                            depend on protocol, and on what skills and workflows tell the model
analysis                                  depends on protocol and tools
gate                                      depends on protocol and recipe
run                                       depends on protocol
session                                   depends on protocol, run
lib.rs (CoreBuilder)                      puts everything together; the only place that names implementations
```

`run` never names a tool, provider or store. It only sees traits.

## 1 Protocol

Code: [`protocol/`](crates/core/src/protocol/)

Plain data and the shared traits. No I/O and no decisions.

- `RunScope` is passed to everything that waits. It replaces separate cancel, id and event parameters.
- **`RunEvent` is saved. `LiveEvent` is only shown.** Losing a live event may never change a result.
- **Facts come from tools, not from the model's words.** Finish checks read facts.
- **Saved data carries a format version.** Stores convert older data when loading and refuse newer data.
- **A message is a list of parts.** Only text exists now, so images can be added later without a new format.
- **`ModelRef` holds the thinking effort,** so each Auto level can have its own.
- Every id is its own type, so a `RunId` cannot be passed where a `CallId` belongs.

## 2 Front door

Code: [`front_door/`](crates/core/src/front_door/)

What the IDE, the daemon, workflows and other apps use. Nothing else is public.

- `new` takes everything that is required, so a core without a store or host cannot be built.
- `build` reports **all** problems at once, such as two tools with one name.
- **Work stays open until the user decides,** also when the run finished and others follow. `open_changes` shows it, with the text of
  each file before and after. `keep_changes` and `undo_changes` end it. The next message goes on with it. When the user talked about finished
  work before undoing it, the chat still counts for the model, which reads a note. Otherwise the work is hidden from it.
- **`settle_part`** keeps or undoes a part of one file, and the rest stays open. The app says what the file holds then, and what it
  showed, so a file that changed meanwhile is refused.
- **`go_back`** takes back everything after the end of a milestone, at the `point` of its `DoneStep`. What was changed before stays open, until
  the user decided.
- **A file someone else changed too needs a decision:** `NotDecided` names it, and the app asks and calls again. `Leave` also
  works for any other file, and the model is told which files were left out.
- **All three hold the lease of the chat,** so they fail with `InUse` during a run. Undoing also waits for runs in other chats of
  this app, because those could take the files for changes of their own.
- Dropping a `RunHandle` does not stop the run. Only `cancel` does.
- **`ToolFinished` says when the tool really worked.** Results are saved in the order asked, so the time of the event can be that of a
  slower call beside it.
- **An event is saved first and shown then.** A slow reader may lose live events, never saved ones: it sees the gap in the
  numbers and reads the rest from the store. The last event arrives when the chat is free, so the next run can start at once.
- **What tools do goes through three layers:** ask the user, keep the original, change the disk. `WorkspaceFolder` puts them
  together. The changes of a run wait for the user, and the next message goes on with them.
- **The clock of a run stands still while the user is asked,** so the time limit counts only work.
- **A run works in a task of its own** (`working_run.rs`), and is cleaned up afterwards also when the loop has a bug.
- **[`start_run.rs`](crates/core/src/front_door/start_run.rs) shows the whole way** from a request to a working run.
  Sub-agents start there too ([`sub_agents.rs`](crates/core/src/front_door/sub_agents.rs)), so nothing runs without a pass. The tools are created before the gate, because only a
  tool can say what access it needs, and the pass is put around them afterwards.
- **A sub-agent takes over** the models, the words of the app, the files (drafts of virtual mode included) and the clock of
  its parent. It knows only its task. At most 4 work at the same time, and each asks its model at most 40 times.
- **`Core::active_run`** gives a new handle for a run whose handle was lost, or for a sub-agent.
- **A message sent to a run is never lost:** `MessageRead` says it was read, or `MessagesReturned` gives it back.
- Workflows and goals are part of the core, see [Workflows](#workflows) and [Goals](#goals).
- **`Core::workflows`** lists the workflows of the project, and what is wrong with the others. `RecipeBuilder::workflow` starts one
  or gives the open one up; without it the chat goes on with the one it has.
- After a crash the run is marked `Interrupted` and its conversation is free after 30 seconds. The run is not
  continued by itself. The next message starts a new run on the same history.

## 3 Recipe and gatekeeper

Code: [`recipe.rs`](crates/core/src/recipe.rs) and [`gate/`](crates/core/src/gate/). **Built and tested.**

**`RecipeBuilder`** only fills in defaults and cannot fail. Whether the request makes sense is the gatekeeper's
question.

**`let_in`** gives a `RunPass` or every reason for refusing. It has no I/O and gives the same answer for the same input.

- **What each mode allows** is one table in [`access.rs`](crates/core/src/gate/access.rs). A parent run only
  takes away from it. Every command asks, in execute mode. In the others no tool may start one.
- **A request says which tools it wants:** `Usual`, `Only(..)` or `None`. There is no default.
- **Extra access:** a tool lists what it needs and what it can also use. `apply_changes` needs `WriteFiles` and can
  also use `RunCommands`. Without it, it edits and says that no check ran.
- **It rejects** a missing sign-in, a model that lacks an ability the request needs, a chosen skill that does not exist, and an unknown or
  refused tool or finish check that was asked for by name.
- **It only warns** about a model that is not on its provider's list, a small model that cannot be used,
  and a cost limit without a known cost.
- **Sub-agents** get the tools that read files or the web unless they ask for more by name, and never more than their
  parent. They keep no notes and open no skill, because they have one task. They take over
  its mode, secret policy and remaining limits, and get no MCP servers and no sub-agents of their own.
- **Auto mode is not in the pass,** because it can be switched during a run. The host answers for the user, and the
  saved approval says so.

## 4 Loop

Code: [`run/`](crates/core/src/run/)

**Every step is one function** that does its work and returns `Next`, the step that follows with what it needs. It must:
- save an entry in the conversation first, then the event that reports it;
- return `NotSaved` when that fails, which ends the run;
- come back soon when the run is stopped. Only `run_loop.rs` decides what a stop means.

**A `FinishCheck` must** decide from facts, give a failure text the model can act on, and separate "the work is
not finished" from "the check could not run". The second is reported to the user and never sent to the model as
its mistake.

- **Rounds:** a check that does not pass sends the agent back 3 times, and up to 20 more while files keep changing.
  Then the run completes and names the checks that did not pass.
- **Bad replies:** a reply cut off at the length limit is kept and the model continues in smaller pieces. After two cut
  off or empty replies in a row the run fails. The table is in
  [`ask_model.rs`](crates/core/src/run/steps/ask_model.rs).
- **`tasks_done`** passes when nothing on the agent's list is open. **`tasks_not_dropped`** passes when the agent did
  at least as many tasks as it cancelled. **`no_failed_check`** passes when no project check
  failed without passing again; a single test that passes does not clear a failure of the whole check.
  **`cases_closed`** passes when every investigation the run wrote in is finished or paused.
- **`work_tested`** passes when the run tested its code after the last change of it: with the check `test`, a command that runs
  tests, or by trying the app. After a change of what a user sees, a page has to be used and checked, or looked at on a picture
  (`Fact::AppTried`), when there is a browser. It sends the agent back once. Then the user reads that the work was not tested. The IDE
  asks for it whenever the agent carries out work.
- **`Inbox`** has one channel for the app and one for background jobs. The run closes the first before it ends, and gives
  back what was sent but not read. A job counts as running until its result is in the inbox, so none is overlooked.
- **Stop** works from any step. Tool calls that had not started are saved as "not started". Tools get 10 seconds to end. **Pause** holds after the current step; that time does not
  count towards the limits.
- **The watcher** notices an agent that goes in circles, in [`watcher.rs`](crates/core/src/run/watcher.rs). It has no interface,
  because there is one and nobody chooses it. It advises first, and ends the run as `Stopped` when that did not help.

## 5 Session storage

Code: [`session/lease_store.rs`](crates/core/src/session/lease_store.rs), [`protocol/run/event_store.rs`](crates/core/src/protocol/run/event_store.rs) and [`storage/`](crates/core/src/storage/)

**An `EventStore` must** give each run sequences 1, 2, 3 without gaps, return only after the event is safe on
disk, and never change or remove an event.

**A `LeaseStore` must** give one lease per conversation even when two processes ask together, let an expired
lease be taken, and refuse `renew` from a run that lost it. That run then stops without saving.

**A `ChatRemover` must** delete a chat, those of its sub-agents and the events of all their runs in one step, and
refuse while a run uses the chat, and give the space back to the disk. The front door then deletes the old file, if
the chat had one. Nothing of a deleted chat stays behind.

**One database file per project,** `.rusty/chats/chats.db`, holds chats, events and leases. Git ignores it. A `Core`
therefore belongs to one project.

- **[`tables.sql`](crates/core/src/storage/tables.sql) has every table.** Each message is saved once. The full input of a model is
  never saved, only its build report.
- **`runs` has a row for each run,** with model, tokens, cost, times and outcome, updated together with its events. What a
  sub-agent used is in its own row, and in the event `AgentFinished` of its parent, which counts it for its limits.
  `Core::runs` lists them for the app, with the first message of each. The rest is in `Core::events` and `Core::chat`.
- **`Database` is the only implementation** of all four stores. Tests use it in memory.
- **A run gets its row with its first event.** Its lease says which chat it belongs to, so the front door takes the lease first.
- **`close_broken_runs`** takes the lease again under the run's own id. If saving the ending fails, the next call tries again.
- **Later, a second copy in a database the user connects.** The project's file stays the main copy. Rows with an `id` are only added,
  so the other database knows how far it has got, and `deleted_chats` says what to delete there. Sending is not built.

## 6 Context

Code: [`protocol/context/conversation_context.rs`](crates/core/src/protocol/context/conversation_context.rs) and [`context/`](crates/core/src/context/)

| Interface | Every implementation must |
|---|---|
| `ConversationContext` | Save an entry before `record` returns. Build the same input for the same history. Fit the model's window, or return an error. Show every pinned entry word for word. Give every tool call a result |
| `ConversationStore` | Refuse new entries from a caller that missed some. Save a change completely or not at all. Keep the original entries and every compaction |
| `OldChats` | Never change an old file; delete it when its chat is deleted. Give a chat the same id every time |

**Only context adds to `ConversationStore`.** The loop calls `record`. The front door may pin, import an old chat and
delete.

- **`Contexts`** is shared by all runs and opens a `Chat` for each one. `Chat` is the core's `ConversationContext`.
- **Every entry has a number that never changes.** Pins, compactions and undone work point to it.
- **`View` decides what is seen,** in one place, `conversation/visible.rs`. It has no I/O and gives the same answer for the same
  entries, pins and compaction.
- **A `Compaction` is a description, not a copy.** It says what stands for the older entries, up to where old copies of files are
  left out, and how long tool output may be.
- **Shortening is one function, `shorten`,** that tries the cheapest way first. It always works without a model.
- **Too long for the provider:** `ModelError::WindowFull` carries the real limit when the provider names it. The loop
  asks for a shorter input, at most 3 times in a row. `LearnedWindows` remembers the limit until the app closes.
- **Work notes are worked out, not saved.** They come from the facts in the saved entries. The model reads them with a summary,
  and the app shows them with the chat.
- **A stopped reply** is saved with `StopReason::Stopped`, without tool calls, and the model is told.
- **Undoing** is `conversation::undone`, which makes the entry to record. `front_door/settle.rs` records it after the files are
  back.
- **Old chats** are converted when first opened. Only what the user and the agent said comes along, with pins and the task list.
  Tool results cannot. The old file stays until
  the chat is deleted.
- **App settings** of a chat, such as its model or workflow, are saved with it. The core never reads them.

## 7 Skills

Code: [`protocol/skills/skill.rs`](crates/core/src/protocol/skills/skill.rs), [`skills/`](crates/core/src/skills/),
[`switch_skill.rs`](crates/core/src/tools/built_in/switch_skill.rs) and
[`chat_skills.rs`](crates/core/src/context/conversation/chat_skills.rs). The reasons are in `CORE_REDESIGN.md`, "Kinds of
work".

- **A `Skill`** has a name, a description, instructions and where it comes from. It holds no permissions.
- **`find_skills`** reads them from the project each time a run starts. A broken file is reported with its path and
  problem, and the others still work.
- **One file format:** `.rusty/skills/<name>/SKILL.md`, with `name` and `description` in its head. The IDE's JSON files are
  only read, because the old core still needs them; their list of tools does not count. Files marked `kind: approach` are
  guides of the old core and are left out.
- **One name, one skill:** the project's takes the place of a built-in one, except `build`.
- **`switch_skill`** opens one. `Fact::SkillOpened` in its result and `Entry::SkillChosen` for the user's choice are all
  that is saved; `StoredConversation::skills` works out the rest.
- **`Recipe::skill`** is set only when the user chose another one. A chosen skill that does not exist any more rejects the
  request. One that the model opened is closed instead.
- **`Skill::tools`** names the tools that only this skill has. They are created and permitted at the start like all
  others, and `Toolbox::with_skills` keeps them back. The loop remembers which ones the model has
  (`Progress::skill_tools`) and passes them to `specs` and `decide`. `Fact::SkillOpened` saves them, so the next
  message begins with the same list.
- **`WayOfWorking`** is a kind of request with its steps: open a skill, open it if needed, or ask the user.
  `find_skills` reads them from `.rusty/ways-of-working.md` ([`ways_of_working.rs`](crates/core/src/skills/ways_of_working.rs)).
  A line that names an unknown skill is reported, and the others count. `switch_skill` holds them in its description and
  tells with `after` what comes next.
- **`task_list`** sets the whole list each time and keeps nothing: `Fact::TasksSet` is the list.
- **`Commands::talk`** runs a program that gets lines while it runs ([`talk.rs`](crates/core/src/tools/commands/talk.rs)). It
  passes the same three layers as `run`: ask, record what changes, start. For a program that is no known debugger the user
  is asked about each line, `Action::TypeLine`, because it could be a shell.
- **`debugger`** ([`debugging`](crates/core/src/tools/built_in/debugging/mod.rs)) keeps one debugger open for the run, as a
  background job. It types the next line only when the last one was answered, and says when the program still runs.
- **`repeat`** ([`repeating`](crates/core/src/tools/built_in/repeating/mod.rs)), **`find_commit`**
  ([`finding_commits`](crates/core/src/tools/built_in/finding_commits/mod.rs)) and **`profile`**
  ([`profiling`](crates/core/src/tools/built_in/profiling/mod.rs)) start programs, so they go through `Commands` like
  `run_command`, and name them with the same `Program`. The first two can work in the background. `AskingCommands` asks once for the
  same command of one tool call, and never for what moves a copy in `COPIES`.
- **`read_log`** ([`reading_logs`](crates/core/src/tools/built_in/reading_logs/mod.rs)) needs only `Access::ReadFiles`. It reads a file or a
  kept output line by line.
- **`read_program_file`** ([`reading_programs`](crates/core/src/tools/built_in/reading_programs/mod.rs)) looks into a program
  of a Mac, Linux or Windows without running it. `open_program` makes the same `Program` out of all three, and the five
  views read only that. It needs `Access::ReadFiles` and nothing else, so it also works in plan mode and without asking.
- **`case_file`** ([`tools/built_in/investigating/`](crates/core/src/tools/built_in/investigating/)) belongs to
  `investigation`. All steps of a call are saved, or none. `Fact::CaseSaved` tells the finish check `cases_closed`
  whether a case is still open. The IDE reads the same files with the old core, and a test there checks that it can.

### Goals

Code: [`goals/`](crates/core/src/goals/), [`protocol/goals/`](crates/core/src/protocol/goals/),
[`review_goal.rs`](crates/core/src/run/steps/review_goal.rs)

- **`RecipeBuilder::goal`** makes the message a goal (`GoalChoice::Set`) or gives up the open one (`Leave`). The gatekeeper
  refuses one in plan mode, without the tool `start_agent`, or while a workflow is open.
- **`OpenGoal`** holds what the user said, the changed files and the reviews. `WorkNotes` works it out from the entries
  `Entry::Goal`, and the pass holds it as it was at the start of the run.
- **`review_goal`** is the last part of step 4. It asks a reviewer through `SubAgents`, so an app sees `AgentStarted` without a
  `call`. The result is the entry `GoalChange::Reviewed` and the event `GoalReviewed`. A review that
  did not work is told as `goal_reached` in `FinishChecked`.
- A run ends as `Completed` when the goal is reached, as `Completed` with `goal_reached` not passed when the user is needed or
  the review did not work, and as `Stopped` after 3 reviews in a row without progress.

### Workflows

Code: [`workflows/`](crates/core/src/workflows/), [`protocol/workflows/`](crates/core/src/protocol/workflows/)

- `find_workflows` reads `.rusty/workflows/*.md`, and the plans in `.rusty/plans/*.md`. `WorkflowName::is_plan` tells them apart. A file with a mistake cannot be started, and every mistake is told.
- `WorkflowChoice::StartText` starts a plan that is not in a file. The app hands over its text, in the same form.
- **`OpenWorkflow`** is a workflow and the steps that ended. `WorkNotes` works it out from the entries `WorkflowStarted` and
  `WorkflowLeft` and the fact `WorkflowStepEnded`. The pass holds it as it was at the start of the run.
- **[`workflow_step`](crates/core/src/tools/built_in/workflow_step.rs)** is the only way to end a step: `done`, `skip` or `wait`. It
  is offered only while a workflow is open. Its proofs run through the same layers as every command.
- **`Action::EndStep`** is the approval of a step. `Action::is_for_the_user_alone` says that Auto mode cannot give it, and
  `RememberingApprover` makes sure of that.
- **`workflow_finished`** is the finish check. The gatekeeper adds it to every run that works on a workflow.
- **[`start_agent`](crates/core/src/tools/built_in/start_agent.rs)** gives a question to another agent and waits. Its only
  input is the task. Calls in the same reply work at the same time. The model reads the last message, or why there is none.
- **[`check_workflow`](crates/core/src/tools/built_in/check_workflow.rs)** belongs to the skills `workflow-author` and `long-build`. It reads a file
  with the same `read_workflow` as `find_workflows`. `Workspace::search_path` lets it see whether a program is installed.
- **[`check_spec`, `check_tasks`, `finish_task` and `archive_change`](crates/core/src/tools/built_in/specifying/)** belong to the skills
  `spec-write`, `spec-design`, `spec-build` and `spec-archive`. They share the public module [`specs`](crates/core/src/specs/), which
  understands the files of a change and which an app can use as well.

## 8 Tools

Code: [`protocol/tools/tool.rs`](crates/core/src/protocol/tools/tool.rs), [`protocol/tools/tool_runner.rs`](crates/core/src/protocol/tools/tool_runner.rs) and [`tools/`](crates/core/src/tools/)

- **New tools are written as `TypedTool`.** The arguments are a normal Rust struct, and its schema is made from
  the same struct, so the two cannot differ. One wrapper, `Typed<T>`, turns it into a `Tool`. The struct must refuse unknown fields.
- **`ToolRunner` is the only way to run a tool,** and `Toolbox` implements it. `decide` has no I/O,
  so every refusal rule is tested without running anything. It repairs nothing and remembers nothing; the caller
  says which tools of skills are open.
- **Each call has its own `RunScope`,** made by `for_call`. It says which access the call has to do without, and it can
  be cancelled alone. `AskingCommands` must refuse a command when the scope takes `RunCommands` away. The toolbox does that for
  every tool that does not say that it starts commands.
- **A call always ends:** at its time limit or when the run stops, it is told to stop, has 10 seconds to report what it
  changed (`STOP_GRACE`), and is then cut off.
- **Commands are approved when they start, not when a tool is called.** `run_check` and `apply_changes` find out only
  while working which command they need. Tools receive `AskingCommands`, so none can start a command without it.
- **One `Approver` asks for everything,** remembers "allow for session", and saves each answer. The request holds the
  risk: normal when it only looks, builds or tests, destructive when it names harm, and elevated for everything else.
  It is a guess that helps the user, not a protection.
- **`LocalCommands` runs the real programs.** An app makes one for each workspace and gives it the `PATH` of the
  user's terminal. What we know about programs is in one file of lists, `known_programs.rs`.
- **A command is a program and its arguments,** never shell text. It has a total limit and a limit for silence.
  Asking and waiting for another build do not count. A server has no limits, and takes no turn with builds.
- **The command tools are in `tools/built_in/running/`.** `run_command` runs a program now or in the background,
  `read_output` reads what was left out of a long answer, and `background_job` shows or stops a job, waits for a text or a port, and
  types into it. `open_command.rs` starts what goes on after the run or takes input, and returns only when the user has allowed it.
  The answer is written in one place, `AnsweredCommand`, so it is the same now and in the background.
- **Each shortening rule is a plain function** from text to text, chosen by program in one `match`. Output up to 1,500
  bytes is never changed, except that colours are removed.
- **The checks are in `tools/built_in/checking/`.** `projects` finds the projects and their commands from descriptions
  in TOML, `run_checks.rs` runs them, `errors` reads what is wrong, and `report.rs` writes the answer. `run_check` and
  the quick check after `apply_changes` share all of it.
- **`CheckKind::finds_out` divides the checks.** Correcting format or lint and installing answer DONE and leave no `CheckRan` fact.
- **`run_app`** ([`trying_apps`](crates/core/src/tools/built_in/trying_apps/mod.rs)) starts an app as a background job, waits for
  its port or a text, sends requests to `localhost` and shows what the app printed meanwhile. The app ends with the run.
- **`open_page`, `use_page` and `look_at_page`** ([`trying_pages`](crates/core/src/tools/built_in/trying_pages/mod.rs)) use the pages of
  an app in the user's Chrome, with an empty profile. The model reads an outline and no picture. They go through
  [`Browser`](crates/core/src/tools/browser/mod.rs), which opens only pages on this computer. `AskingBrowser` asks with
  `Action::OpenPage`, except for an app that `run_app` started in this run. They are offered only when a browser is installed.
  `look_at_page` also takes a picture, for the model and the user.
- **A picture is a fact of a result**, `Fact::PictureTaken`. The conversation holds it, and the events of the run leave it out. The
  user sees it at once through `LiveEvent::PictureTaken`. The model sees the newest two to four, see
  [`old_pictures.rs`](crates/core/src/context/conversation/old_pictures.rs), and only when `Abilities::see_pictures` says that it
  can. Otherwise it is told that there is a picture it cannot see. When a provider refuses pictures, `SentPictures` first keeps
  only the newest, then none, and the chat goes on. `Shielded` cannot search a picture for secrets.
- **The user can follow the page** through `LiveEvent::Page`, which is never saved: each step when it begins and ends, where the
  page is, and a [`PageView`](crates/core/src/protocol/tools/page.rs). That gives the newest picture of the page whenever something
  on it changes, until the browser is closed. A slow reader misses some and holds up nothing. Every `Browser` has one, in `view`.
- **Windows of desktop apps:** `use_window`, `look_at_window` and `use_mouse` work with a
  [`Desktop`](crates/core/src/tools/desktop/mod.rs), which the app around the core gives to `WorkspaceFolder::desktop`. They reach only an
  app that `run_app` started in this run, by its process group. `use_window` presses controls directly and asks nobody. `use_mouse` takes the
  real mouse: `AskingDesktop` asks with `Action::UseMouse` each time, it cannot be allowed for the session, and Auto mode can never agree.
- **A check answers PASSED, FAILED or DID NOT RUN.** The last says nothing about the code: a missing program, a time
  limit, a refusal, or a test filter that fits nothing. Only the first two become a `CheckRan` fact, which names the
  project so that a finish check knows whether every changed one was checked.
- **A description that is saved in the workspace wins,** then ours, then task files such as a Makefile for what is still
  missing. To support a technology for everybody, add one file in `projects/technologies`.
- **`Workspace` has its full path,** only to recognise files in what programs print.
- **`KeptOutputs` is shared by all runs** and belongs to the front door, so a later run of a chat finds what an earlier
  one printed. A chat cannot read the outputs of another. Every run has `read_output`.
- **`BackgroundJobs` is made for each run.** A job keeps the call that started it but not its stop signal. Its result goes
  to a channel, which the loop empties into the inbox. Dropping `BackgroundJobs` stops everything.
- **`ToolEnvironment` holds everything a tool can reach:** files, commands, jobs, outputs and an
  optional small model, and `AskUser` for questions. A tool can never approve its own action.
- **Search belongs to `Files`,** so in virtual mode it sees the same files as reading. Each kind of files answers only
  three questions (`FileSource`: what is in a file, which files there are, change these), and `Files` is made from that
  once.
- **The file tools are in `tools/built_in/`.** Reading and searching may ask the small model through one function,
  `ask`. It answers in JSON, has 60 seconds, and nobody sees its reply in the chat. Every caller can go on without it.
- **`apply_changes` first works out all new texts in memory** and reports every change that is not possible. Only then it
  writes, in one `Files::change` call.
- **An `Attempt` can undo every run since the user decided last.** `base` is where the last one began that followed finished work, so that
  finish checks and reviews are only about what is new. `RecordingFiles` and `RecordingCommands` stand directly
  in front of the real files and commands, behind the ones that ask. The original of a file is kept before a tool changes
  it. For commands, the workspace is compared with a copy before and after each one. Everything is written to a log
  first, so undo also works after a crash. `put_back` restores every file or none, and it asks for a decision about
  files someone else changed too. `ChatChanges` holds it, or the changes of virtual mode, for each chat until
  the user decides. `choice.rs` has the types both kinds share.
- **`VirtualFiles` saves its changes with every call,** in the same folder. `waiting` compares them with the real files, and
  `make_real` writes all of them or none.
- **`WithLibraries` follows paths such as `library:serde/src/lib.rs`** ([`libraries`](crates/core/src/tools/files/libraries/mod.rs))
  into the folder where the package manager keeps that library, so every file tool reads libraries and none knows about them.
  `places.toml` describes each kind of project. To support another one, add an entry. Changes there are refused.
- **`AskingFiles` stands in front of `Files`** and asks when much of a file would be lost, or when it holds secrets. Lines
  that move to another file of the same call are not lost. The request names each file and the first lost lines, but
  never a line of a file with secrets, because requests are saved. "Allow for session" is not offered. It is not used in
  virtual mode, where the user decides afterwards.
- **Nothing in a `.git` folder can be changed,** in no mode, also not through a link.
- **An `ApprovalRequest` holds an `Action`:** a command, or the files that would lose something.
- **An app makes one `DiskFiles` for each workspace,** so that the changes of all runs take turns.
- **Calls that only read files run together.** Anything else runs alone, in the order the model asked. So web pages
  are read one after another for now.
- **IDE tools come in as a `ToolSource` and move one at a time:** files and commands, then checks and
  `apply_changes`, then the rest. Until a tool has moved, it uses the IDE's own files, commands and approvals.
- **What the app knows about the project comes in through `ProjectAnalysis`,** with one method for each of `repo_context`,
  `blast_radius`, `repo_health` and `infra_map`, and one for the check. It returns text, not data, because only the model reads it. The core limits its length.
- **`CoreBuilder::analysis` gives runs both:** the four tools and the finish check `code_not_worse`. The check is made for
  each run, because it needs the changes of that run. `made_worse` gets both texts of each file, so it works for drafts.
- **`repo_health` has two questions:** `health` says what lowers the score of a file, and with `at_least` it asks `reached`,
  which counts everything. It is no fourth tool, because both answer how good the code is.
- **A finish check can send the agent back only once** (`sends_back_once`). Others do so until the rounds are used up.
- **`read_file` finds a function by its name with `rusty-code-analysis`,** the only old crate the core uses directly. It
  works without an app and in virtual mode, because it measures the text it is given.
- `WorkspacePath` can only be created through a check, so a tool cannot receive a path outside the workspace.

| Interface | Every implementation must |
|---|---|
| `Tool` | Declare its true `access`. Report every file it read or changed as a fact, even after a failure or stop. Write failure text that tells the model what to do next |
| `ToolSource` | Return tools in the same order every time, for the cache |
| `Files` | Make all changes of one call or none. Refuse a file that is not at the expected version. Leave each file complete after a crash |
| `Jobs` | Put each result into the inbox exactly once. Stop every job when the run ends. Let a job go on when the call that started it is over |
| `Commands` | Stop the whole process tree on cancel or at a limit. Limit the output kept and say what was cut. Let builds of one project take turns |
| `ProjectAnalysis` | Answer about the files as they are now, in short text with paths of the workspace. Name what it does not know and still answer the rest |
| `SubAgents` | Send each one through the gatekeeper with this run as parent, and count what it uses |

## 9 Models

Code: [`protocol/models/model.rs`](crates/core/src/protocol/models/model.rs), [`protocol/models/reply.rs`](crates/core/src/protocol/models/reply.rs) and [`models/`](crates/core/src/models/)

How the pieces fit:

```text
loop ──► Shielded(Retrying(HttpModel))             all three are a Model
                             │
                  Bridge ────┼──── Transport ──── SignIn ──── Credentials
              (per data format)    (shared)   (per provider)   (from the app)
```

- **The loop sees only `Model`.** An integration supplies its bridges, address and sign-in, and builds the
  `Model` from them. `HttpModel` holds the send-and-read code that would otherwise be repeated in each one.
- **A bridge does no I/O.** Provider data goes in and events come out, so it is tested completely with recorded
  replies and no network.
- `HttpModel` sends each event to `scope.live`, which is the one stream every app reads.
- An integration that is not HTTP implements `Model` directly, still with a `Bridge`.
- **Retrying and the secret scan are wrappers** around any `Model`. Summaries use the same wrapped model, so
  they cannot avoid the scan. The scan is outside, so a retry never sends an unscanned input.

**A server of the user** needs no code: `KeyProvider::own_server` takes an `OwnServer` with its address, format, place of the
key, headers and what is known about the model. `Core::connect` adds or replaces it while the core is open.

**Adding a provider** means writing one new `Integration` and passing it to the `CoreBuilder`. It gives:

| Part | Today |
|---|---|
| `list_models` | Asks the provider. Copilot has `/models`; Codex has its own list. `ModelCatalog` remembers it for five minutes |
| `unlisted` | What to assume about a chosen model that is not on the list. It is tried, and the provider decides |
| `model` | Picks the bridge for that model. Copilot has three data formats |
| `login`, optional | How the user signs in, when the core can do that. Today Copilot |
| `quota`, optional | Copilot and Codex tell how much of the subscription is used: in percent, and where they say so also what is left, the total, what was used beyond it, or that it is unlimited |

**No downloaded program is needed to use a model.** Codex tells its models and quota at the same web address that answers
the calls. We tried it on 2026-12-27, so the planned `HelperProgram` was removed. OpenAI's program is only used by the
app, when the user signs in to Codex.

**What happens to one call:** `Shielded` looks for secrets, `Retrying` counts attempts, the bridge writes the request,
`Http` sends it, the bridge's decoder makes events of each piece, and `draft.rs` makes the `Reply` of the events. So the
reply always holds what was shown, with every provider.

| Rule | Value |
|---|---|
| Attempts | 3, for lost connections, provider errors and short waits |
| Wait before the next attempt | What the provider says, at most 60 seconds, or else 2 and then 8 seconds. A longer wait ends the run and names the time |
| Silence | 3 minutes before the first piece (10 for a server of the user), then 2 minutes between pieces |
| Hidden thinking | Saved with the reply and sent back only to the same provider and model. Left out when the provider refuses it |
| Secrets | Known forms of keys, and `password = ...` only when the value has letters and digits. The user is told once per run |

**Signing in to Copilot** needs no SDK and no program. The core asks GitHub for a code, the app shows it, and the user types
it on GitHub's page. The core then saves the tokens through `Credentials`. An app cancels by dropping the login.
`Login::account` says whose sign-in is saved, without asking the provider. A saved sign-in names its GitHub, and is
never sent to another one. `OldCopilotSignIn` reads a sign-in of the old core, and gives back what to save after a
renewal, so that both cores can use the same one.

**Copilot has three data formats.** Its list of models says which ones a model accepts. The bridge takes Anthropic's
first, then Responses, then Chat Completions. A model that is not on the list is known by its name; Claude then gets Chat Completions, as in the old
core.

**Each request says who asked** (`ModelInput::asked_by`). Some Copilot subscriptions pay for each message of the user, but
not for what the agent asks after it.

**The facts for a run stay after the latest message of the user.** At the end they would move with every call. The newest
Claude models refuse their hidden thinking when anything before it changed, and the cache would not reach the last reply.
What it costs: with the next message those facts are gone from the middle, so the provider reads everything after them
again, and a new Claude model refuses once and is asked again without the older thinking. Keeping the facts in the history
would avoid both; not decided.

**An answer in JSON** is asked for with the provider's setting. When that is refused, the schema goes into the
instructions. A forced tool call, as in the old core, does not work together with thinking.

**To test with the real Copilot,** by hand: see `integrations/copilot/tests/real.rs`. It shows a code to sign in with. Signing
in and the quota worked on 2026-12-27; the models were not tried, because that account had no active subscription.

**The old Copilot is the reference.** It works every day, so this one sends the same addresses, headers, format per model, cache
marks and place of the instructions. It adds, on purpose: hidden thinking goes back to the model, shown thinking is asked for,
and a refused setting is changed and sent again. If something fails at work, look at these three first.

**Providers with a key** share one `KeyProvider`: a list of models at one address, a key in a header, and one of the three
formats. `Service` holds what differs:

| Provider | What is different |
|---|---|
| OpenRouter | A conversation id, so that the cache is found; cache marks for Claude and Gemini; its own setting for the effort; tells the cost |
| OpenCode Zen and Go | The list names the format of each model. Gemini is left out, because it only speaks Google's format there. Go needs a conversation id |
| OpenAI | The list tells only names, so limits and efforts are written down by family |
| Anthropic | The list tells everything |
| Mistral | Refuses unknown settings and foreign ids of tool calls, so both are changed. Only the effort "high" is offered |
| DeepSeek | The list tells everything. Every earlier reply needs a field for its thinking, if only an empty one. A schema goes into the instructions, because it only knows "some JSON" |
| Qwen | Three offers with their own addresses: by use (the key belongs to a region), Token Plan and the older Coding Plan. The list tells only names, so limits and efforts are written down by family. The subscriptions forbid work that runs alone |
| A server of the user | The address comes from the user. No key is needed. It is not asked to think. An unknown window is taken as 32,000 tokens |

**Thinking goes back in the way it came.** OpenRouter sends blocks that must return whole, and DeepSeek, GLM and others want
their open thinking again. Mistral's is only shown.

**To test with the real OpenRouter,** by hand: see `integrations/with_key/tests/real.rs`. It asks four cheap models to use a
tool. Not done yet. DeepSeek and Qwen have the same test, also not done yet. The others are tried when the app uses this
core.

**To test with the real Codex,** by hand: `cargo test -p rusty-core --lib real_codex -- --ignored --nocapture`. It never
renews the sign-in.

**Special behaviour** has three places, and the loop knows none of them:
1. It only changes how a request is written: inside the bridge.
2. It is a setting only one provider has: in the constructor of its integration.
3. An app wants to use it: a small trait of its own, and an `Option` method on `Integration` that is `None` by
   default. `quota` is the first. Other integrations do not change.

- **A refused setting is corrected, not failed.** The bridge says what to adjust and `HttpModel` sends the input
  once more. Only settings change, never what the model reads.
- **A broken reply starts again from the beginning.** Tools run only after a complete reply, so nothing happens
  twice. The lost part is paid for again. It is not
  counted, because providers tell it only at the end.
- **An answer can be asked for in JSON,** through `ReplyFormat`.

| Interface | Every implementation must |
|---|---|
| `Login` | Send the user only to the provider, save only after the provider said whose account it is, and leave nothing behind when dropped |
| `SignIn` | Renew before the credential ends, only once at a time, and save it before using it. When that is refused, look once whether another program renewed it |
| `Model` | Send events that together equal the `Reply`. Return an error when the reply ends early |
| `Integration` | Return a model without network access from `model`. Request the credential only when a call is made. Give a careful guess for an unknown limit |
| `Bridge` | Decide nothing about permissions, retries or the repair of tool calls. Correct the same setting only once. Turn away input it cannot express, instead of leaving it out |
| `ReplyDecoder` | Give only events; the reply is made from them. Give each call a unique id and exactly one `ToolCallReady`. Mark broken arguments as broken. Report usage as the total so far, and an unknown number as unknown |
| `Transport` | Report the status and body on failure, except when secrets were sent. Follow no redirect. Apply the time limit between frames, not only at the start |

## 10 Host

Code: [`protocol/app/host.rs`](crates/core/src/protocol/app/host.rs)

- **Credentials are separate from `Host`,** so only models can ask for them and a tool never can.
- `show_progress` is gone from `Host`. Apps read `RunHandle` instead, so there is one stream.

- **A question always has exactly one recommended answer,** which Auto mode takes. The answer says who gave it. What the user
  answered is a fact (`UserAnswered`), so that an open goal takes it in. What Auto mode answered is none.
- **"Allow for session"** is remembered by the core, for one chat and until the app closes. It covers a whole
  program only when that just looks, such as `grep`, and otherwise one exact command. It never allows something the pass
  refuses.

**A `Host` must** treat a closed window as "no answer" and "refused", never as "approved". **`Secret`** cannot be
printed or saved, and is cleared from memory when dropped.

## Patterns

| Pattern | Used for | Rule |
|---|---|---|
| Builder | `CoreBuilder`, `RecipeBuilder` | Required values go in `new`. For three or more optional values; otherwise a plain function |
| Factory | `Integration` | When the thing is created during a run or from a name |
| Strategy | `FinishCheck` | Several ways to do one thing, chosen while building the core |
| Decorator | `Retrying`, `Shielded`, personal edits over built-in parts | Adds one behaviour, keeps the same trait |
| Adapter | Old tools, old events, `Typed<T>` | Only translates |
| State machine | The loop (`Next`) | An enum and one `match`, no hidden transitions |
| Pure core, I/O outside | Steps, bridges, gatekeeper, `Toolbox::decide` | Decisions are tested without disk or network |
| Own type for each id and unit | Ids, `WorkspacePath`, `Tokens`, `Secret` | A wrong value does not compile, or cannot be created |

**Not used:**
- *Global state or singletons.* Everything arrives through a constructor.
- *Looking services up by name or type at run time.* It hides what a component needs.
- *An internal message bus.* You could no longer follow a message by reading the code.
- *Builders whose type changes at each step.* They are safe, but hard to read, and so are their errors.
- *Macros of our own.* They hide code from the reader and from search.

## Coding standards

These start from zero. The existing code, its layout and its checks are not a reason for any rule here, so each
rule gives its own. If the reason does not convince, the rule goes. "Review" means no tool can check it.

### Size and shape

| Rule | Why | Enforced by |
|---|---|---|
| A file has at most 300 lines | It can be read in one sitting, and a limit forces a split by job | `xtask` |
| A function has at most 40 lines | It fits on one screen | clippy `too_many_lines` |
| At most 5 parameters | More usually means a missing type | clippy `too_many_arguments` |
| One main type or trait per file, and the file has its name | You find code from the file list | Review |
| `mod.rs` holds the component's explanation and public names, no logic | Opening a folder tells you what it is | Review |
| A folder holds at most about ten files; then it is split by topic | The file list shows what belongs together | Review |
| Tests are in their own file beside the code | The file limit then measures real code, and reading is not interrupted | `xtask` |

### Names

| Rule | Why | Enforced by |
|---|---|---|
| Use the words of these two documents | One word per idea, so search finds everything | Review |
| No `Manager`, `Helper`, `Util`, `Processor`, `Handler`, `Common`, `Misc` | They say nothing, so anything ends up in them | `xtask` |
| No abbreviations except common ones such as `id` | The reader should not have to decode | Review |
| Functions that do I/O are named after the action: `load`, `save`, `send` | You see where the outside world is touched | Review |

### Types and errors

| Rule | Why | Enforced by |
|---|---|---|
| No `unwrap`, `expect` or `panic` outside tests | One bad input must not end every run in the process | clippy |
| No `unsafe` | Nothing in this crate needs it | `forbid(unsafe_code)` |
| Decisions use enums, never text comparison | The stop reason shows how provider words leak in | Review |
| No `bool` parameters | `start(true, false)` cannot be read | clippy `fn_params_excessive_bools`, limit 0 |
| A `match` on our own enums lists every case | A new case then shows every place that must handle it | clippy `wildcard_enum_match_arm` |
| One error enum per component, with a case only when the caller acts differently | Errors stay useful instead of being passed along | Review |
| An ignored `Result` has a comment saying why | Silent failures are the hardest to find | clippy `let_underscore_must_use`, review |

### Async

| Rule | Why | Enforced by |
|---|---|---|
| Everything that waits takes a `RunScope` or has a time limit | Cancel must always work | Review |
| No lock is held while waiting | It can stop every run | clippy `await_holding_lock` |
| A background task has an owner that stops it and collects its result | Otherwise it outlives its run and its errors vanish | Review |
| Channels have a size limit, and the code says what happens when full | Memory cannot grow without limit | clippy `disallowed_methods` |

### Comments and documentation

| Rule | Why | Enforced by |
|---|---|---|
| Every component starts with the five headings from the design | Decisions and weak spots are visible where they apply | `xtask` |
| Every public item is documented, every trait with its contract | An implementation can be written without reading another one | `missing_docs`, review |
| Comments say why, not what, and hold no history or ticket numbers | Those become wrong; Git keeps the history | Review |

### Tests

| Rule | Why | Enforced by |
|---|---|---|
| Every trait has a contract suite that every implementation runs | "Implements the trait" then means "behaves correctly" | `xtask` |
| Fakes pass the same suite | A wrong fake makes wrong tests pass | `xtask` |
| Decisions are tested as input and expected result, without fakes | Fast, and they read like a table of rules | Review |
| A test name states the behaviour: `a_cut_off_reply_is_an_error` | A failure explains itself | Review |
| No real network, clock or waiting in unit tests | They must be fast and never fail by chance | Review |
| A bug fix starts with a failing test | It proves the cause was found | Review |

### Considered and left out

- *A test coverage percentage.* It rewards tests that check nothing. Contract suites are the goal instead.
- *All of clippy's pedantic rules.* Too much noise; we name the ones we want.
- *A fixed number of comments.* A clear name is better.

### A change is done when

1. Its interface section here is Agreed, and the code matches it.
2. The contract suite and all checks pass, with no warnings.
3. Someone can explain the change by reading only the files it touches and `protocol`.
4. No switched-off check was added without a reason beside it.

## How we work through this

For each section: discuss it, change it, mark it Agreed. Then write the traits and types with their contract
suite, and only then the implementation. The order below lets each section rely on agreed ones.

1. Rules for interfaces, patterns and coding standards
2. Protocol and host
3. Models
4. Tools
5. Context and session storage
6. Recipe and gatekeeper
7. Loop and front door
8. Skills

## Decisions

Agreed on 2026-12-26:

1. One function per step. The earlier idea of three parts behind one interface was dropped while building.
2. Bridges do no I/O; the shared `HttpModel` sends.
3. Credentials are separate from `Host`, and apps read `RunHandle` instead of a progress callback.
4. The secret scan is a wrapper around the model, and always the outermost one.
5. Size limits: 300 lines per file, 40 per function, 5 parameters.
6. The core is a new crate. The old crates are removed when nothing uses them.
7. **Auto is optional.** JEV rates a request as light, standard or heavy, and the user has set a model for each. Without a
   rater, apps do not offer Auto and the user picks a model. If rating fails, an open chat keeps its level, and in a new
   one the user is asked to pick a model. JEV is one `WorkRater`; others can be added.
8. **A finished background job goes to the inbox,** and the model reads it at its next turn. The run waits for jobs
   that end by themselves before it finishes, at most 30 minutes, and stops the others. After 30 minutes the job is
   stopped and the model is told. A job that goes on is left alone. Its result goes to the run that works in the chat then,
   or waits for the next one.
9. **Virtual mode stays.** Changes are saved beside the chat and the user decides what to keep. Commands are refused.
10. **A failed tool changes no file, in every mode.** All changes of a call are made together or not at all. This
    does not cover what a command changes.

Made while writing the code, and still to be looked over:

1. **`ToolRunner` is new.** The loop held a `Toolbox`, which broke the rule that it sees interfaces only.
2. **A tool lists several kinds of access, not one,** because a command may also use the network. A tool that
   lists none is refused.
3. **`next_input` also receives the tools and reply settings,** because the descriptions count towards the window.
4. **An unknown stop reason is a problem, not "finished".**
5. **Limits are off unless the request sets them.**
6. **Each model carries its provider and credential** (`ModelRef`), so Auto may use a different provider for each
   level.

## Not decided yet

- Whether the facts for a run stay in the history, so that the cache and hidden thinking also work in the next run.
