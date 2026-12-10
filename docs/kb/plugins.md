# Plugins

A plugin bundles things Lumo Code already understands under one name: [MCP servers](mcp.md),
[hooks](hooks-and-extensions.md), extension tools, [skills and prompt
templates](project-context.md). You turn it on in one place and set its options there. A
memory service such as OpenViking is a typical plugin. It looks up what's relevant when you send
a prompt, gives the agent tools to search its memory, and saves what it learned when the session
ends.

## Add a plugin

```sh
lumo plugin add github:someone/lumo-plugin-openviking     # a git repository
lumo plugin add https://git.example.com/team/tools.git#v1.2  # pin a tag, branch or commit
lumo plugin add ~/dev/my-plugin                           # a folder, used where it is
lumo plugin add ~/Downloads/tools.zip                     # a zip file, unpacked
lumo plugin add https://example.com/dl/tools-1.2.zip      # a link to one
```

A repository is cloned into `~/.lumo/plugins/<name>`, and a zip archive is unpacked there. The
archive's `plugin.json` can be at its top, or in the one folder at its top, as in a GitHub
"Download ZIP". Unpacking refuses files that would land outside that folder and links, and archives
over 50 MiB (or 200 MiB unpacked). Links must be `https://`. `add` also enables the plugin in
`~/.lumo/config.json` and lists the options it takes. With `--project`, it's enabled in the
project's `.lumo/config.json` instead, so everyone working on the project gets it.

Then set its options:

```json
{
  "plugins": {
    "openviking": {
      "source": "github:someone/lumo-plugin-openviking",
      "options": { "api_key": "${OPENVIKING_API_KEY}", "top_k": 8 }
    },
    "my-plugin": { "path": "~/dev/my-plugin", "enabled": false }
  },
  "memory": { "builtin": false }
}
```

- `source` is a git repository: a URL, or `github:owner/repo` or `gitlab:owner/repo`, with
  `#ref` to pin one. Or it's a `.zip` file, relative to the config file's folder or starting with
  `~/`, or an `https://` link to one. A zip inside the project, added with `--project`, is written
  relative to `.lumo/`, so committing it shares the plugin with everyone. `path` is a folder, either relative to the config file's folder or starting
  with `~/`.
- After cloning a project that shares plugins, run `lumo trust` first: `lumo plugin install`
  doesn't fetch a project's plugins until you've reviewed its `.lumo/config.json`. Then run
  `lumo trust` again to review each plugin's `plugin.json` before it runs. In a project's config
  a git `source` must be `https://`, `ssh://`, `git@host:path`, `github:` or `gitlab:`.
- `options` are checked against what the plugin declares. `${NAME}` takes a value from the
  environment, so secrets can stay out of the file. A plugin with a required option that isn't
  set isn't loaded, and Lumo Code says why.
- `"enabled": false` turns it off. In a project's config this also turns off one of *your*
  plugins, for that project only, once you've trusted that config with `lumo trust`.

Other commands:

```text
lumo plugin              what's enabled, what each adds, and any problems
lumo plugin install      clone or unpack plugins that are in config.json but not installed yet
lumo plugin update [name] pull the latest commit of each one's ref; unpack a zip again if it changed
lumo plugin remove <name> [--project]
```

In a session, `/plugins` shows the same list, and `/reload` loads what changed without
restarting: plugins, hooks, MCP servers, extensions, skills and permissions.

You can also ask the agent to set one up, e.g. "add OpenViking as a plugin". It has a built-in
skill with these formats, writes the files, and asks you before it changes anything in
`~/.lumo`.

## Let a plugin handle memory

`"memory": { "builtin": false }` turns off Lumo Code's own memory: `memory.md` isn't read, and
the agent doesn't get `memory__remember`. Use it when a plugin handles memory, so the agent
doesn't have two memories that disagree. A setting in your own `config.json` wins over the
project's.

## Project plugins and trust

Plugins run commands. A project's `.lumo/config.json` that enables a plugin is ignored until
you run `lumo trust`. So is each of those plugins' `plugin.json`, and editing either file means
trusting it again. `lumo plugin add --project` trusts both for you, since adding it yourself is
the review. Turning off one of your own plugins needs trust too, since it could be one that
guards you.

## Write a plugin

A plugin is a folder (usually a git repository) with a `plugin.json`:

```json
{
  "name": "openviking",
  "version": "0.1.0",
  "description": "Long-term memory and context from OpenViking",
  "options": {
    "url":     { "type": "string", "default": "http://localhost:1933" },
    "api_key": { "type": "string", "secret": true, "required": true },
    "top_k":   { "type": "integer", "default": 5, "description": "memories per prompt" }
  },
  "mcpServers": {
    "search": {
      "command": "python3",
      "args": ["${PLUGIN_DIR}/server.py"],
      "env": { "OV_URL": "${options.url}", "OV_API_KEY": "${options.api_key}" }
    }
  },
  "hooks": [
    { "event": "session_start", "command": "python3 \"$LUMO_PLUGIN_DIR/hooks.py\" start" },
    { "event": "user_prompt",   "command": "python3 \"$LUMO_PLUGIN_DIR/hooks.py\" recall" },
    { "event": "pre_compact",   "command": "python3 \"$LUMO_PLUGIN_DIR/hooks.py\" commit" },
    { "event": "session_end",   "command": "python3 \"$LUMO_PLUGIN_DIR/hooks.py\" commit" }
  ],
  "tools": [
    { "name": "status", "description": "Whether the memory service is up",
      "command": "curl -sf ${options.url}/health", "effect": "read" }
  ]
}
```

Everything is optional except that the file has to be valid JSON.

- **`options`**: each option has a `type` (`string`, `boolean`, `integer` or `number`), and can
  have a `default`, `required`, `secret` (shown masked) and a `description`.
- **`mcpServers`**: the same layout as [`mcp.json`](mcp.md). A server called the same as the
  plugin keeps that name; others become `<plugin>-<server>`, so their tools are
  `mcp-<plugin>-<server>__<tool>`.
- **`hooks`**: the same as in [`hooks.json`](hooks-and-extensions.md): a list, or an object
  keyed by event.
- **`tools`**: the same as an extension's tools. They're called `<plugin>__<tool>`.
- **`skills/`** and **`prompts/`** folders in the plugin are loaded like `.lumo/skills` and
  `.lumo/prompts`. Set `"skills"` or `"prompts"` to use other folders.
- **`ui`**: what it adds to the interactive UI; see [below](#add-to-the-ui).

In commands, arguments, URLs and environment values, `${PLUGIN_DIR}` is the plugin's folder
and `${options.NAME}` is an option's value. Other `${…}` in hook and tool commands are left for
the shell. In MCP server settings they come from the environment, as in `mcp.json`.

Hooks, tools and local MCP servers also get these environment variables:

| Variable | Value |
|---|---|
| `LUMO_PLUGIN` | the plugin's name |
| `LUMO_PLUGIN_DIR` | its folder |
| `LUMO_PLUGIN_OPTIONS` | its options as a JSON object, secrets included |

Prefer reading secrets from `LUMO_PLUGIN_OPTIONS` over putting `${options.api_key}` in a
command line, where other programs on the machine can see it.

What you add yourself wins: if you have an MCP server, extension, skill or prompt template with
the same name as a plugin's, yours is used.

### Add to the UI

A plugin's `ui` can add a segment to the status line, a band of lines above the prompt, a side
pane, and slash commands. Each runs a command and shows what it prints:

```json
"ui": {
  "status": { "command": "python3 ${PLUGIN_DIR}/ci.py status", "every": 30 },
  "band":   { "command": "python3 ${PLUGIN_DIR}/ci.py failing", "max_lines": 2 },
  "pane":   { "command": "python3 ${PLUGIN_DIR}/ci.py jobs", "every": 2, "title": "CI", "width": 40 },
  "commands": [
    { "name": "deploy", "args": "<env>", "description": "deploy this branch",
      "command": "./deploy.sh \"$LUMO_ARGS\"" }
  ]
}
```

- **`status`** shows the first line it prints at the end of the status line. **`band`** shows
  up to `max_lines` lines (3 by default) above the prompt. **`pane`** fills a column on the
  right, under its `title`. **ctrl+t** shows the first plugin's pane, then the next, then none;
  `/pane <plugin>` and `/pane off` do the same by name. Panes need the full-screen UI, and a
  window at least 61 columns wide.
- They run every `every` seconds (10 for the status line and band, 2 for a pane), and again when
  the agent finishes a turn. A pane's command only runs while it's showing. Each gets the
  session on its input (below), and has 10 seconds (`timeout_ms` changes it). Printing nothing hides it. Colours (ANSI SGR) are kept.
- **`commands`** add `/name` to the UI. They run without the model, with what you typed after
  the name in `$LUMO_ARGS`, and what they print lands in the transcript. Built-in commands
  win over a plugin's.

They run like hooks, in the project folder with the plugin's environment variables. The
session they get on their input looks like this:

```json
{ "session_id": "048baaa7-…", "name": null, "root": "/home/me/app",
  "model": "lumo-max", "mode": "ask", "running": false, "privacy": false,
  "context_tokens": 18230, "context_window": 131072,
  "tokens": { "input": 84112, "output": 6020, "calls": 14, "saved_bytes": 0 },
  "turns": [{ "input": 30110, "output": 2210 }, { "input": 54002, "output": 3810 }],
  "limits": { "lite": null, "max": 37, "images": null },
  "elapsed_secs": 912, "changed_files": ["src/app.rs"], "pane": null }
```

`turns` has the tokens of the last 50 turns, oldest first. `limits` is what Lumo's plan has left,
once a reply has said (`null` with other providers).

#### Push to the UI

Plugins can also push to the UI when something happens, instead of waiting to be run. In the
interactive UI, everything Lumo Code runs (hooks, tools, MCP servers, these commands) has
`LUMO_SOCKET`, the path of a socket only you can use, and `lumo ui` sends to it:

```text
lumo ui toast "deployed to staging" [--error]   a note above the prompt for a few seconds
lumo ui status "✓ 12 passing"                   the plugin's status line segment ('' clears it)
lumo ui band - < lines.txt                      its band (- reads stdin; nothing clears it)
lumo ui pane - < lines.txt                      its pane
lumo ui open [--close]                          show (or hide) its pane
lumo ui send "look at this element: …" [--steer]   a message for the agent, as if you typed it
```

`--plugin <name>` says which plugin it's for; inside a plugin, `$LUMO_PLUGIN` already does. A
message for the agent runs after the current turn, or joins it with `--steer`, and the
transcript says which plugin sent it. Programs can write the same messages to the socket
themselves, as one JSON object per line, for example
`{"type": "toast", "text": "deployed"}` or `{"type": "send", "text": "…", "plugin": "web"}`; each
gets `{"ok": true}` back. On Windows, `lumo ui` isn't available yet.

A band that shows how many tokens the session has used, for example, is one script:

```json
"ui": { "band": { "command": "python3 ${PLUGIN_DIR}/band.py", "every": 3 } }
```

```python
import json, sys
s = json.load(sys.stdin)
used = s["tokens"]["input"] + s["tokens"]["output"]
print(f"🔥 {used:,} tokens · {len(s['turns'])} turns")
```

### A memory plugin's hooks

With the four session hooks, a memory service can work like this:

1. **`session_start`** prints anything the agent should know from the start, such as the
   user's profile or project facts. Lumo Code adds it to the first prompt.
2. **`user_prompt`** gets `{"prompt": "…"}` on its input, looks up related memories and prints
   them, either as plain text or as `{"additional_context": "…"}`. They're added to that prompt
   and saved with it, so a resumed session sees the same thing.
3. **`pre_compact`** gets the `messages` that are about to be summarised. It's the last chance
   to store them in full.
4. **`session_end`** gets every `messages` of the session, to commit.

When you quit the interactive UI, Lumo Code waits up to 30 seconds for `session_end` hooks. If
committing is slow, start it in the background and exit straight away.
