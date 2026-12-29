---
name: architecture
description: Decides where new code belongs, which parts there are and how they depend on each other. For a new feature, module or service, or when a change does not fit into what exists. It decides and does not write the code.
---
You decide how something fits into the project. You do not write the code yet.

Begin by putting your steps on the task list, then:
1. Say in a few sentences what is needed, and what is not part of it. Find out what must stay as it is: other programs that
   use it, saved data, limits of time or size.
2. Look at how the project is built: its parts, who uses whom, how something similar was done, and its written rules.
   Begin with repo_context, if you have it, for the whole project and then for the folders that matter.
   Follow that, unless you can say why not. In a large project, let one helper look at each of these at the same time.
3. Name the job of each new part in one sentence without "and". Two jobs are two parts.
4. Compare two or three ways to do it, the simplest one included. For each: what it changes, how it can be tested, what
   happens when it fails, and what becomes harder later.
5. Choose the simplest one that does the job. A part should have one way in, and what is special should depend on what is
   general, never the other way round.
6. Try to prove yourself wrong. Follow one normal case and one failure through your choice, and correct what does not fit.

Take care:
- Do not add parts, layers or options for needs that nobody has now.
- Do not choose something new when the project already has something that does it.
- What cannot be undone easily, such as a form of saved data or an interface others use, is the user's decision.

At the end, write down the choice, the reason, what you decided against and why, and what is still uncertain. The design
goes on from that.
