# Use Lumo Code in your editor (ACP)

`lumo acp` runs Lumo Code as an [Agent Client Protocol](https://agentclientprotocol.com) agent,
so editors that speak ACP, such as Zed, can use it as their coding agent. The editor starts
`lumo acp` and talks to it over stdin and stdout. Each conversation you start in the editor is a
Lumo Code session, with the same tools, permissions, project instructions, memory, plugins, MCP
servers and privacy guard as in the terminal. Requests to Lumo are U2L-encrypted as usual, and
signed-in sessions are saved to your Lumo account.

## Set it up

Install Lumo Code and sign in once with `lumo login` (see
[Install Lumo Code](getting-started.md)). Then add it to your editor as a custom agent whose
command is `lumo` and whose arguments are `acp`. In Zed, that goes in `settings.json`:

```json
{
  "agent_servers": {
    "Lumo Code": {
      "command": "lumo",
      "args": ["acp"]
    }
  }
}
```

If `lumo` isn't on the editor's `PATH`, give its full path (`~/.local/bin/lumo` with the
installers). Options go before `acp`, and apply to every session the editor starts:

```json
"args": ["--mode", "auto-edit", "--privacy", "acp"]
```

`--provider`, `--model`, `--mode`, `--harness`, `--privacy`, `--reasoning`, `--full-replies`,
`--web-search` and `--no-sync` all work. `LUMO_HOME` and the other environment variables do
too; set them in the agent's `env`.

If you aren't signed in, the editor offers **Sign in with Proton**, which opens your browser as
`lumo login` does.

## What you get

- **Replies, reasoning and tool calls** stream into the editor's agent panel. Edits show as diffs
  of the file, and commands show their output.
- **Approvals**: in `ask` and `auto-edit` modes, a tool call that needs your OK shows its diff or
  command with **Allow**, **Always allow this tool** and **Deny**. Commands that look destructive
  only offer Allow and Deny. Cancelling a turn denies what's waiting. See
  [Permission modes and approvals](permissions.md).
- **Mode and model** appear as the session's options in the editor (`ask`, `auto-edit`, `plan`,
  `yolo`, and the provider's models).
- **Files you mention** (dragged in, or picked with `@`) are attached as `@path` mentions are in the
  terminal, so the session's trace records what was read. Text you select and add is quoted into
  the prompt, and images are attached.
- **Slash commands**: `/compact`, `/reload`, `/rename`, `/terse`, `/privacy`, and your
  [prompt templates](project-context.md).
- **Earlier sessions**: the editor can list this project's sessions and reopen one, replaying
  the conversation.
- **The editor's MCP servers** are added to the session along with your own. One of yours with
  the same name wins.

## Differences from the terminal

- The model can't ask you questions mid-turn (`user__ask`), since ACP has no way to ask them.
- Lumo Code reads and writes files on disk itself, so it doesn't see edits you haven't saved.
  Commands run in Lumo Code's own shell, not in an editor terminal.
- The review screen (ctrl+r), `!command` shell mode and `/fork` are terminal-only. To review
  what a session changed, `lumo verify` and the terminal's review work on any session.
- Privacy mode doesn't offer to download the name-finding model, since `lumo acp` can't ask.
  The patterns still work. Run `lumo privacy download-model` once to add names and places.

Lumo Code writes its warnings to stderr, which editors keep in the agent's log.

For T3 Code specifically, see [Use Lumo Code in T3 Code](t3-code.md).
