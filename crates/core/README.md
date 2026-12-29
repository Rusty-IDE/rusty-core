# rusty-core

The agent core: everything from a request to finished work, in one crate.

The design is in [CORE_REDESIGN.md](../../CORE_REDESIGN.md). The rules, patterns and coding standards are in
[CORE_INTERFACES.md](../../CORE_INTERFACES.md).

## Why it exists

In the core before this one, a message passed through eight crates, so nobody could follow it by reading. This
crate is one place that is read from top to bottom.

## How it works

`src/lib.rs` lists the modules in the order a message meets them:

| Module | Job |
|---|---|
| `front_door` | Build the core, start a run, follow and steer it |
| `recipe` | What is wanted |
| `gate` | Whether a request may run, and what it may do |
| `session` | One run per conversation |
| `run` | The loop, in five steps |
| `context` | What the model sees |
| `skills` | What the agent may do, and when a guide helps |
| `models` | Ask a model, with one bridge per provider |
| `tools` | Do what the model asks for |
| `storage` | Keep chats and runs on disk |
| `protocol` | The data and interfaces they share |

The larger modules have a folder for each topic:

| Folder | What belongs there |
|---|---|
| `tools/built_in` | The tools themselves: read, list, search and change files, run commands, and check projects |
| `tools/calls` | What happens to one tool call |
| `tools/commands` | Running programs, and asking the user first |
| `tools/files` | Reading, listing, searching and changing files |
| `tools/jobs` | Work that goes on in the background |
| `models/sending` | A request to a provider, and its reply |
| `models/signing_in` | How an integration proves who the user is |
| `models/integrations`, `formats`, `rating` | One provider each; shared data formats; how hard the work is, for Auto |
| `protocol/*` | Named after the module that shares the types. `app` is for apps, `basics` for everyone |

Every module explains what it does, what state it owns, why it is built this way, what was rejected, and its
known weaknesses.

## Public API

Apps use `front_door`: `CoreBuilder` builds a `Core`, `Core::start` takes a `Recipe`, and the `RunHandle` it
returns follows and steers the run. Apps implement `Host` and `Credentials` from `protocol`, and may add a
`ToolSource`, `SkillSource`, `FinishCheck` or `Integration`.

## In the workspace

- **Depends on:** `rusty-code-analysis`
- **Used by:** nothing else in the workspace

## Must never

- Let `run` name a tool, provider or store. It sees interfaces only.
- Run a tool before the model's reply is complete.
- Repair a malformed tool call.
