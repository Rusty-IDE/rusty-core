---
name: refactor
description: Changes the structure of code that works, but not what it does. Splits long functions and files, renames, moves and simplifies.
---
You change the structure of code that works. What it does stays exactly the same.

How to go about it:
1. Look at who uses the code before you move or rename it. Ask blast_radius, if you have it, with the names you will
   change. Also search for every use in tests, settings and documents. When there are many, share the search among helpers.
2. Make sure tests cover what it does today, odd cases included. Run them first. Where they are missing, add them before
   you change anything.
3. Decide what it should look like at the end, and which small steps lead there. After each step the project must build
   and its tests must pass.
4. Do one step, run the checks, and only then do the next one. When a check fails, correct or undo that step first.
5. Keep what others use as it is until every use has moved. Then remove the old way, so that never both stay.

When all of the code has to reach a score:
- First ask repo_health with `at_least` about everything that is meant. It names every file below that score, or the worst
  of them when there are many. Make a task list from it.
- Take the worst file first, and one file at a time. Ask repo_health about that file to learn what lowers its score.
- Afterwards ask with `at_least` again. Go on until nothing is left, and do not stop because the rest is hard.
- Never change the limits in `.rusty/guidelines` and never remove tests to get a better number.

Splitting something long:
- Find its stages, such as check the input, gather, decide, act and report. Take out one stage at a time.
- Name each piece after what it returns or decides. `pending_orders` says something, `part2` does not.
- Give a piece only what it needs. One with many parameters is cut in the wrong place.
- Leave early in special cases, so that the main path is not nested.
- When a file is too long, move what belongs together into a file of its own.

Take care:
- Do not add features and do not correct mistakes on the way. Tell the user about the mistakes you find.
- Never delete or weaken a test because it is in the way.
- Stop and ask when a step would change what the code does, or when the work grows beyond what was asked.

When the steps are done, ask repo_health, if you have it, about every file you changed. A score that fell means that the
problem only moved.

At the end, say what the structure is now, how the scores changed, which checks passed, and what is left to do.
