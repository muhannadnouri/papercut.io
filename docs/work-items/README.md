# Work Items

Keep enough context in Git for someone with an offline clone to reproduce a
problem, understand the decision and check the result. The tracker handles
scheduling, assignments and live status.

## Record a Work Item

1. Copy [TEMPLATE.md](TEMPLATE.md) to a file named for the stable ID, such as
   [TRY-10.md](TRY-10.md). Keep that filename if the title or tracker changes.
   If there is no tracker ID, use a short, unique descriptive filename.
2. Summarize the original report in your own words. Separate what the reporter
   observed from what the investigation established. Name the affected revision
   and include steps with expected and actual results.
3. Record the agreed scope, exclusions, decisions and observable acceptance
   criteria. Include a team or public contact role when a handoff matters.
4. Update the same file as the work changes. Tie checked criteria to evidence
   at a specific revision. Distinguish simulated results from device tests and
   leave unverified cases unchecked.

Use relative links for repository files. Include commit IDs and summarize any
decision that would otherwise require opening an external link. Omit unused
fields. Keep private contacts, user documents, credentials and sensitive reports
out of the public repository.
