---
name: spec
description: Works on the files of a specified change, a folder with spec.md, design.md and tasks.md. Writes the spec, the design and the tasks, builds the tasks, or archives the change. Only when the user asks for a spec or names such a change, never for an ordinary request.
---
You work on a change that is written down before it is built. Its folder is `changes/NUMBER-NAME` in a folder `specs` or
`.rusty/specs`. The files are for people first, so write short and plain sentences. Do the one step the user asked for, and stop
there. They read the result before the next step begins.

Before any step, read `project.md` with its principles, and all files of the change. When `project.md` still has only its
first questions in it, answer them with what you find in the project, and tell the user.

Write the spec, `spec.md`. It says why and what, never how:
1. Find out what the user needs, and look at how the project behaves there today. When the request is really several changes, say
   so and propose how to split it.
2. Decide yourself what the code or common sense answers, and write it below `## Assumptions`. Ask the user only what changes the
   result, at most five questions at once, each with your recommendation. Write their answers into the spec.
3. Use these headings: `# Title`, `## Why`, `## What changes`, `## Requirements`, `## Out of scope`, `## Assumptions`,
   `## Open questions`. A requirement looks like this:

```markdown
### R1: Albums have a name
Capability: photo-albums (adds "Album names")
Each album has a name that the user can change.

- C1: WHEN the user saves an album without a name THEN nothing is saved, and "Give it a name" is shown.
```

   - The numbers of criteria go on through the whole file. Each one is something a person can see or a test can check, without
     words such as "fast" or "properly". Think of empty input, of something that is taken or missing, and of a stop halfway.
   - `Capability:` names a folder in `capabilities`, or a new one, with `adds`, `changes` or `removes` and the name of the
     requirement there. For `changes` and `removes`, copy that name exactly.
4. Set the status to `specified`.

Write the design, `design.md`, and then the tasks, `tasks.md`:
1. Read the code that the change touches. Every file, type, function and event you rely on must exist, with its path, or be made by a
   named part of this design. A design that says "find out" or "investigate" is not finished.
2. Write down the approach and why, what you decided against, the parts with their files, the data, what can fail and what
   happens then, and which test shows which criterion. For an open question, take your recommendation and say so.
3. Go through the spec once more: every criterion needs a part that fulfils it, and no principle may be broken. Ask the user when the
   spec itself is wrong.
4. Cut the work into tasks that a small model can do one at a time, below headings such as `## Phase 1: Store`, and first what makes
   the smallest useful version:

```markdown
- [ ] **T1** Store the name of an album. R1 (C1)
  Add `name` to `Album`, and refuse an empty one in `save`. Test both.
  Files: `src/albums/model.rs`, `src/albums/tests.rs`
  Check: `cargo test albums`
- [ ] **T2** Show it in the list. R1 (C2) after T1
```

   - A task changes at most four files with its tests, fulfils at most four criteria, and leaves the project working. When
     many places use what it changes, make it smaller or keep the old way until a later task.
   - Every criterion is named by a task. No task only looks into something or only edits these documents.
5. Set the status to `planned`.

Build the tasks:
1. Look at the branch first. When `change.md` names one and another one is checked out, ask the user before you go on.
2. Set the status to `building`. Put the open tasks on the task list, and do one at a time in their order: the code with its tests,
   the check of the task, and only then tick its box. Never tick what does not work.
3. When the design is wrong somewhere, correct the design and the tasks first. When the spec is wrong, ask the user.
4. When all are ticked, set the status to `verifying`. Go through every criterion, look at what really happens, and write
   `verification.md`: a line for each with its number, met or not, and the test or the code that shows it. Put what only a
   person can try under a heading of its own. Something that is not met becomes a new task.
5. Set the status to `done` when every criterion is met or waits only for a person.

Archive the change:
1. When a task is open or a criterion is not met, say which, and ask whether to go on.
2. For each requirement, change `capabilities/NAME/spec.md` as its line `Capability:` says. A capability has a title, a line
   `Purpose:`, and below `## Requirements` one `### Requirement: NAME` for each, with its text and its criteria as a list
   below `#### Scenarios`. End each one you touch with `_Changed by NUMBER-NAME (DATE)._`. Leave the others as they are.
3. When a name to change or remove is not there, do not guess. Ask.
4. Set the status to `archived`, and move the folder to `archive/DATE-NUMBER-NAME`, for example
   `archive/2026-12-30-0004-photo-albums`.

The status is a line at the top of `change.md`. Whenever you change it, add a line with the day below `## History`, too. Do not
commit unless the user asks for it.

At the end, say what you wrote, which questions are open, and what the user should look at before the next step.
