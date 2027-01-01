# Core redesign

Status: draft for review, updated 2026-12-27. The interfaces are in
[crates/core](crates/core), and part of them is built; [CORE_INTERFACES.md](CORE_INTERFACES.md) says which.

**Where the code is.** Since 2026-12-29 this repository holds the new core and the 16 analysis crates, and nothing
of the old core. "The old core", "the old crates" and "55 crates" below mean `traian18/rusty-core`, which stays as it
is for the last version of the old IDE. The new IDE is written in GPUI, in the repository `Rusty-IDE/rusty-ide`.

This is the overall design. The interfaces, what each implementation must do, the patterns and the coding
standards are in [CORE_INTERFACES.md](CORE_INTERFACES.md). Where a code sketch here differs from
`crates/core`, the code is the newer one.

## Why

The core works, but its structure does not explain it:

- It has 55 crates, and following one message means reading at least five of them.
- The loop is written as "apply a command, dispatch effects", so its steps are not visible.
- The text the model receives is assembled in at least eight places in the core and in the IDE's
  TypeScript.
- Tools and model calls exist twice, once in the core and once in the IDE.
- The reasons behind the design are in documents, not next to the code.

A person who opens the code should see how a request becomes work, what the system remembers, and why
it was built that way, including where it is weak.

## Scope

**Build one new crate that holds the basic agent, and leave the rest alone.** The first goal is a small
running core that one person can follow. This is not a refactor of all 55 crates.

- **In the new crate:** the loop (with recipe, gatekeeper and sessions), context, skills, tools, protocol and
  models.
- **Unchanged:** the deterministic code analysis, workflows and transports.
- **Later, one at a time:** other functions are moved or grouped only when that makes them easier to read.

## Summary

```text
IDE / other app
   │ request                    Host: approvals, questions, progress, credentials
   ▼
RECIPE ──► GATEKEEPER ──► LetIn ──► EXECUTOR
   ▲          │            (saved)           1 prepare turn  ◄──► CONTEXT
   │          └──► Rejected                  2 ask model     ───► MODELS
CONTEXT parts      (with reasons)            3 run tools     ───► TOOLS
                                             4 check finish
                                             5 finish
```

- The **recipe** says what is wanted.
- The **gatekeeper** decides what may happen.
- The **executor** does it and applies the gatekeeper's rules to what actually happens.
- **Context** decides what the model sees.

Code sketches show the intended shape. Names and signatures may change once they compile.

## How decided each part is

| Topic | Status |
|---|---|
| Strict steps; recipe → gatekeeper → event → executor | Agreed |
| The gatekeeper does not judge individual tool calls | Agreed |
| Some checks run during the run | Agreed |
| Context is a separate component behind an interface; the run halts to compact | Agreed |
| Pinned messages are always in the input, word for word, also after shortening or undo | Agreed |
| No background summary, no JEV rating of messages; old file copies go only when a chat is shortened | Agreed |
| One new crate for the basic core; code analysis stays as it is | Agreed |
| The core crate holds the loop, context, skills, tools, protocol and models | Agreed |
| Personal prompt edits first | Agreed |
| Core owns tools; every malformed call is refused and none is repaired | Agreed |
| Core owns model calls | Agreed |
| One general `Model` interface that every integration implements | Agreed |
| Each integration has its own bridges, one per data format; everyone reads one reply stream | Agreed |
| Each integration lists its own models; a chosen model that is not listed is still tried | Agreed |
| What only some providers offer is an optional part of `Integration` | Agreed |
| A reply that breaks halfway starts again from the beginning | Agreed |
| "Ask first" rules stay; `conversation_id` per chat and `run_id` per message | Agreed |
| A finished background job goes to the inbox; the run waits for it before finishing | Agreed |
| Virtual mode stays; a failed tool changes no file in any mode | Agreed |
| Four file tools keep their names: `read_file`, `list_files`, `search_codebase`, `apply_changes`. The last one replaces `edit_file` and `write_file` | Agreed |
| Any language can be checked. How a project is checked is a description, not code: 17 come with the core, and the model saves new ones in `.rusty/checks.toml` | Agreed |
| Every change is followed by a quick check of the projects it belongs to. It cannot be turned off by the model, and the changes stay when it fails | Agreed |
| Smart search and smart reading stay: a small model finds the patterns or lines, so the expensive one reads less. Without it, the words of the request decide | Agreed |
| Long web pages are read the same way: with a request, only the lines about it come back, word for word | Agreed, built, 2026-12-30 |
| So is the full output of a command, with a request to `read_output`. The user can switch the small model off for each of the four | Built, 2026-12-31 |
| A result that repeats an earlier one only points to it, and a file that was read before shows only its changed lines | Built, 2026-12-31 |
| The agent can ask JEV to decide between several ways, with the tool `decide`. The user says how sure it has to be | Agreed, built, 2026-12-30 |
| A file is replaced in one move and only when it is as expected, also when virtual changes are kept | Agreed |
| Search and listing skip what Git ignores, dependencies, build results, and hidden folders except `.github` | Agreed |
| The first request, pinned, newest and essential messages are never summarised | Agreed |
| An input the provider refuses as too long is shortened and sent again, at most 3 times | Agreed |
| A stopped reply is saved and marked | Agreed |
| Chats, events and leases are one database file per project, ignored by Git | Agreed, built |
| Full model inputs are never saved, only what they were built from | Agreed, built |
| A database the user connects gets a second copy; `.rusty` keeps the main one | Agreed, later |
| Old traces of the IDE are deleted after 30 days (a setting) and above 500 MB per project; chats never | Agreed, built in the IDE |
| Old chats are converted when first opened; the old file is deleted together with its chat | Agreed |
| The app's settings of a chat are saved with it; the core never reads them | Agreed |
| The task list and explored files come from the saved entries | Agreed |
| The user is asked before a change would lose at least half of a file of 20 lines or more, or touch an existing `.env` or key file. Auto mode agrees. Nothing changes a `.git` folder | Agreed |
| Commands are approved when they start, whichever tool starts them; the request shows the risk | Agreed |
| A command we do not know is rated elevated; "allow for session" covers a whole program only when it just looks | Agreed |
| Approval comes first, then the wait for another build | Agreed |
| A command that is stopped gets 2 seconds to clean up; no output is written to log files | Agreed |
| Long command output is shortened by rules: any output, tests, cargo, Git changes and commits, lists of files and found lines, and what package managers, build tools, containers and Terraform say beside the matter. The full output stays readable in its chat until the app closes | Agreed |
| A command can run in the background; its result comes by itself, so no tool waits for its end | Built, to be confirmed |
| A job can go on after the answer (`goes_on`). It belongs to the chat, has no time limit, and ends with the app. The next run reads its result | Agreed |
| `background_job` waits for a text or an open port, at most 10 minutes, and types lines into a program. The user is asked about each line | Built, to be confirmed |
| `run_check` also corrects format and lint and installs what the project needs. These say DONE, and prove nothing about the code | Built, to be confirmed |
| `run_app` starts an app, waits until it is ready and sends it requests, only to this computer. Every skill has it, because `build` is the usual one and needs it | Built, to be confirmed |
| `open_page`, `use_page` and `look_at_page` use the pages of an app on this computer in the Chrome that the user has, in a window they see. The user is asked about an app that `run_app` did not start. `look_at_page` can also take a picture of the page or of one thing on it. The user can watch the page and each step in a tab of the IDE, and stop the agent there | Built, to be confirmed |
| `repeat` runs a command up to 1000 times and says how often it failed, and how many passes prove a correction. It can compare two | Built, to be confirmed |
| `find_commit` finds the commit that broke something, in a copy of the repository. Both ends are tried first | Built, to be confirmed |
| `read_log` reads logs of any size and shows each kind of error once | Built, to be confirmed |
| `profile` shows where time and memory go, with the profiler of each language. `profilers.toml` describes them | Built, to be confirmed |
| A yes to a command counts for the whole tool call. Nobody is asked when Git moves a copy of ours to another commit | Built, to be confirmed |
| `library:NAME/…` is a path into the source of a library, in the version of the lock file. It can only be read, and nobody is asked | Built, to be confirmed |
| Calls that only read files run together; anything else runs alone and in order | Agreed |
| IDE tools move into the core one at a time: files and commands, checks and `apply_changes`, the rest | Agreed |
| Pause lets the current step finish, then holds | Agreed |
| Stop, and a tool's own time limit, give it 10 seconds to end | Agreed |
| The model sees only the tools the run may use | Agreed |
| A tool that crashes fails only its own call | Agreed |
| Finish checks send the agent back 3 times, and up to 20 more while files change | Agreed |
| Each loop step is one function; the finish checks are `tasks_done`, `tasks_not_dropped`, `no_failed_check` and `cases_closed`, and they only read facts | Agreed |
| A cut-off reply is kept and continued; two bad replies in a row fail the run | Agreed |
| After a crash the run is marked interrupted and the chat is free after 30 seconds | Agreed |
| An app can reconnect to a running run | Agreed, built |
| A run can be undone as a whole. It changes files on disk, so that checks see them, and the originals are kept. Changes only in memory were rejected: commands would see the old files | Agreed |
| A failed or stopped run stays open until the user picks continue, keep or undo. The next message counts as continue | Agreed, built |
| The changes of a finished run stay open until the user keeps or undoes them, all or in parts. Messages in between do not end that, because the user may ask about them first | Agreed, built |
| The model is told when it is in plan or virtual mode | Agreed, built |
| Changes of virtual mode are saved beside the chat until the user keeps or undoes them, also after a finished run | Agreed, built |
| A chat with open changes cannot switch between virtual mode and the others. The user decides first. Changes of a finished run are not in the way | Agreed, built |
| The model no longer sees an undone run, only a short note about it. The user can still read all of it | Agreed |
| A model call is tried 3 times, and for about a day while a plan is built. A wait of more than 60 seconds ends the run and names the time | Agreed |
| Codex needs no downloaded program, only for signing in | Agreed, tried for real |
| The core signs in to subscriptions, starting with Copilot; an app only shows the code and keeps the tokens | Agreed, built |
| Tools are created before the gate; one that does not say that it starts commands never can | Agreed, built |
| Each request says whether the user or the agent asked, because some Copilot subscriptions pay per message | Agreed, built |
| Providers with a key share one implementation. GitHub Models is gone, because GitHub closed it | Agreed, built |
| Facts for a run stay after the latest message of the user, so the cache and Claude's hidden thinking work during a run | Built |
| Keep those facts in the history, so that both also work in the next run | Open |
| Efforts are low, medium, high, extra high and max. "Ultra" is left out | Agreed |
| The user is told once per run when a secret was found, also when it was hidden | Built, to be confirmed |
| A goal is one long run, and a reviewer decides when it is reached. This replaces "goals stay above the loop; each pass is a normal run" | Agreed, built, 2026-12-29 |
| The base prompt and the skills tell the agent when to use helpers | Agreed, built, 2026-12-29 |
| A new kind of workflow: one Markdown file that says what must be true, and leaves open how. All steps share one chat | Built, 2026-12-29 |
| Very large work begins with a plan: a file of the same form in `.rusty/plans`, whose steps are milestones. The agent writes it, and only the user can start it | Agreed, built, 2027-01-01 |
| No guides. The model opens a skill itself, with one tool, when the work changes; it replaces the open one | Agreed, 2026-12-28 |
| Auto picks one model for each message, which stays for the whole run. It is not asked again when a run is stuck. This replaces "the same chooser is asked again" | Agreed, built, 2026-12-29 |
| Skills are Markdown files; `build` is reserved; no preferred model and no permissions | Agreed |
| No behaviour profiles and no switchable behaviours | Agreed |
| Neutral base prompt, one open skill, sub-agents for separate work | Agreed |
| The gatekeeper (`let_in`, `RunPass`) is plain functions, not a subsystem; no hooks and no rules for single commands | Agreed |
| Reading and editing run, each command asks; the default rules are one table | Agreed |
| MCP tools run without asking, as today | Agreed, built |
| The official library `rmcp` speaks MCP; the core only has a bridge to it | Agreed, built |
| Every request says which tools it wants; there is no default | Agreed |
| Sub-agents read only unless more is asked for, and cannot start sub-agents | Agreed |
| Auto mode is answered by the app and is not part of the pass | Agreed |
| Stage 0: compare old and new core on the same 10 tasks | Agreed |
| The old workflows are dropped, with their editor. The Markdown workflows replace them | Agreed 2026-12-29 |
| The canvas is dropped | Agreed 2026-12-29 |
| The IDE gets a new user interface in GPUI, in a project of its own | Agreed 2026-12-29 |
| The new core moves to the GitHub organisation `Rusty-IDE`, where the website is | Agreed 2026-12-29 |
| Everything else in this document | Proposed |

## Technical context

What the code does today, and why it matters here:

- **Loop:** `runtime/src/agent_runner.rs` receives commands, `agent-core` turns each into effects, and
  `agent_runner/dispatch.rs` carries them out. Tools can start while the model is still replying.
- **State:** `AgentState` (`agent-core/src/agent_state.rs`) has 20 fields in one flat list. The runner
  holds more, such as cancellation tokens and the wait budget.
- **Missing policy:** `SessionBuilder` restricts tools only when an `ExecutionPolicy` is given
  (`engine/src/session_builder/assembly.rs`, `root_toolset`). Without one, registered tools are not
  restricted.
- **Tool names in lists:** `agent-core/src/tool_alias.rs`, `agent-core/src/execution_policy.rs`, the
  IDE's `host_tools.rs` timeouts, and a `shell.exec` special case in `agent_runner/tool_run.rs`.
- **Unknown tools:** a name the session does not offer gets `PermissionDenied`, which misleads the model.
- **Broken tool JSON:** the OpenAI and Anthropic providers turn it into a non-retryable
  `ModelError::Protocol`, which fails the model request.
- **Secrets:** `SecretShieldBackend` scans every outgoing request. This stays.
- **Cache key:** `model-backend/src/backend/execution.rs` uses the run id, so each message in a chat
  gets a different key.
- **History:** the core cannot load past messages. The IDE flattens them into one text block
  (`promptHistory.ts`), which is why there are two compaction systems.
- **Model calls:** ordinary API providers are called from TypeScript by default. Some routes, Codex and
  GitHub Copilot use the core.
- **Tests:** about 2,160 test functions in the crates.

## The core crate

Today one message passes through eight crates (`protocol`, `engine`, `runtime`, `agent-core`, `context`,
`model-backend`, `tool-api`, `session-store`), about 54,000 lines with their inline tests. The new crate is
`crates/core`, and its folders follow the message:

```text
core/src/
  lib.rs           the map: how a request becomes work
  protocol/        the data and interfaces they share, in one folder for each component that shares them
    app/  basics/  context/  models/  run/  skills/  tools/
  recipe.rs        what is wanted
  gate/            whether a request may run, and what it may do
  run/
    mod.rs         the loop
    state.rs       the state groups
    steps/         prepare_turn, ask_model, run_tools, check_finish, finish
  session/         ids, lease, saving
  context/         what the model sees
  skills/          the built-in skills, and finding those of the project
  tools/           how a tool is written, and where tools come from
    built_in/      the tools themselves: reading/  searching/  changing/  running/  and listing
    calls/         what happens to one tool call
    commands/      running programs, and asking the user first
    jobs/          work that goes on in the background
    files/         reading, listing, searching, changing files and undoing it, also in virtual mode
  analysis/        three questions about the project, answered by the app that knows it
  deciding/        the tool that decides between several ways
  models/          integrations, their models and quota
    sending/       a request to a provider, and its reply
    signing_in/    how an integration proves who the user is
    integrations/  formats/
    jev/           how hard the work is, for Auto, and which way fits, for `decide`
```

### What stays outside

| Existing crates | What happens |
|---|---|
| 16 analysis crates (`code-analysis`, `code-health`, `findings`, `frameworks`, `git-analysis`, `guidelines`, `infra-analysis`, `lang-*`, `repo-model`, `repo-wiki`) | Unchanged. None depends on the old runtime |
| Specialised tools: Git, repository, code, debug, binary, trace | Stay in the old repository. What is needed is written anew in `tools/` |
| `workflow-*`, `specs`, `goals`, transports | Stay in the old repository. The new workflows and goals are small parts of the core and share nothing with them |
| `protocol`, `agent-core`, `runtime`, `engine`, `session-store`, `context`, `skills`, `tool-api`, `model-backend`, providers | Stay in the old repository. The core replaces them |

The repository tools are part of the core. The analysis they ask stays in its own crates and in the IDE.

### Decision: the core has its own protocol

The old `protocol` crate served tools, transports and workflows that the core does not have. The core therefore
defines its own small protocol.

### Decision: one crate, with folders as the boundaries

**Why.** The basic path can be read from top to bottom in one place. `lib.rs` names each part in the order
a message meets it.

**What we rejected.**
- *Merging all 55 crates into 8.* Most of that work would not make the loop easier to follow.
- *A crate for each core part.* That is the problem we have today.

**Known weaknesses.**
- The compiler does not enforce boundaries between folders. A test must check that `run` uses context, tools
  and models only through the interfaces in `protocol`.
- Every provider and tool added makes the crate slower to compile. Measure it at each stage.

## Recipe

**What it does.** Turns any request into one shape and fills in defaults. It decides nothing and
starts nothing.

**State it owns.** None.

```rust
struct Recipe {
    conversation: ConversationId,
    message: UserMessage,
    models: ModelChoice,        // one model, or the models Auto may choose from
    credential: CredentialName, // a name, never the secret
    context: ContextDraft,      // labelled parts, see Context
    skills: Option<RunSkills>,
    tools: WantedTools,         // usual, only these, all but these, none
    smart_tools: SmartTools,    // which tools may ask the small model: reading, searching, web, outputs
    mcp_servers: Vec<McpServer>,
    mode: Mode,                 // execute, plan, virtual
    limits: Limits,
    secrets: SecretPolicy,      // off, warn, mask, block
    parent: Option<RunId>,      // set for a sub-agent
}
```

**Why it is built this way.** Every app sends the same thing, so the gatekeeper has one input to check.
The IDE's `SessionRecipe` already proves the idea.

**What we rejected.** Letting each app build a session through many builder calls, as
`SessionBuilder` does. Nothing then holds the full request, so it cannot be shown or saved.

**Known weaknesses.** It is a wide structure that every new feature will want to extend.

## Gatekeeper

**What it does.** Checks whether a request may run and writes down what the run may do. A recipe goes in. A
`RunPass` comes out, or every reason for refusing. It is plain functions in `crates/core/src/gate/`, without I/O or
waiting:

```rust
fn let_in(run: RunId, recipe: Recipe, available: &Available) -> Result<RunPass, Rejection>;
```

`Available` lists the models, tools, skills and finish checks that exist, and the parent's pass for a sub-agent.
`let_in` reads top to bottom:

1. **Inherit:** a sub-agent takes over its parent's mode, secret policy and remaining limits.
2. **Decide about every tool:** allowed, perhaps without some extra access, or refused with the reason.
3. **Reject** the request when anything makes it impossible, with all reasons at once.
4. **Write the pass,** with warnings, and without context about tools that were refused.

`start_run` saves the result as `LetIn` or `Rejected`, then starts the executor.

**State it owns.** None.

**Why it is built this way.** Permission decisions are in one place, are the same for every app, and can be read
afterwards in the event. Each file answers one question, and each rule is tested as input and expected result.

**What we rejected.**
- *The name planner.* Plan mode and plan documents are something else.
- *Judging every tool call.* Once the checks pass, the run may proceed. The executor looks the rule up.
- *A subsystem* with its own service, stages or state. A small request such as "fix this typo" should pass through
  one readable function.
- *Hooks for apps, rules for single commands, and asking before a whole tool.* Nobody uses them. Every command asks.
  They can be added later without changing the rest.
- *A broadcast event.* A listener could miss it, or two could run it. It is saved first and then given to one
  executor.

**Known weaknesses.**
- The gatekeeper cannot see MCP tools before connecting, so it can only give one rule for each server. The rule is
  applied to each tool after connecting.
- `RunPass` has many fields, and every new feature will want to add one.

## Executor

**What it does.** Works through one request in five steps.

```rust
loop {
    hold_while_paused(..).await?;
    if stopped { next = Next::Finish(Cancelled); }
    next = match next {
        Next::PrepareTurn     => prepare_turn(..).await?,
        Next::AskModel(input) => ask_model(input, ..).await?,
        Next::RunTools(calls) => run_tools(calls, ..).await?,
        Next::CheckFinish     => check_finish(..).await?,
        Next::Finish(outcome) => return finish(outcome, ..).await,
    };
}
```

| Step | What happens | Next |
|---|---|---|
| 1 Prepare turn | Add waiting messages, check limits, choose the model, get the input (this may compact) | 2, or 5 at a limit |
| 2 Ask model | Send the input and record the reply. The wrapped model scans for secrets and shows the text as it arrives | 3 with tool calls, 4 with an answer, 1 when the reply is not usable |
| 3 Run tools | Check each call, run the allowed ones, record every result | 1 |
| 4 Check finish | Wait for background jobs that end by themselves, run the completion checks of the pass, then the review of a goal | 5, or 1 with the reasons |
| 5 Finish | Record the outcome and free the conversation | end |

Each step is one file with one function, which returns what comes next. It saves what it did before it returns. Rules
that only count and compare, such as limits and rounds, are small functions of their own, so they can be tested alone.

**Interruptions.** The loop looks at them between steps. A stop also ends what a step is waiting for:

| Message | Effect |
|---|---|
| Stop | End the current work, go to Finish |
| New user message | Stay in the inbox until the next Prepare; end an `agent_wait` early |
| Pause | Finish the current step, then hold |
| Permission answer | Goes straight to the tool that asked, not through the inbox |

**State it owns.** Only for the length of a run:

| Group | Holds |
|---|---|
| Progress | Requests, facts, last answer, unusable replies, finish rounds |
| Used | Turns, tool calls, tokens, cost, time |
| Inbox | Messages and job results waiting to be read, and whether the run is paused |

Running jobs are known by `Jobs`. A sub-agent is a tool call that takes long. A run returns its outcome, its answer and
its facts, because the agent that started it needs them.

**Why it is built this way.** The loop reads like the description of the product. A stopped run ends in one place, so
no step has to think of it.

**What we rejected.**
- *Keeping commands and effects as the visible structure.* It is well tested, but it hides the steps.
- *One interface for all steps, with `decide`, `carry_out` and `apply`.* Nobody used the steps through it, and each needed
  three functions and two types.
- *An event for every step that starts.* It was 29% of the lines in today's logs, and the events around it say the same.
- *Starting tools during the reply.* It can save time, but "which step are we in?" then has two answers.

**Known weaknesses.**
- Tools start only when the whole reply is there. 93% of replies with tool calls hold one call, so it costs little.
- Limits are looked at between turns, so a long reply or tool can go past them. The time limit leaves out
  pauses and the time the user takes to answer a question.
- A provider that asks for a long wait ends the run. All 6 failures in 312 saved runs were of this kind. The chat is
  saved, so the next message continues it.
- An agent can cancel a task on its list instead of doing it, and the finish check then passes.
- With the whole core in one crate, the compiler no longer keeps I/O out of decisions. Reviews have to.

## Sessions, ids and consistency

| Id | Lives for | Used for |
|---|---|---|
| `conversation_id` | The whole chat | History, context, cache key |
| `run_id` | One request | Pass, events, cost, cancel |

- The executor loads what it needs and saves as it goes. It keeps nothing after Finish.
- **One active run per conversation**, held by a lease that expires if the app crashes.
- **Version numbers:** each save names the version it was based on, and an outdated save is refused.
- **After a crash,** a tool call without a result is given the result "interrupted; it may have partly
  run", so the history stays valid and the model knows to check.
- **Shared services** (rate limits, MCP connections, stores) are passed in, never hidden globals.
- **Shared files:** replacing a piece of a file needs the old text to be there exactly, and rewriting a file needs the
  version the model last saw. Otherwise the change is refused, so newer work of the user is not lost. Commands can still
  change files without this check.

The conversation is stored by `context`, and the run's events by `session`. An entry is recorded in the
conversation first, and the run event refers to it, so the conversation is right if the two disagree.

## Context

Built and tested. The code is in [crates/core/src/context](crates/core/src/context); start with `chat.rs`.

**What it does.** Chooses, orders, stores and shortens everything the model sees, and reports how.

```text
context/
  chat.rs         record an entry, build the next input
  parts/          texts.xml with every fixed text, and the user's edits
  compose/        fixed parts, size, reports, work notes, learned limits
  conversation/   the store, and what is visible of the entries
  compaction/     shortening
```

**State it owns.** The conversation: every entry, every compaction, the pins. Personal edits of texts. Limits learned
from providers, until the app closes.

**Saved entries never change.** What the model sees is worked out from them for every input. So an undone attempt or a
summary only changes the view, and the user can always read everything.

### Order and cache

Base prompt, skill, tools, history. The facts for this run, such as the open file, come right after the latest message of
the user and stay there while the run goes on. The provider's cache works only when the start of a request is the same as
before, so nothing that changes comes earlier. The cache key is the
conversation id.

### Texts

- All fixed texts are in one file, `texts.xml`. It has only text, contexts, `include` and `needs`; any other logic is
  Rust. A mistake in the file is refused, never ignored.
- The base prompt is new and short, about 700 tokens. It does not repeat what the tools say about themselves. **It has not been
  tried with a real model yet.** The comparison on 10 tasks decides.
- A personal edit is saved with a fingerprint of the text it replaced. If ours changes, the edit is still used and the
  app shows both. Permissions are never expressed in a text, so an edit cannot give more access.

### Pins

**A pinned message is always in the input, word for word,** also when the chat was shortened or the work around it was
undone. Pins are read again for every input, so one set during a run counts from the next turn, and pinning a message that was
already summarised brings it back. A pinned tool result without its call is shown as a note. When the pins do not fit,
the run ends and says so; they are never cut silently.

### Undone work

An `Entry::Undone` hides everything from its first entry on. The model reads a short note instead: how the attempt ended
which commands ran, and which files the user kept. Every compaction is kept, so the latest one from before the attempt counts again.

It begins with the first run since the user decided last and covers every run after it. All of it can be undone until the user
keeps it, however many messages follow. Only the originals are kept for finished work, not the copy of the project. When the user wrote
again after finished work, or kept a part of it, nothing is hidden: the model reads a note that its changes are gone, because what was said
about them still counts. In virtual mode it begins with the first
run since the user last decided, so undoing also hides finished answers from there on. The order is: put the files back,
add the entry, forget the originals. After a crash in between the user is asked again, and doing it twice changes nothing.

### Repeats

A result that is word for word the same as an earlier one is shown as a short pointer to it. When a file is read again that the
model saw whole, it gets only the lines that changed since. In both cases it gets everything when it asks once more, because
then it needs it.

Only the new result becomes shorter. What the model has read before stays the same, and with it the provider's cache. The
saved conversation has every result in full. Never shortened this way: results below 1,000 characters, pinned ones, and
instructions such as a skill. A result that was summarised away or cut is not pointed to.

### Shortening

At 80% of the window the run waits, shows "Compacting", and makes the conversation smaller, to 60% if it can:

1. Old copies of files that were read again become one line. No model is needed.
2. If that is not enough, the small model (or the run's own) summarises the older part. The first request, the latest
   one, pinned messages and the newest part stay. The task list and the names of files are added from the saved
   facts, so a summary cannot lose them.
3. If no summary can be written, the older part is left out and the model is told.
4. If it is still too much, the middle of long tool output is cut.

When a provider says "too long", its limit is remembered and the conversation is shortened at once, at most 3 times.

The size is what the provider said with the last reply, plus an estimate of what was added. In saved runs that was
within 1% in 95 of 100 cases.

**What we rejected.**
- *A summary prepared in the background.* In 269 saved runs no chat was ever shortened, so it is not worth its
  difficulty.
- *Taking out old copies of files all the time.* It breaks the provider's cache, which we estimate saves more. A new copy is
  shortened instead, see [Repeats](#repeats).
- *JEV rating old messages.* Nothing to rate yet. It can be added when a summary is seen to lose something important.
- *Work notes in every input.* Without a summary the model still sees everything they say.
- *Slots that Rust code fills.* The repository tools give those facts when they are needed.
- *Finishing the context before the gatekeeper decides.* It could mention tools that are then refused.
- *Ending the run when the window is full.* Running commands, sub-agents and limits would have to move to a new run.

**Known weaknesses.**
- The run waits while a summary is written, at most 3 minutes. How long it usually takes is not measured.
- Every summary loses detail, and the quality can only be judged with a real model.
- Pins take up room for ever.
- Personal edits can make a problem hard to reproduce. The build report shows them.

## Tools

**What it does.** Runs everything the model can do. The basic tools (read, search, edit, command) are
in `core/src/tools` from the start. The specialised tools are used through an adapter until they move in.

**State it owns.** None in most tools. Background jobs belong to a run and end with it, except those that go on, which `LastingJobs` keeps for each
chat until the app closes. While one works nothing can be undone, and what it changes in files after its run has ended counts as
changed by someone else. A program that goes on or takes input takes no turn with builds. The full output of commands is
kept in memory for each chat until the app closes.

```rust
trait Tool {
    fn spec(&self) -> &ToolSpec;
    fn check(&self, arguments: &Value) -> Result<(), String>;
    async fn run(&self, call: ToolCall, scope: &RunScope) -> ToolOutcome;
}

struct ToolSpec {
    name: ToolName,
    description: String,
    arguments: Value,          // the schema
    access: Vec<Access>,       // what it cannot work without
    extra_access: Vec<Access>, // what it can also use
    always: bool,
    timeout: Timeout,
    old_names: Vec<ToolName>,
}
```

`Access` replaces the lists of tool names. The mode decides which kinds a run may use. A skill grants nothing.

### One path for every call

**find → permit → read → check → run → report.** This path is in the core, so no tool can
skip it, adapted tools included.

| Problem | What happens |
|---|---|
| Old name | Runs under the current name |
| Unknown name | Refused, with the names that can be used |
| Not allowed in this run | Refused, with the reason |
| Broken JSON, a wrong type, a missing or unknown field | Refused, with the problem and the schema |
| Out of time | Told to stop, with 10 seconds to report what it changed, then cut off |
| Crash | Only this call fails |

The tool's own Rust type checks the arguments, so no schema library is needed. It stops at the first mistake, so
`tools/wrong_names.rs` lists every missing and unknown field of the call. A small model needed three tries to create
one file before that, and wrote the whole text each time.

**Why it is built this way.** A new tool declares its own access, so plan mode blocks a new
writing tool without anyone updating a list.

**What we rejected.**
- *The app owning the tools.* Every new app would have to build its own file and command tools.
- *Repairing malformed calls.* A reply that was cut off could be completed into a half-written file. In 36,378 saved
  calls no repair would have helped.
- *Counting repeated bad calls in the toolbox.* The watcher sees every repeat, and running a failed check again is
  normal.
- *A script the model writes to check an unknown language.* A mistake in it could call a broken project fine, and the
  user would approve the script without seeing the real command. A description is only commands.
- *Using an earlier check result again.* In 1,942 saved checks it never happened, and the models asked for a fresh one
  718 times.
- *Marking errors as new or old.* It needs a memory of earlier checks, and was found in one saved answer.
- *A model that judges a risky change before the user.* In 38 saved reviews it never let one through, and when it said
  "go on", the user still said no in 4 of 7 cases.
- *Rating rules for `npm`, `terraform` and `kubectl`.* Words such as `delete` and `deploy` already show harm, and
  everything else that is unknown is elevated.

**Known weaknesses.**
- Moving the IDE's basic TypeScript tools is the largest piece of work here. Both versions exist until each
  move is finished.
- Only the first problem in the arguments is reported. Adapted tools check theirs only when they run.
- The model's list of tools changes with the mode, so the provider's cache starts again after a switch.
- The risk of a command is a guess. `rg --pre` can run a program and counts as looking.
- A program that does not use `DiskFiles`, such as an editor, does not take turns with it. What it saves in the same
  instant can be lost. A crash while several files are put in place can leave some new and some old.
- What tools ask the small model is counted for the limits and the cost. A question that was given up after 60 seconds is not,
  because providers tell the cost only at the end.
- Deleting a file does not ask for its version, so a file the user has just changed can be deleted.
- The review of changes judges every call alone. Many small cuts are not noticed, and lines that an earlier call moved to
  another file count as lost. Auto mode agrees to everything, and MCP tools change files without the review.
- Shortening knows how programs print. A rule could leave out a line that matters; the answer says that it was
  shortened, and `read_output` has the rest. When a program prints differently, its output is only longer.
- Kept outputs have 100 MB for all chats together, and then the oldest goes. After a restart they are gone.
- A command that is cancelled does not tell the model what it printed until then.
- A model that is used to waiting may ask for a job again and again. The tool tells it not to; this must be measured.
- A saved check command can be wrong, even one that always succeeds. Each answer names the command, the user is asked
  before it first runs, and the file is there to read. A project from someone else can bring such a file too.
- Errors are read from what programs print. When nothing is recognised, the model reads the shortened output. For a
  language we do not know, a stack trace gives several places.
- The descriptions of .NET, Go, PHP, Dart, Elixir, CMake, Deno, just, Task, Terraform and Helm are tested for the right command only,
  because these programs were not installed where they were written.
- `save_checks` loses comments in `.rusty/checks.toml`. The IDE writes the `.gitignore` of that folder and must keep
  this file in Git when it starts to use the core.
- The commands in CI files are not shown by `project_info` any more. The model reads the files itself.
- `apply_changes` offers four kinds of change in one schema. It must be tried with every provider.
- In virtual mode a new file is found even when Git would ignore it.
- On Windows only the program itself is stopped, not what it started. A program that a command leaves running after it
  ended normally is not stopped anywhere.
- A tool that ignores the stop signal is cut off, and nobody knows what it changed.
- Adapted tools do not declare `Access` themselves. The adapter holds that list, and a tool missing from it
  is refused.

## Host

The part each app provides:

- **`AskUser`** asks a question. Tools receive only this part. One tool uses it, `ask_user` (built 2026-12-29).
- **`Host`** adds `approve`. Only the core's `Approver` calls it, and it remembers and saves the answers.
- **`Credentials`** is separate, so tools never see a secret. Progress goes through `RunHandle`.

The signatures are in `crates/core/src/protocol/app/host.rs`.

An app without a screen returns no answers. Question tools are then not offered, and "ask first" means
refused.

**How the agent asks.** `ask_user` takes one question, the answer the agent recommends, and one to three others. The user
picks one or writes another. The run waits as long as it takes, and its clock stands still.

- *Worked out answers are required.* In 37 saved questions of the old core, the bad ones offered nothing to act on, such as
  "Provide expected limits", and Auto mode then picked exactly that.
- *Auto mode takes the recommended one,* and the agent is told that the user has not seen the question.
- *It is never a permission.* Commands and changes are still approved in their own way.
- *A goal hears the answers.* The reviewer does not see the conversation, so it would ask for what the user has just left out.

What we rejected: several questions at once, because later answers often depend on the first; answering for the user after
some minutes, because Auto mode does that; and choosing for the user. When the agent only wants to compare
ways, it uses `decide`, see below.

Its weaknesses: the core sees that there are answers, not that they are good. Without Auto mode, a run stands still while
the user is away. When the app closes, an open question breaks the run off.

## Models

**What it does.** Gives the loop one way to call any model. Each integration (Anthropic, OpenAI, Codex,
GitHub Copilot, compatible servers) implements the same interface.

**State it owns.** For five minutes, the list of models of each account.

```rust
trait Model {
    fn info(&self) -> &ModelInfo;
    async fn reply(&self, input: ModelInput, stream: ReplyStream) -> Result<Reply, ModelError>;
}

struct ModelInfo {
    name: ModelName,
    context_window: Tokens,
    max_output: Tokens,
    can: Abilities,       // images, reasoning, several tool calls in one reply
    runs_own_tools: bool,
}
```

```text
core/src/models/
  sending/         the same for every integration: http, http_model, retrying, shielded, secrets
  formats/         translation code that several bridges share
    responses/  messages/  chat_completions/     request.rs and reply.rs each
    data_format.rs (the choice between the three), errors.rs, said.rs (what a model reads), kept.rs (hidden thinking), pieces.rs
  integrations/
    codex/         mod.rs (address), bridge.rs, sign_in.rs, models.rs, quota.rs
    copilot/       the same, with addresses.rs (GitHub or a company) and data_format.rs (which of the three)
                   login.rs (what is special to GitHub), old_sign_in.rs (from the old core)
    with_key/      one KeyProvider for all; one file for what each does differently: openrouter, opencode,
                   openai, anthropic, mistral, deepseek, qwen, own_server
  signing_in/      login.rs and device_login.rs: the first sign-in, with a code in the browser
                   token_sign_in.rs: tokens that end and are renewed, the same for both
                   key_sign_in.rs: a plain key
  catalog.rs       remembers model lists for five minutes
```

### The bridge

Providers send different data for the same thing, so **every integration has its own bridge for each data
format it uses, and the heavy work happens there**. Nothing after the bridge sees a provider's own data.

```text
provider's data ──► BRIDGE (one per data format) ──► ReplyStream (one) ──► loop, IDE, any other app
```

```rust
enum ReplyEvent {
    Text(String),
    Thinking(String),
    ToolCallStarted { call: CallId, name: String },
    ToolCallArguments { call: CallId, piece: String },
    ToolCallReady(ToolCallRequest), // complete; the arguments are parsed or marked broken
    Usage(Usage),                   // the total so far, never an addition
    Restarted { reason: Reason },   // starts again: discard what this reply has shown
}

struct Reply {
    parts: Vec<ReplyPart>,        // text, thinking and tool calls, in order
    stop: StopReason,             // Finished, ToolCalls, OutputLimit, Refused, Other(text)
    usage: Usage,                 // "unknown" is allowed; a missing number is never 0
    keep: Option<ProviderData>,   // saved, and sent back only to the same integration
}
```

| Differs between providers | The bridge makes it |
|---|---|
| Tool arguments in pieces or all at once | Started, optional pieces, then exactly one Ready |
| Missing or repeated tool call ids | One unique id per call |
| Words for why it stopped | One `StopReason` |
| Usage per part, as a running total, or only at the end | The total so far |
| Thinking as text, a summary or hidden data | `Thinking` for text; hidden data goes in `keep` |
| Errors as a status code or inside the stream | One `ModelError` |
| A stream that ends early | An error, never a finished reply |

**The stream's promises.** Text arrives in order. Each tool call becomes ready once. The stream ends with one
`Reply` or one error, and the `Reply` holds everything the events showed. An app can therefore show the
events live, or ignore them and use only the `Reply`.

The bridge also works in the other direction: it turns `ModelInput` into the provider's request. It only
translates. It does not retry, check permissions, run tools or repair arguments; those rules are the same
for every model and stay in the core.

**Why it is needed.** Today the shared events exist, but provider words still get through. The stop reason is
plain text, and `agent-core/src/transitions/backend_events.rs` compares it with "max_tokens", "length" and
"max_output_tokens". A provider with another word for it would have its cut-off replies treated as finished. The
Anthropic integration also drops the signature that comes with thinking, which is
the kind of data `keep` is for.

### Rules

- **The loop never asks which provider it has.** It reads `info()`. If a provider needs special treatment,
  that stays in its integration, or becomes an ability any provider can have.
- **Bridges may share code from `formats/`.** Copilot speaks three formats, and Codex speaks the same one as
  OpenAI's Responses API. So Copilot's bridge picks one of the three for each model.
- **An integration reports errors in our terms,** such as rate limited, sign-in needed, window full or
  temporary. `Retrying` decides whether to try again, always from the beginning.
- **A limit of the provider ends the run, and says when it starts again.** `Retrying` sits out at most 60 seconds. After
  that the run ends as `UsedUp`, with a real time when the provider names one, so the app can go on by itself then.
- **Every bridge passes the same contract tests:** recorded provider data goes in, and the same events must
  come out. They cover text, thinking, tool calls, broken tool JSON, cancel, early end, stop reasons, errors
  and usage.
- A malformed tool call is part of the `Reply`, so it can be refused without failing the run.
- The integration's `SignIn` turns the credential into headers just before the call, and renews it when needed. When a
  renewal is refused, it reads the credential once more, because another program may have renewed it first.
- With Auto, an optional `WorkRater` says how hard the work is before the run starts, and the core takes the user's
  model for that level (`front_door/pick_model.rs`). The first one is JEV.
  - JEV never sees the names of the models. It reads the request and the last four messages in short, because "Build
    it" says nothing without them. Secrets are always hidden.
  - An open chat changes its level only when the rating is at least 60% sure, because another model starts without the
    cache and the hidden thinking. In 23 of 50 follow-ups the old Auto had changed the model or its effort.
  - Without a rating, an open chat keeps its level. In a new one the user picks a model and gets the message back.
  - Sub-agents and the reviews of a goal use the picked model and are not rated.
  - Asking again when a run is stuck was left out: in the saved runs it never happened.
  - Known weaknesses: a chat that is unsure for long stays at its level, even when that is too low, and the user has to
    pick a model then. The cost of a rating is saved with the run, but does not count for its limits.
- A provider that runs its own tools is rejected by the gatekeeper, as the core does today with
  `BackendManagedTools`.

Integrations move into `core/src/models` one at a time, with their tests. The old providers turn broken tool JSON
into an error that fails the request; the moved ones return it as part of the `Reply`.

**Why it is built this way.** An app that embeds the core can call a model without provider code, and a new
integration does not touch the loop.

**What we rejected.**
- *Keeping `pi-ai` in the IDE.* It is less work, but leaves two implementations.
- *Letting apps read a provider's own events.* Every app would then need its own provider code.
- *One adapter over the old provider crates.* They depend on the old `runtime`, so the new core would too.

**Known weaknesses.**
- Following provider changes becomes our job.
- When OpenRouter does not tell the usage of a call, it stays unknown. The IDE asks for it a second time today.
- A general interface hides what is special about a provider. A feature only one of them has must wait for a
  general name, or go unused.
- `keep` is lost when a chat changes to another provider, so that model starts without the earlier hidden
  thinking.
- Recorded test data becomes old. A provider can change its data without the tests noticing.

## Kinds of work (build, analyse, debug, review)

The agent should work differently when it builds, analyses, debugs or reviews. Three parts do this, each
with one job:

| Part | Job | Chosen by | Changes during a run |
|---|---|---|---|
| Base prompt | How to work in general | The context name | No |
| Skill | How to do one kind of work | The user, then the model | Yes, one is open at a time |
| Sub-agent | Work that needs a clean context or stricter limits | The model, within the pass | Runs separately |

Workflows are for work that is repeated, see [Workflows](#workflows).

**Example, "find out why this is slow and clean it up":**

```text
start                    base prompt + "build", the skill the user chose. It reads the ways of working and picks
                         "Something is broken": investigation, fix, refactor if needed
the model investigates   switch_skill("investigation"): its instructions and its own tool, `case_file`
it found the cause       switch_skill("fix", what it found). The answer says what comes after it
the code needs cleaning  switch_skill("refactor"), and then it answers
```

### Rules

- **The base prompt is neutral.** It must not assume one kind of work, for example "always edit the code".
- **The model switches, with one tool.** `switch_skill` lists every skill in one line. Opening one gives its
  instructions as the answer, and those of the one before do not count any more. The model has to write down
  what it knows and what comes next.
- **The order can be defined.** `.rusty/ways-of-working.md` has one line for each kind of request, such as
  `New feature: architecture, design, ask me, build, refactor if needed`. The model reads all lines before it begins,
  and with each skill it opens it reads what comes next. Without the file a built-in order counts.
- **"ask me" ends the turn.** The agent shows its result and waits. The task it waits for has the state `waiting`, so the
  finish check lets it stop.
- **Each skill begins with a plan** on the task list, `task_list`. The finish check `tasks_done` keeps the agent at work
  until everything on it is done. In plan mode the app leaves that check out.
- **It goes back** to the skill the user chose when a skill is in no way of working.
- **The open skill stays open for the next message.** The model is then reminded that it did not go back yet.
  The chat shows which one is open, and the user can choose another before a message.
- **A skill never allows or forbids anything.** Only the mode does, so switching cannot allow more.
- **A built-in skill can have tools of its own.** The model sees them once the skill is open, so it has fewer to
  choose from. Calling one too early is refused, and the answer says which skill to open first. A skill of a
  project cannot name tools.
- **The list of tools changes as rarely as possible:** when a skill with own tools opens, or when the user chooses
  another skill. Going back to a skill without own tools takes nothing away.
- **The history says which skill is open.** Nothing else is stored. Undoing a run closes what the model opened
  in it, but keeps what the user chose.
- **Shortening keeps the open instructions.** They are never cut, and a summary repeats them.
- **Finish checks follow facts,** such as "files changed", not what the model says it is doing.

**Order of building.** 1. Switching, with `build`, `refactor` and `guidelines` (built 2026-12-28). 2.
`investigation` with its own tool (built 2026-12-28). 3. The task list, `architecture`, `design`, `fix`, and the
ways of working (built 2026-12-28). 4. `debugger` for `investigation` (built 2026-12-28). It
types lines into the usual text debuggers, so Java and JavaScript work as well as native code; the old one spoke a debug
protocol, was four times as long and knew neither. A tracer gets no tool: `run_command` in the background is enough for
`frida-trace`. 5. `read_program_file` for `investigation` (built 2026-12-29). It decodes programs in the
app with libraries, where the old one started `objdump`, and it has no way back to C code, because that needs Ghidra.
6. `workflow-author`, which writes the new workflow files (built 2026-12-29). 7. `infrastructure` with `infra_map` and
`read_plan` (built 2026-12-30). 8. Four for specs, see below (built 2026-12-30 as one, divided
2027-01-01). 9. `long-task`, for work of minutes or hours that goes on after
the answer (built 2027-01-01). 10. `setup`, which makes a project run on this computer, and `upgrade`, which brings it to newer
versions in small steps (built 2027-01-01). 11. `long-build`, which writes the plan for very large work, see [Plans](#plans) (built
2027-01-01).

12. Finding problems (built 2027-01-01): `performance` and `review`, and for `investigation`, `fix` and `performance`
the tools `repeat`, `find_commit`, `read_log` and `profile`. The debugger also knows .NET, PHP and Ruby.

**Finding problems.** Each tool does what a model does badly with single commands: count, search in halves, read a million lines,
start a profiler with the right options.
- *Luck is no proof.* After failures, `repeat` says how many passes in a row are needed until a correction can be believed: with 95 %
  certainty, `ln(0.05) / ln(1 - rate)`. When nothing failed, it says which rate may still be hidden.
- *The search in the history asks both ends first.* A test that fails for another reason, such as a missing setting, would
  otherwise name an innocent commit. Git itself chooses the next commit, because it knows branches.
- *`read_log` puts numbers and ids aside,* so that the same error of two requests is one. A stack belongs to its line.
- *A debugger that says nothing when it opens gets its first line after 3 seconds.* `netcoredbg` asks for lines only in a
  terminal.
- *`review` and `performance` are instructions.* Review has no tool: Git, the checks and helpers are enough.

Known weaknesses: the debuggers of .NET, PHP and Ruby and the profilers of .NET, Ruby, Go and Linux were written from their documents
and source, and never tried with the real programs. PHP has no profiler here. A server that runs already is measured with its
own tools, which the skill names.

**Infrastructure.** The skill looks first and applies nothing unasked. `infra_map` shows what is applied by itself, which modules are
shared and by whom, and in which order units of Terragrunt run. The app answers it. `read_plan` reads a saved plan of Terraform and
puts what would be lost first, with the setting that causes it. Terraform marks secrets in a plan but writes them down, so they are
taken out, and so is a setting whose name sounds like one. The checks do not run `terraform test`, because that makes real
resources. "Apply nothing" is an instruction and not a lock: the mode decides about commands, and in Auto mode nobody is asked.

**Specs.** Four skills work on a change that is written down first, one for each step: `spec-write`, `spec-design`, `spec-build` and
`spec-archive`. Until 2027-01-01 it was one skill without tools. Each step has a tool now, because a part of each is counting, comparing and
moving, which a model does not do reliably:

| Skill | Tool | What it takes over |
|---|---|---|
| `spec-write` | `check_spec` | Headings, numbers, criteria without WHEN and THEN, names that the capabilities do not have |
| `spec-design` | `check_tasks` | Criteria without a task, files that do not exist, tasks without a check, a wrong order |
| `spec-build` | `finish_task` | Runs the check of a task and ticks it. So a ticked task passed its check |
| `spec-archive` | `archive_change` | Moves the requirements into the capabilities and the folder into the archive, all of it or nothing |

The first two only report. They tell mistakes from hints, so that nobody has to work around a rule. `archive_change` refuses while a task is open
or a criterion is not met, unless the user agreed. The agent passes on what they said, and nothing proves it. What the files mean is in
`crates/core/src/specs`, and an app uses the same code to show them. They have the form of the old core, so changes begun there go on. A chat that
still has the skill `spec` goes on with `spec-build`. The four are in no way of working, and their descriptions say that an ordinary request is not for
them: specs are for those who want them.

**Investigations.** The skill finds the cause and does not correct it. The case file has five steps: open, claim,
evidence, finish and pause. The files in `.rusty/investigations` have the form of the old core, so old cases go on and
the app's page works. Three rules make the model test instead of guess: a claim says what would prove it wrong, a
claim about behaviour needs something that ran or a reason why nothing can, and a run does not end well while its
case is open. We measured why: in 13 old cases only one of 22 claims was found wrong. The old tool had an
action of its own for each phase, chapter and verdict, and took about 36 calls for each case. Now several
steps fit in one call.

**Why it is built this way.** Instructions that arrive as an answer leave everything before them unchanged, so
the cache is kept. No second model has to choose, so no message waits or pays for that. And there is one idea to
understand instead of skills, guides and permissions.

**What we rejected.**
- *Guides chosen for each request by JEV or a small model.* Every message had to wait and pay. In old logs no
  model ever loaded one.
- *Matching words of the request.* Of 40 recorded guides, 33 were the same one and none came from words.
- *Skills that forbid tools.* Plan mode does that, and there the user sees why.
- *Skills that are added and stay open together.* Their instructions would contradict each other.
- *One long base prompt for everything.* Small models follow long prompts less well.

**Known weaknesses.**
- The model must notice that the work has changed. A weak one may forget to switch or to go back.
- The order is advice and not a lock. A model can leave out a skill, or call a large change small. The user sees the open
  skill and can choose another; only a workflow forces an order.
- An agent can set a task to `waiting` to get out early. The user sees that in the list.
- A skill with own tools costs the cache once, when it opens: the provider reads the whole chat again. What is won is
  that the model has less to choose from, not money.
- The case file sees that evidence was written down, not that it is true.
- A skill of a downloaded project can hold bad instructions. It cannot replace `build`, and the list marks it.
- The rules of `guidelines` are checked by the app, through `ProjectAnalysis`. An app without an analysis does not check them.

### What happens to today's profiles

| Part of a profile | Goes to |
|---|---|
| Instructions | Base prompt or skill |
| Tool scope and permissions | Mode and pass |
| Limits and completion checks | Pass |
| Loop rules | Fixed rules or supervision; the rest are dropped |
| Run monitor | Supervision |

Workflows keep their profile files while they run on the old runtime. Each loop rule in use must be listed
and given a place before workflows move.

## Supervision, sub-agents and workflows

- **Supervision** notices an agent that gives up or goes in circles, see below.
- **A sub-agent** gets its own recipe, pass and conversation. Its pass can only be narrower than its
  parent's, and the parent receives only its answer.

**How supervision works (built 2026-12-29).** It only counts, so it costs nothing, and it is the same for every run.

- *Giving up.* The finish check `tasks_not_dropped` sends the agent back once when it cancelled more tasks than it did. The
  user reads about it.
- *Going in circles.* After four failed calls in a row, or the same call with the same result three times in a row, the agent
  gets advice. After three more of the same, the run stops and says why. The user then continues, keeps or undoes.

The numbers come from 1,631 saved sessions of the old core. 137 went badly, and 78 of those showed no loop: they gave up. Loops
were rare, but good runs almost never had one. In 44 saved runs of the new core, nothing would have been raised. None of those
had a task list.

What we rejected: a second model that judges the run, because a goal has a reviewer and a chat has its user; counting reads
or changes of one file, because good runs have as many; a warning after much reading without a change, because questions need
only reading; and a fixed limit on turns or cost, because it also ends long runs that go well.

Its weaknesses: an agent that gives up without a task list is not noticed, except by a goal. Nor is a loop with small
differences, or of two calls in turn. The numbers are mostly from Codex models.

**How sub-agents work.** The tool `start_agent` has one input, the task. The new agent reads and searches with the model of
its parent, and cannot change files, run commands or start agents. Up to 4 work at the same time, and the parent waits for
all of them. Stop ends them too. What they use counts for the limits of the parent. Each step of theirs is saved.
The IDE follows each one with `Core::active_run` and shows a card with its task, what it does now and how it ended.

**Why it is built this way.** In 298 recorded runs of the old core, 95 sub-agents were started in 35 runs. None was asked to
change files. 17 of 94 failed, and nobody can say why, because the old core did not save what they did.

**What we rejected for now.**
- *Sub-agents that change files.* Two could edit the same file, and undo gets harder. The gate allows it already.
- *Going on while they work.* The parent would guess what it asked for.
- *A cheaper model for them.* A finding that is missed costs more than it saves.

**Known weaknesses.**
- It knows only its task, so an unclear task gets an unclear answer, and the parent cannot see what was overlooked.
- Each one reads the project again. The parent's conversation stays short, but all together can cost more.
- Sub-agents that work at the same time each get all that is left of a limit, so together they can go past it.
- One that does not stop within 10 seconds is no longer waited for, and what it used is not counted.
- The base prompt says when to use helpers, and four skills say for what. Whether a model does it can only be seen in use.

## Goals

A goal is a request that goes on until somebody else says that it is done. The user writes `/goal` and what should be
reached, and one run works on it.

1. The agent works as always, with its task list and its skills.
2. When it wants to stop, the finish checks run first, because they cost nothing.
3. Then a reviewer compares the project with the goal. It is a sub-agent that can only read. It gets the goal and every
   message of the user since, the changed files, the last result of each check, the task list with what was cancelled, the
   last review, and the answer of the agent as a claim.
   It also gets the last results of the checks and commands, which it cannot run itself, each with the files that changed since. The
   first version heard only of `run_check` and called a result old after any change. A build on 2027-01-01 was finished, but could
   not end: it ran `cargo test` as a command and wrote the result into a document.
4. It decides:

| Verdict | What happens |
|---|---|
| done | The goal is reached and the run ends |
| nearer | The agent reads what is missing and goes on in the same run |
| not nearer | The same, but the third one in a row ends the run, and the user decides about the changes |
| blocked | Only the user can help. The run ends with the question |

### Rules

- **The entries of the chat hold the goal and its reviews.** A run that stops or breaks off loses nothing, the next message
  goes on with it, and undoing a run takes back what it added.
- **An answer without a readable verdict counts as "not nearer",** so it never ends a goal as done.
- **A review that does not work ends the run** and is named. The goal stays open.
- **A message of the user** begins the count of reviews without progress again, and the reviewer reads it.
- **In plan mode a goal rests.** A chat has a goal or a workflow, and not both.

**Why it is built this way.** We looked at 27 goals of the old core with 73 passes. None of them clearly succeeded: 10 ended
because the agent said that it was blocked, and 9 because a pass broke off. Half of the passes began two minutes or less
after the one before, and in the longest goal six of the last eight named the same next step. One run keeps what the agent
has read, and a reviewer does not take its word for it.

**What we rejected.**
- *A run for each pass.* See above.
- *Options such as `loops=` or `checks=`.* They can be written into the goal. Only a fixed number of passes cannot be enforced.
- *Undoing a single pass.* Undo takes back the whole run.

**Known weaknesses.**
- The reviewer uses the model of the chat, so a weak model also reviews weakly. Each review costs tokens.
- It cannot run anything. It only knows how the checks ended and whether files changed since.
- Nothing ends a goal while the reviewer sees progress each time.
- Undo covers the last run, so a goal over several messages cannot be undone at once.
- Scores of code health cannot be a goal yet. That is step 3 of the repository tools.

**In the IDE.** `/goal` and what should be reached sets one. A bar above the chat box shows the goal, how many reviews there
were and what the last one found. "Give up" or `/goal clear` takes effect with the next message. Each reviewer has a card
named "Review". In plan mode, or with an open workflow, `/goal` is not sent, so its text stays in the box. While a run works,
the goal cannot be changed. The IDE saves none of this: it asks the core.

**Order of building.** 1. The core (built 2026-12-29). 2. The IDE (built 2026-12-29).

## Knowing the project

**What it does.** Answers what a search for words cannot. Three tools, always offered, one question each. A fourth, `infra_map`, belongs to the skill
`infrastructure`:

| Tool | Question | Answer |
|---|---|---|
| `repo_context` | What is this, and is it risky to touch? | What a file, folder or the project defines and uses, who uses it, routes, tests, history, how good the code is |
| `blast_radius` | How far does a change reach? | The files that depend on it, every line that uses a name, the routes it reaches, what is usually changed with it, the tests to run |
| `repo_health` | Is it better or worse now? | The score now and at the last commit, what lowers it, what was solved, how to improve |

One function is read with `read_file` and its `name`.

**How it works.** The core owns the tools and asks the app through one interface, `ProjectAnalysis`. The IDE answers from
the same analysis as its Code Health and Docs pages, and looks at changed files again before it answers. A core without
such an app does not offer the tools. Sub-agents and the reviewer of a goal get them too, because they only read.

**Why it is built this way.** The old core has five tools with many options. In the recorded calls most options were
nearly never used: of 218 calls of `repo_health` two asked about the whole project, and a second level of a symbol was
asked for in 18 of 211 calls. So an answer now holds what was usually asked for, and there is nothing to choose but paths.

**What we rejected.**
- *The analysis inside the core.* The pages of the IDE need it too, and it would then exist twice.
- *One tool with a kind of question.* A model picks a tool by its name more reliably than an option.
- *Comparing with the start of the run in `repo_health`.* The check before the end does that. The last commit is the same for every tool call and also known after a restart.

**Known weaknesses.**
- The first question about a large project takes long, because it is analysed then: about a minute for 3,600 files in a
  build for tests. Later questions take seconds, also after a change.
- Who uses something comes from imports, and from the sources of modules and units of infrastructure. Names in settings, texts or requests are missing, and the answer says so.
- In virtual mode the answers are about the files on disk, without the drafts. The answer says so.
- A folder with several repositories is several projects. Uses across them are missing, and the answer says so.
- An answer has at most 8,000 bytes. The rest is cut, with a note.
- `read_file` finds names only in languages that `code-analysis` can measure.

**The check before a run ends.** `code_not_worse` asks the same analysis what the changes of the run made worse: the health
of the changed files, and the rules in `.rusty/guidelines`. If something is worse, the agent reads what and how to improve
it, once. It corrects that or explains it in its answer, and the end of the run says when it still did not pass. In a goal
it is asked again after each review.

- *Compared with the start of the work, not with the last commit.* The undo of a chat has every file as it was, also when a
  command changed it, and also drafts. So the agent never answers for what the user has not committed yet.
- *Once.* Code can have a good reason to be complex. An agent that must reach a number rewrites what nobody asked for.
- *Only what is clearly worse.* A score has to fall by 0.5 and end below 7. In the last 60 commits of three projects this
  would have named 8, 3 and 2 of them. Tests, build output and the history of a file do not count.
- *Rules count where the change broke them:* a limit that was kept before, any other rule in a changed line.

Its weaknesses: the user waits for it, about a second in a project that is known and up to two minutes in one that is not,
then the run ends without it. A rule about imports looks at the disk, so it does not see drafts. A rule for a pattern cannot
tell tests inside of a source file from other code, so projects need to say that in the rule.

**Order of building.** 1. The tools (built 2026-12-29). 2. The check before a run ends (built 2026-12-29). 3. Scores as a goal (built
2026-12-29).

**A score as a goal.** With `at_least`, `repo_health` counts all code in some folders or in the project: how many files are
below the score, which ones, the average, and what was left out. The reviewer of a goal has to measure like this and to
begin its review with the numbers. The refactor skill lets the agent begin with the same list.

- *The reviewer reads the goal, not code.* The old core turned the sentence into settings. It took the words "refactor" and
  "The" for folders, measured nothing, and called the goal reached.
- *Everything counts, not only the changed files.* Another old goal reported an average of 8.9 over the seven files that the
  agent had touched, while others were still below 7.
- *What is left out is named:* tests, languages that are not measured, and folders such as `dist`.
- *The numbers must be earned.* The limits in `.rusty/guidelines` change the scores, so the reviewer looks whether they or the
  tests were touched.

Its weaknesses: a weak model can measure the wrong folder, but the numbers in its review show that. Drafts are not
measured, so in virtual mode the user has to keep the changes first. `repo_wiki` was left out for now.

## Workflows

A workflow is work that is repeated, such as a release or an update of libraries. It is one file in `.rusty/workflows`:

```markdown
# Release a new version
Raise the version by one patch, unless I say another one.

## Check
Build and test both projects.
- done when: `npm test` in rusty-ide

## Tag
Write the new version, commit and tag. Do not push yet.
- ask me

## Publish
Push the core first, then the IDE. Wait for the release build.
- done when: `gh release view {tag}` in rusty-ide
```

**The core enforces three things.** Everything else is up to the agent.

1. **Order.** The tool `workflow_step` ends the current step, and only then the model reads the next one.
2. **`done when`.** The core runs the command. The step ends only with exit code 0; otherwise the model reads what the
   command printed and goes on.
3. **`ask me`.** The user agrees, or says what is wrong. Auto mode cannot answer, and the core refuses it if an app tries.

### Rules

- **All steps share one chat.** Several messages can belong to one workflow, and the next one goes on at the same step.
- **The entries of the chat say how far it is.** Nothing else is stored, so a stopped run loses nothing, and undoing a run
  takes back its steps.
- **The workflow is the one the user started.** A change of its file counts only when it is started again, so the agent
  cannot make a step easier while it works on it.
- **`{tag}` is a value** that becomes known during the run. The agent gives it with a step, and from then on it stays the
  same. It fills one argument and can neither add another nor be an option such as `--help`.
- **A step can be left out,** but only when the user agrees. This is what "not this time" needs.
- **A run does not end in the middle** unless the agent says that it waits for the user. The gatekeeper adds that finish
  check itself, so no app can forget it.
- **A wrong line makes the whole file unusable,** and the app says which one. Otherwise a proof could be missing unnoticed.
- **A step without a proof is allowed,** and the end names it as "not proven".
- **In plan mode an open workflow rests.** It cannot be started there.
- **At the end the agent may suggest one change** to the file. It makes it only when the user agrees.

**Why it is built this way.** We looked at 11 release runs of 2026-12-21, and none finished. The workflow had 1,100 lines, and
a run ended at the first thing its author had not thought of: no version was named, a file was not committed, a build was
still going on. Its gates read a status that the model wrote itself. So a workflow now says less, and what it says is
checked by the core.

**What we rejected.**
- *Moving the old engine.* It has about 23,000 lines, and the graph of steps is what made it rigid.
- *One agent for each step.* Everything it knows has to be handed over, and what was left out stopped several runs.
- *Skipping a step without asking.* Then nothing would be certain.

**Known weaknesses.**
- The guarantees are the same each time, not the way there.
- Order is about steps, not about commands. An agent can push early. It reads the text of a step only when that opens, and
  outside Auto mode the user sees each command.
- A proof is only as good as its command.
- Starting and finishing a workflow changes the list of tools, which costs the cache once each time.
- Left out for now: steps side by side, branches, and a second agent that reviews.

**In the IDE.** A picker beside the skill lists the workflows. A choice takes effect with the next message: it starts one, or
gives up the open one. The plan panel shows the steps, and below them the agent's own task list. A step that nothing proved
says so there. The IDE saves none of this: it asks the core when a chat is opened, and after a run or an undo.

**Writing one.** The skill `workflow-author` writes the file from a description, from work done in the chat, or from an old
JSON workflow. It shows the steps first and writes only after a yes. Its tool `check_workflow` reads the file as the core
does and says what is wrong, what will be enforced, and what was probably not meant: a step that nothing proves, a line such
as "ask me before you push" that is only advice, a program or folder that is not there. It runs nothing, because a proof may
belong to a release that must not happen yet. It cannot know whether a proof is a good one.

**Order of building.** 1. The core (built 2026-12-29). 2. The IDE: choose a workflow, see its steps, answer `ask me`
(built 2026-12-29). 3. `workflow-author` (built 2026-12-29). The old workflows and their canvas stay as they are.

### Plans

A plan is for work that takes an agent hours, such as a new product or a feature across several projects. One chat is too short for
it: what was decided in the first hour is gone in the third, and a mistake is noticed only at the end. So the work is written down
first, in `.rusty/plans/NAME.md`: what is there at the end, what is not part of it, what is decided and why, and the milestones.

- **It has the form of a workflow,** and the same engine goes through it: one milestone after the other, each proven by commands that
  the core runs. We did not build a second one, because it would do the same. Only the texts for the model differ.
- **The skill `long-build` writes it,** best with a large model. It makes the large decisions, puts what is uncertain first, and
  builds nothing.
- **Starting it is the approval.** Only the user can. What the file said then is what counts, so the agent cannot make a milestone
  easier while it builds.
- **The name of a plan begins with `plans/`.** A workflow with the same name is never started by mistake.

- **Each milestone begins fresh.** The next one gets the plan, the reports of those before and all that the user said. The rest of the
  conversation stays in the chat for the user, and no longer goes to the model. No model writes this hand-over, so it costs nothing.
- **Each milestone is reviewed** by an agent that did not build it. What it finds goes back. After three times the user decides.
- **The user can go back to the end of each milestone.** The files are as they were then, and the agent goes on from there.
- **It waits for the network.** While a plan is built, a call to a model is tried again for about a day, with at most five minutes in
  between. Other work tells the user after seconds, because they are waiting. The reviewers of a plan wait as long: a review that gave
  up would let a milestone pass.
- **The app goes on after everything else.** The core cannot know that an app was started again, so it only says how a run ended, and
  the chat has all that the next run needs.
- **Another model can review.** `Recipe::reviewer` judges milestones and goals. When it cannot be used, the model that builds does it.
  Planning and building are chats of their own, so the app picks their models.
- **Specified changes are built like this, too.** The app makes the plan from `tasks.md`: each phase with open tasks is a milestone, the
  checks of its tasks prove it, and the last milestone goes through every criterion. Before, a goal did this in one piece. With 250
  calls in one conversation it became slow and never came to an end. Goals stay for all other work.

**What is weak:** when a plan turns out wrong, its file is changed and started again from the first milestone. What is built already
passes its proofs again. Whether a plan is a good one, only the user can say. An address that never answers looks like a network that is
gone, so a plan waits a day for it. The chat shows that it waits, and the user can stop it.

**Order of building.** 1. The written plan (built 2027-01-01). 2. Each milestone with a fresh context, and a review and a place to go
back to after it, also for specified changes (built 2027-01-01). 3. Going on after a crash or a long failure of the network, models of their own for planning, building and reviewing,
and a tab that shows how far it is (built 2027-01-01).

## Decisions visible in the code

Every component's `mod.rs` starts with the headings used here: **What it does, State it owns, Why it is
built this way, What we rejected, Known weaknesses.** `xtask` gains a check that fails when one is
missing. The check can prove that the text exists, not that it is true, so reviews still matter.

While running, each refusal, repair, compaction and stop records its reason in an event.

## Checks against the project principles

| Principle | Effect |
|---|---|
| Pure decisions stay separate from I/O | Kept, by a test on the `decide` files instead of a crate boundary |
| Observable behaviour uses the event protocol | Kept, with new events for passes, reports and reasons |
| The harness controls tool execution | Strengthened |
| Extensions use the compile-time API | Kept, through `Tool` and `Model` in the core's `protocol` |

`project.md` must be updated to describe the new crate and which crates it is meant to replace.

## Building it

Build one thin path through every part, then widen it. The new crate sits beside the old ones, and a
switch in the IDE chooses between them. **Stages 1 and 2 are the basic running core.**

| Stage | Contents | Done when |
|---|---|---|
| 0 Baseline | 10 real tasks run on the old core, results saved | We have numbers to compare with |
| 1 Read-only chat | Recipe, gatekeeper, five steps, real history, read and search tools, one provider, build report | You can follow a message through the code, and use the chat |
| 2 Editing | Edit and command tools, approvals, bad-call rules, file-change check | A normal coding task works |
| 3 Long work | Compaction, personal prompt edits | A run continues past a full window |
| Later | One function at a time, see below | Each is decided separately |

Compaction and personal edits are built already. Stage 3 tries them on long tasks.

After stage 1 we decide whether to continue. We stop there if the new code is not clearly easier to read,
or if it does worse on the read-only tasks and we cannot explain and fix why.

### Deciding between several ways

**Built 2026-12-30, tested with written answers only.** `crates/core/src/deciding/` holds the tool `decide`. An app adds it with
`CoreBuilder::tools(DecisionTools { decider, model, sure })`. Without it, nothing mentions it.

- **The agent writes down what it knows:** the goal, the question, two to six ways and when each is right, the facts, and what was
  tried. JEV gives each way a chance and says how certain it is.
- **Being unsure sends the agent back to look.** It is told which two ways are closest, and finds out what tells them apart.
  The third time the same question stays open, the user is asked, or the likeliest way is taken when nobody can answer.
- **The user says how sure it has to be,** because the user pays for a wrong decision.

What we rejected: JEV judging every tool call, which slows down each step.

Its weakness: it knows only what the agent wrote down. Wrong facts make a wrong decision look sure.

### Searching and reading the web

**Built.** `crates/core/src/web/` holds two tools, `web_search` and `web_fetch`. An app adds them with
`CoreBuilder::tools(WebTools::new(services))`.

- **Services are asked in order until one answers:** Tavily, Exa, then Exa without a key. One without a key is
  skipped. A service only translates, so a new one is one file.
- **Tavily comes first,** because 1,000 searches a month are free without a payment card (December 2026). Exa's
  free access is often at its limit.
- **Only public addresses are read.** The check sits where the connection is made, so neither a name nor a
  redirect can lead to the local network.
- **The rest of a long page** is kept with the outputs of commands, and `read_output` reads it.
- **A page is read for a reason.** `web_fetch` takes a `request`, and of a long page only the lines about it come back, word for
  word and with their numbers. The small model picks them, or the words of the request without one. It is the same code that
  reads long files (`tools/built_in/reading/parts_about.rs`).

**Known weaknesses.**

- A page can try to lead the model to put the user's text into an address. Known forms of keys are refused;
  other text is not.
- No JavaScript, no sign-in, no PDF, and nothing behind a company proxy with a local address.
- The secret scan takes an IPv6 address in a link for a password, so such a link is refused.
- Tavily and Exa with a key were tested with written answers only, not with a real key.

### MCP servers

**Built.** `crates/core/src/mcp/` connects to the servers of a request and makes each of their tools a tool like any other. Tested with
small servers of our own, as a program and at an address, and once with a public server over HTTPS. Not tried yet with the
servers of the user.

- **The official library** (`rmcp`) speaks the protocol. Our old client only knows the version of June 2025. In July 2026 the
  greeting and the sessions it is built on were removed. The library knows both, and costs about 30 more packages, some of them
  only for Windows or Android. It uses the encryption we already have.
- **It connects after the gate,** so a server that the run may not use is never started.
- **Connections stay open** for the next message. One that broke, or has other settings now, is opened again.
- **A server that does not work does not stop the run.** The event `ServerMissing` tells the user why, and the model reads which one
  is missing.
- **The app can look at a server without a run.** `Core::mcp_tools` connects and tells the tools, and the next message uses the same
  connection.
- **Variables and headers are all secrets.** The pass is saved with their names only.
- **A call that broke off is never repeated,** because the server may have done it. The model is told to look first.

**Known weaknesses.**

- Whether a tool only reads is what its server says. Plan and virtual mode rely on it.
- Undo does not reach what a server did.
- Every tool costs tokens in each request. A server with many tools makes each one dearer.
- A server that does not answer holds up every message for up to 30 seconds, and Stop works only after that.
- A server the user removed runs until the app closes, unless the app calls `Core::close_mcp_server`.
- A key inside the arguments of a program or an address is saved with the pass.
- No signing in with OAuth, no WebSocket, no questions of a server to the user, and pictures are only mentioned.

### The switch in the IDE

**Built, and first tried with a real model on 2026-12-28** (Gemini 2.5 Flash Lite through OpenRouter): six messages, a
code search and a new file worked, and later also changing a file and running a command. The weak model once said that it
had searched the web, without any tool call, so the base prompt now forbids such claims. That helps and cannot guarantee it.
Not tried yet: a message while it works, Stop, and everything of part 2. Settings → Intelligence → New core offers it. A new chat then
chooses its core, and the choice is fixed after the first message. The current core stays the default.

| Part | Where (in `rusty-ide`) |
|---|---|
| One core per project, the commands of the window, approvals, keys in memory | `src-tauri/src/new_core/` |
| Runs of a chat, translated into the events the chat already understands | `src/harness/new-core/` |
| Chooses the core of each run | `src/harness/HarnessChooser.ts` |
| The setting | `src/features/new-core/` |

- **It is a bridge and nothing else.** The chat screen, its history list and Auto mode are the same for both.
- **A chat is saved twice, for two readers.** The IDE keeps its JSON file for the screen and the search. The core
  keeps `.rusty/chats/chats.db` for the model. Deleting a chat deletes both, or none when a run works in it.
- **The API key** goes to the core with each message, and stays in memory. The chat's model and the small model each bring
  their own, so they can be of different providers.
- **The address decides which provider it is,** not the name, because the user can add the same service under any name.
  `src/features/new-core/model.ts` and `src-tauri/src/new_core/providers.rs` name the same ones.
- **Auto is offered when the core can reach the user's models for all three levels.** Otherwise a chat that wants Auto says
  which level is the problem. The activity log shows the level, how sure JEV was, and the model. Token Metrics counts the
  model that worked. Not tried with the real JEV yet.
- **Codex uses the sign-in of its own program,** `auth.json`, read for every request and replaced as a whole when it is
  renewed. A copy of our own would break, because a renewal makes the older one useless. One short question was
  answered by the real Codex on 2026-12-29. A renewal was tried only with made-up tokens.
- **Copilot uses the sign-in from Settings,** which the current core uses too. A renewal is saved where the current core
  finds it: on a Mac in the Keychain, elsewhere in its file (`OldCopilotSignIn`, `src-tauri/src/new_core/sign_ins`). It is
  never saved for another account. Both cores were tried with one entry in the real Keychain. Its models were not tried,
  because that needs a subscription.
  - Copilot's own model "auto" is not offered, because only the current core picks one for it.
  - Known weaknesses: when both cores renew in the same second, the current one can say that the sign-in expired; the next
    message works. After a sign-in at another GitHub, a project that is open already needs a restart of the app.
- **Every other address is a server of the user:** Ollama, vLLM, or a company's address for OpenAI or Anthropic.
  - The window sends its address, format, place of the key and headers with every message, so changed settings count from
    the next message on. A run that works keeps the old ones. All headers are treated as secret: the chat keeps no value.
  - The context window comes from the user's own field in the provider settings, else from the server, else from the list of
    known models (never for a local address), else it is 32,000. Below 16,000 the chat says that this is too little.
  - Such a server gets 10 minutes to start its answer instead of 3, because it may have to load the model first.
  - Encryption trusts the certificates that the computer trusts, for all providers. So one that a company added works.
  - Tested with servers of our own, one of them with its own certificate. No real local server was tried yet.
  - Known weaknesses: a server that cuts long input without telling is noticed only if the user wrote its real window. The
    field counts only for servers of the user in the new core; the other providers tell their windows themselves. Auto needs
    OpenRouter at its usual address, because JEV is asked there.
- **Part 2** adds the choice about open changes, the modes, pause and pins. `src-tauri/src/new_core/changes.rs` asks the core
  for the changes, and `src/features/agent-chat/openChanges.ts` shows them when the core is done with a chat.
- **A pin needs the number of the message in the core.** The end of a run tells it, so a message can be pinned from then on.
  Only the question, messages sent meanwhile and the answer get one, and chats from before part 2 have none.
- **Looking at open changes takes the chat for a moment.** The bridge lets that and a new message take turns, or the message
  would be refused.
- **Stop ends the run for the screen at once.** The next message waits until the core has really stopped.

**Known weaknesses.**

- Codex can be set to keep its sign-in in the Keychain. That is not supported, and the user is told what to change.
- Changing the provider in a chat keeps the conversation, but loses the cache and the hidden thinking.
- The cards of sub-agents go away with the next message, and one helper cannot be stopped alone.
- In a chat with a pin on an undone message, the model still sees that message, because pins always count.
- The Observability page of the old app does not show these runs. The new app has a Runs tab for them.
- When a reply starts again after a lost connection, and the user sent a message in the middle of it, the half
  above that message stays on the screen.

### Stage 0: the comparison

Choose 10 tasks from real past work, spread so that each stage has something to compare:

| Tasks | Kind | First compared after |
|---|---|---|
| 4 | Read-only: explain code, find a cause, review a change | Stage 1 |
| 4 | Editing: small fix, failing test, change across files, new feature | Stage 2 |
| 2 | Long: fills the context window | Stage 3 |

- **Fixed for both cores:** the starting commit, request text, model and settings, and skill.
- **Success is written down before the first run,** such as "these tests pass" or "names the real cause".
- **Recorded for each run:** success, tokens (cached ones separately), time, turns, and refused or failed
  tool calls.
- **Each task runs three times per core,** because the same model gives different results. We compare the
  middle value and the spread.
- **Later stages repeat the earlier tasks,** so a loss is noticed.

**Known weaknesses.** Ten tasks show large differences, not small ones. Judging an explanation or review
is partly opinion. Provider models can change over time, so rerun the old core if the stages are far apart.

Tool order: read and search, edit, commands and checks, then `apply_changes`. Provider order: Anthropic,
OpenAI, then the others.

### Later: grouping other functions

Once the basic core runs, each of these is a separate choice. "Leave it" is a valid answer.

- Completion checks and supervision. These come first, because the chat uses them.
- Specialised tools. The repository tools are done, see "Knowing the project".
- The remaining model integrations.
- The old workflows. The old loop can be deleted only when nobody uses them any more.
- Code analysis. No plan to touch it.

## Risks

- **Two cores exist for a long time.** This is the price of the smaller scope. After stage 2, new chat
  features go only into the new core, and old code is deleted once nothing uses it.
- **Lost behaviour.** The old code contains many small fixes. Move code and its tests; do not rewrite
  from memory.
- **Old conversations** have only text turns. They must load as plain messages.
- **Workflows depend on today's internals** more than the chat does. Moving them needs
  its own design.
- **0001 and 0003 are still open** and change the same areas. Finish or close them first.

## Not part of this

- Refactoring the code analysis, workflows or transports.
- Project-shared prompts. They come after personal edits, and need approval before first use because a
  cloned repository could contain them.
- Creating new contexts from the IDE.
- A sandbox for commands.
- A Gemini integration, because it is not used.
- New providers or tools, and features of the old workflows.

## Open questions

None at the moment. The parts marked "Proposed" in the table at the top still need review.
