# Connect other tools with MCP

MCP (Model Context Protocol) servers give Lumo Code tools from other programs and services. With
them it can read your issue tracker, query a database, look things up in your docs, or drive a
browser. Most services that have an MCP server document how to add it. Lumo Code reads the same
settings.

If you've set up MCP servers in Lumo Desktop, Lumo Code can use them too, once you're signed in
with the same account and have approved each one with `lumo trust` (or `lumo mcp enable
<name>`).

## Add a server

The quickest way is `/mcp` in a session, or `lumo mcp add` at a terminal. Both list servers
Lumo Code already knows how to set up: Slack, Atlassian (Jira and Confluence), GitHub, Linear,
Notion, Sentry, Datadog, PagerDuty, Grafana, Dropbox, Figma, Chrome DevTools, Zendesk,
Greenhouse and [Proton Mail](#proton-mail). Pick one, answer what it asks (a token, a region,
nothing at all), and Lumo Code saves it, signs you in in your browser if the service wants that,
and checks that it connects. The session picks the new server up straight away.

```text
lumo mcp add                       choose from the list
lumo mcp add slack                 set up one by name
lumo mcp add jira https://mcp.atlassian.com/v2/mcp
lumo mcp add db npx -y @bytebase/dbhub --dsn '${DATABASE_URL}'
lumo mcp add -H 'Authorization: Bearer ${API_TOKEN}' api https://example.com/mcp
```

For a server that isn't listed, choose **Another server** and give its web address or the command
that starts it; options such as `-H` go before the name, since everything after the address or
command is passed on to it. `-e NAME=value` sets an environment variable for a local server, `--project`
saves it for this project only, and `--no-browser` prints sign-in links instead of opening them.

Tokens and passwords you type in aren't written to the file: they go to your Keychain, and the
file says `${secret:NAME}` where they're used.

`/mcp` also shows each server and whether it works. Choose one to sign in or out, turn it off
or on, or remove it. At a terminal that's `lumo mcp`, `lumo mcp login <name>`,
`lumo mcp disable <name>`, `lumo mcp enable <name>` and `lumo mcp remove <name>`.

### Writing the file yourself

Servers are kept in `~/.lumo/mcp.json`, which you can also edit:

```json
{
  "mcpServers": {
    "github": {
      "command": "npx",
      "args": ["-y", "@modelcontextprotocol/server-github"],
      "env": { "GITHUB_PERSONAL_ACCESS_TOKEN": "${GITHUB_TOKEN}" }
    },
    "linear": { "url": "https://mcp.linear.app/mcp" }
  }
}
```

There are two kinds of server:

- A **local server** is a program Lumo Code starts: give its `command`, and optionally `args`,
  `env` and `cwd`. It starts in your project folder unless `cwd` says otherwise. It doesn't
  inherit your shell's environment, only what programs need to run (`PATH`, `HOME`, locale,
  proxy and certificate settings, and the like), so a token you've exported (`GITHUB_TOKEN`,
  `AWS_*`) reaches a server only if its `env` passes it on, as in `"${GITHUB_TOKEN}"` above.
- A **remote server** is a web address: give its `url`, and optionally `headers`. Use the
  address for "streamable HTTP", which often ends in `/mcp`. Older SSE-only addresses don't
  work.

Other settings:

- `${NAME}` is replaced with the environment variable `NAME`, so tokens can stay out of the file.
  `${NAME:-fallback}` gives a fallback. If a variable isn't set and has no fallback, that
  server is skipped with a warning.
- `${secret:NAME}` is filled in from Lumo Code's Keychain, where `lumo mcp add` and `/mcp`
  keep what you type in.
- `"disabled": true` turns a server off without removing it.
- `"tools"` lists the server's tools to offer, and `"excludeTools"` ones to leave out, by the
  names the server gives them. `*` matches anything: `"tools": ["search_*", "get_*"]`.
- `"defer"` says when the model gets the server's tools: `true` only once it asks for them,
  `false` from the start. See [Tools load when they're needed](#tools-load-when-theyre-needed).

Then check that it works:

```text
lumo mcp                 each server, where it's set up, and whether it connects
lumo mcp tools github    what a server offers
```

Lumo Code opens straight away and connects your servers in the background; the start screen
says "connecting… MCP servers" until they're ready. If you send a message before then, it waits
for them, so the model has their tools from the first reply. A server that doesn't answer
within 20 seconds is left out, with a warning.

## Servers for one project

A project can have its own servers in `.lumo/mcp.json` or `.mcp.json`, in the same format.
These can start programs on your machine, so Lumo Code doesn't use them until you've looked at
them and run `lumo trust`, the same as project hooks. Changing the file means trusting it again.
If a project server has the same name as one of yours, yours is used.

## Signing in to a remote server

Some remote servers want you to sign in. `lumo mcp` tells you when one does. Then run:

```text
lumo mcp login linear
```

This opens the sign-in page in your browser; `--no-browser` prints the link instead. Once you've
signed in, Lumo Code keeps the tokens in your Keychain and renews them itself. `lumo mcp logout
linear` forgets them.

If the server needs particular settings to sign in, add them under `oauth`: `scopes`,
`clientId` (for a server that doesn't let apps register themselves), `redirectPort` (when that
client only accepts one port), `resource` and `authorizeParams`. `scopes` is a list (`["read:jira-work", "offline_access"]`) or one
space-separated string. Without `scopes`, renewing a sign-in keeps whatever the server granted.

A server whose settings are wrong is left out, with a warning naming it, and the file's other
servers still load. `lumo mcp` prints the warnings.

## Proton Mail

Lumo Code reads and sends Proton Mail through [Proton Mail Bridge](https://proton.me/mail/bridge),
so your mail never leaves your machine unencrypted. Start Bridge, then choose Proton Mail in
`/mcp` (or run `lumo mcp add proton-mail`) and give the username and password Bridge shows for
your account, which aren't your Proton password. Bridge shows a port and a security setting
(STARTTLS or SSL) for IMAP and for SMTP, and the two can differ: enter each as it shows them. Lumo Code checks that it can log in before saving.

The model can list, search and read messages, and send email. In ask mode, sending asks first.

## Lumo Desktop's servers

Lumo Code only reads Lumo Desktop's servers and their saved tokens and keys; it never changes
them. So:

- **Each one waits for your approval** before Lumo Code starts it or sends it Desktop's saved
  tokens: `lumo trust` shows what it runs or connects to and asks, and `lumo mcp enable <name>`
  approves one. If the server is later pointed at another address or program, it asks again.
- **The first time**, macOS asks whether Lumo Code may use Lumo Desktop's saved secrets.
  Choose **Always Allow** so it doesn't ask again. On Linux they're read from the system keyring
  (GNOME Keyring, KWallet), which needs to be running.
- **A server you signed in to in Lumo Desktop** needs its own sign-in in Lumo Code: `lumo mcp`
  says so, and `lumo mcp login <name>` does it. Lumo Code doesn't use Desktop's sign-ins, since
  Desktop renews them and macOS would ask for your password after every renewal.
- **To use your own settings for a server** instead, add one with the same name to
  `~/.lumo/mcp.json`; yours wins.
- **To turn one of Desktop's servers off** for Lumo Code only, use `/mcp` or
  `lumo mcp disable <name>`.
- **To stop using Desktop's servers** altogether, add `"lumoDesktop": false` to
  `~/.lumo/mcp.json`.

## How the tools behave

- **Names.** A server's tools are named `mcp-<server>__<tool>`, for example
  `mcp-github__create_issue`. You'll see them on tool cards, and you can use them in
  [permission rules](permissions.md) and [hooks](hooks-and-extensions.md), such as
  `mcp-github__*`.
- **Approvals.** In ask mode, Lumo Code asks before calling a tool, unless the server is one
  you added yourself (or Lumo Desktop's) and marks the tool as read-only. A server a project
  adds could label anything read-only, so every one of its tools asks, and plan mode refuses
  them. Use an [allow rule](permissions.md) such as `mcp-myserver__list_*` for tools you trust, or
  a `read` rule for ones that only read. Descriptions and instructions count as trusted only for
  catalog servers (at exactly the catalog's address, or Lumo Code's own Proton Mail server).
- **Results.** Text comes back to the model. Images aren't passed on yet; the model is told
  there was one.
- **Start-up.** Lumo Code remembers each server's tools, so sessions start without waiting. The
  splash shows how many servers are connected. A server that can't be reached is left out, with
  a notice.
- **Logs.** What local servers print goes to `~/.lumo/mcp/logs/<name>.log`, which is the place
  to look when one doesn't start.

## Tools load when they're needed

Every tool the model can call is described in every request, and some servers have dozens of
tools with long descriptions: Sentry's take about 45,000 tokens. So when all your servers' tools
together would take more than a tenth of the model's context window, none of them are offered at
the start. The model sees each server's name and the names of its tools, and loads a server with
`mcp__enable` when a task needs it. From then on that server's tools are there for the rest of
the session, including after `/reload` and when you resume it.

To keep a server's tools always there, set `"defer": false` on it; to always wait,
`"defer": true`. Leaving out tools you never use with `"tools"` or `"excludeTools"` saves
context too, whether or not the server is deferred.
