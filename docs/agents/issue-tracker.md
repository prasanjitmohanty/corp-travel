# Issue Tracker: GitHub

Issues and specifications live in GitHub Issues for `prasanjitmohanty/corp-travel`.
Use the `gh` CLI from inside this repository.

## Conventions

- Create an issue: `gh issue create --title "..." --body "..."`
- Read an issue: `gh issue view <number> --json number,title,body,labels,comments`
- List issues: `gh issue list --state open --json number,title,body,labels,comments`
- Comment: `gh issue comment <number> --body "..."`
- Apply or remove a label: `gh issue edit <number> --add-label "..."` or `gh issue edit <number> --remove-label "..."`
- Close an issue: comment with the resolution, then run `gh issue close <number>`
- Native sub-issues and blocking dependencies are preferred when supported by the available `gh` version.

Pull requests are not a triage request surface for this repository.
