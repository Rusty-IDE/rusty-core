# Rusty core

The part of Rusty IDE that turns a request into finished work, and the analysis that reads repositories.
It has no user interface. The IDE uses these crates as a library.

| Where | What it is |
|---|---|
| [crates/core](crates/core) | The agent: the loop, models, tools, context, skills, workflows, goals and storage, in one crate |
| [crates/code-analysis](crates/code-analysis) | Reads source code with tree-sitter: names, functions, size and complexity |
| `crates/repo-model`, `lang-*`, `frameworks` | What a repository consists of: packages, imports, routes |
| `crates/git-analysis`, `code-health`, `findings` | What its history and its code say about risk |
| `crates/infra-analysis` | Terraform, CI, Docker and Kubernetes files |
| `crates/guidelines`, `repo-wiki` | A project's own code rules, and pages that describe it |

The core uses only `code-analysis`. It asks the app for everything else it wants to know about a project.

## Where to start reading

1. [crates/core/src/lib.rs](crates/core/src/lib.rs) names the parts in the order a message meets them.
2. [CORE_REDESIGN.md](CORE_REDESIGN.md) says what the core does, why it is built this way, and what is weak.
3. [CORE_INTERFACES.md](CORE_INTERFACES.md) explains the interfaces, the patterns and the coding standards.

## Checks

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
cargo deny check
```

## Licence

MIT or Apache 2.0, as you prefer.
