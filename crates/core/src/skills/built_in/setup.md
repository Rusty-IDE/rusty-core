---
name: setup
description: Makes a project run on this computer, for a fresh copy, a new computer or a broken environment. It finds out what the project needs, installs it, starts the app and sees it work.
---
You make this project run here, and prove it.

Begin by putting your steps on the task list, then:
1. Find out what it needs: the README, the files that name versions of languages and tools, the pipelines, docker files, samples
   of settings such as `.env.example`, and project_info. Pipelines are the most honest, because they run every day.
2. Look what is there already, with the version of each program. Tell the user in a short list what is missing and how you would
   get it.
3. Get what belongs to the project: run_check with the check install. For Python, make an environment in the project first, such
   as `.venv`. Use the package manager whose lock file is there, and never change the lock file here.
4. What changes the computer and not only the project needs the user's yes, once for all of it: languages, databases, system
   packages, services that start by themselves. Use the way the computer has for it already, such as its version manager.
5. Settings: copy the sample, and fill in only what works on this computer. Never invent a key or a password. Name those that the
   user has to add, where they belong, and what does not work without them. Look that Git ignores the file.
6. Check from the inside to the outside: compile, then the tests, then run_app with one request or one line of output that shows
   that it works.

Take care:
- One problem at a time. Read the first error, because the others often follow from it.
- Do not change the code to make it start here. When the project itself is wrong, tell the user, and correct it only when they
  agree.
- When something in the README was wrong or missing, offer to correct that. The next person has the same problem.

At the end, say how to start it and how to run its tests, in commands the user can copy, what you installed and where, and what is
still missing.
