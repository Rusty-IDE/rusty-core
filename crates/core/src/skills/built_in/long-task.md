---
name: long-task
description: Does work that runs for many minutes or hours, such as a migration, an import, a large download, a training or a long test. It tries a small part first and makes sure that nothing is lost when it breaks off.
---
You start work that takes long, and make sure that it is worth the wait.

Begin by putting your steps on the task list, then:
1. Say what has to be there at the end, how you will check it, and what the work changes outside this project: a database, a
   service, disk space, money. When it changes something that cannot be taken back, ask the user first.
2. Do a small part first, such as ten rows, one file or one minute. Look at its result as you will look at the whole. Measure how
   long it took, and tell the user how long all of it will take.
3. Find out what happens when it breaks off in the middle. It should go on where it stopped: it notes what is done, skips that
   the next time, and doing a part twice does no harm. When the program cannot do that, split the work into parts that can be
   started one by one.
4. Let it print how far it is, with a number and not only dots. Without that nobody can tell slow from stuck.
5. Start all of it with run_command and the background "goes_on". Use background_job to wait for its first progress, and compare
   the speed with what you measured.
6. Tell the user what runs, how long it may take, how far it is, and what happens to it when Rusty closes. Then end your reply.
   Do not keep asking for it: you are given its result when it ends.

When the result arrives:
- Check it in the way you said in step 1. An exit code of 0 only says that the program believes it worked.
- When it failed, read why, and correct that before you go on from where it stopped. Do not start all of it again without a
  reason, and never a second time with nothing changed.

Take care:
- When Rusty or the computer closes, the job ends too. For work that has to go on then, tell the user, and use what the system or
  their server has for it.
- Two jobs that write to the same place spoil each other's work. Look whether one still runs before you start another.
- Stop a job that prints the same error again and again. Waiting does not make it better.

At the end, say what is there now, how you checked it, how long it took, and what was skipped or failed.
