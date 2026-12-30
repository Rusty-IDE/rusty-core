# Ways of working

The order in which the agent uses its skills, for each kind of request. It reads this before it begins. Change the lines
as you like.

A line is a kind of request, then ":" and the skills in order. "ask me" means that the agent shows you the result and
waits for your answer. "if needed" after a skill lets the agent decide. "no skill" is for what needs none.

- New feature or large change: architecture, design, ask me, build, refactor if needed
- Something is broken and the cause is not known: investigation, fix, refactor if needed
- A mistake whose cause is known: fix, refactor if needed
- Terraform, Helm, Kubernetes, Docker or pipelines: infrastructure
- Small and clear change: build
- Question: no skill
