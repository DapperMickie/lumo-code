# Teach Lumo Code about your project

Lumo Code reads a few kinds of files when it starts, so the agent knows how your project works.
The start screen's **Context** line shows what it found; `/memory`, `/skills` and `/extensions`
show the details.

## Project instructions

Put instructions for the agent in `AGENTS.md` at the root of the project: how to build and test,
code style, things to avoid. Lumo Code also reads `LUMO.md` or `CLAUDE.md` if there's no
`AGENTS.md`. Only the first one found is used, up to 32 KB.

## Memory

Memory is a list of notes the agent keeps for next time.

- `.lumo/memory.md` in the project: notes about this project. Commit it to share with your team.
- `~/.lumo/memory.md`: notes about you, used in every project.

The agent adds notes itself when it learns something worth keeping. You can add one with
`/remember <note>`, for example `/remember tests need the dev database running`. `/memory`
shows both files. You can edit them as ordinary Markdown.

If a [plugin](plugins.md) handles memory instead, turn this off with
`"memory": { "builtin": false }` in `~/.lumo/config.json` (or the project's
`.lumo/config.json`).

Anything not in a note is still in the session files. The agent can search this project's
earlier sessions, and this one, with `sessions__search`, and read them word for word with
`sessions__read`, for example when you say "like we did last week" or when compaction has
dropped an older command's output.

`lumo insights` looks at your recent sessions for wasted effort, such as commands that kept
failing, edits that didn't apply, or the same thing worked out twice, and suggests notes.
`lumo insights --apply` saves them to the project's memory. It's useful to run nightly.

## Skills

A skill is a set of instructions for a particular job, such as cutting a release or writing a
migration. The agent sees each skill's name and description, and reads the whole skill only
when it needs it.

Create a folder with a `SKILL.md` file in `.lumo/skills/` (or `~/.lumo/skills/` for all
projects):

```markdown
---
name: release
description: Cut a release: bump the version, tag, and check the pipeline
---

1. Bump the version in crates/lumo-cli/Cargo.toml.
2. …
```

Lumo Code also reads skills from `.agents/skills/` and `.claude/skills/`. A project's skill
with the same name as one of yours, a plugin's or a built-in one is ignored, with a warning.

Every skill's description goes into each request, so skills you don't use cost tokens. `/vet`
lists skills no session loaded in the last 30 days, skills hidden by another of the same name,
and folders without a `SKILL.md`, along with config files Lumo can't read or settings it
ignores. `/vet fix` hands the list to the agent, which asks before removing anything.

## Prompt templates

A prompt template is a message you send often, saved as a command. Create
`.lumo/prompts/fix-issue.md` (or in `~/.lumo/prompts/` for all projects):

```markdown
---
description: Fix a GitLab issue
---
Fix issue #$1 and add a regression test.
```

Then type `/fix-issue 123`. `$1` to `$9` are the words after the command, and `$ARGUMENTS` is
all of them. Without either, what you type after the command is added to the end. Templates in
`.claude/commands/` work too. A template with the same name as a built-in command is ignored,
and so, with a warning, is a project's template with the same name as one of yours.
