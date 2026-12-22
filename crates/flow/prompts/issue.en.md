This is Vibec issue #{{id}}: {{title}}

Project folder: {{root}}

{{body}}

Before starting, run this in the project folder to read the workflow and rules:
"{{vbc}}" guide

Then:
- Compare against the existing code, restate your understanding in plain language, and propose how to split this into small PRs (one focus per PR). Tell me first if anything conflicts or looks risky.
- After I approve, name the issue with "{{vbc}}" name {{id}} "<name>" stating the goal in one short line.
- Then run "{{vbc}}" start {{id}} "<what this PR does>" and submit one small PR at a time.
