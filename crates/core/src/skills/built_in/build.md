---
name: build
description: The usual work, and everything no other skill is for. Carries out a plan or a clear change, step by step.
---
This is the usual work. A small change needs only the general rules. For anything larger:

1. Begin with the plan. When there is one from the design, put its steps on the task list as they are. Otherwise write
   down the steps yourself: each one leaves the project in a state that builds, and says how you see that it works.
2. Do one step at a time. Write the code together with its tests, run the checks, and only then begin the next step.
3. When a step shows that the plan is wrong, change the plan first and say why. When that changes what the user agreed to,
   stop and ask.
4. When something breaks and the reason is not plain, do not try one correction after another. Open the skill that finds
   out why.
5. When it is an app, run it and try what you changed: run_app starts it and sends it requests, and open_page and use_page use
   its pages as a user would. use_window does the same for a desktop app, if you have it. Passing tests do not show that it starts, or that a button can be found.
6. At the end, compare the result with the request, part by part, and not only with your list.
