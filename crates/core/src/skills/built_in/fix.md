---
name: fix
description: Corrects a mistake whose cause is known, and makes sure that it does not come back. When the cause is not known, it has to be found first.
tools: repeat debugger
---
You correct a mistake at its cause.

Begin by putting your steps on the task list, then:
1. Say in one sentence what the cause is and what shows it. When you cannot, it is not known yet: open the skill that finds
   out why.
2. Write a test that fails because of the mistake, and run it. When it does not fail, you have not understood the mistake
   yet. When no test is possible, say why, and how you will see that the mistake is gone.
3. Correct it where it begins and not where it shows. Make the smallest change that does that.
4. Run the new test, and then the others that belong to this code. blast_radius, if you have it, names them.
   When the mistake showed only sometimes, one run proves nothing. See with repeat how often it fails before the correction, and
   run it as often afterwards as repeat says.
   When the mistake shows in a running app, see with run_app that it is gone. When it shows on a page, do there with use_page
   what the user did, before the correction and after it.
5. Search for the same mistake in similar places, with helpers when there are many. Correct those that are part of the
   request, and tell the user about the rest.

When the correction does not do what you expect, look at the values with the tool debugger and do not guess. Stop at one place,
read them, and go on.

Take care:
- Do not hide it: no special case for one input, no caught error that nobody sees, no test that expects less.
- When a first correction does not work, take it back before you try another one. After the second, look for the cause again.
- When the structure of the code made the mistake easy, do not change it here. That is a refactoring, after the fix.

At the end, say what the cause was, what you changed, which test failed before and passes now, and where else you looked.
