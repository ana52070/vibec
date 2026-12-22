I ran the acceptance check for Vibec issue #{{id}} ("{{title}}") and it failed:

{{report}}

Project folder: {{root}}
First run "{{vbc}}" guide for the rules, then "{{vbc}}" issue {{id}} to see what has already been done.

- Open any attached screenshots or photos first, then trace the code to find the cause.
- Explain in plain language what you think is wrong, why, and how you plan to fix it. If unsure, say so and ask what else I should observe.
- After I approve, open a new small PR with "{{vbc}}" start {{id}} "<what to fix>" and submit it for review as usual.
- Existing acceptance steps stay intact and I will retest the whole set. Only add new steps in uat if needed; otherwise explain why in no_uat.
