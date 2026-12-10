# Hunting: watch errors and tickets in the background

A hunt keeps an eye on the places problems show up (an error tracker, a dashboard's alerts, an
issue tracker) and tells you when something needs attention. It polls MCP tools you already use
with Lumo Code, has a read-only agent triage whatever changed, and alerts on Slack, by email or
on the desktop. Triage reads the project too, so an alert says where in the code a problem
probably starts.

With a `fix` section, it can also fix what it finds and open draft merge requests (see
[Fixing](#fixing-draft-merge-requests)).

![The hunt loop: errors, logs, CI, tickets and support channels around what you ship feed the hunt, which alerts, opens a draft merge request with a fix, and replies on the ticket](images/hunt-loop.svg)

## Set one up

Run `lumo hunt setup` in the project. It opens a setup page in your browser (`lumo hunt start`
does too when there's no `.lumo/hunt.json` yet, and `lumo hunt setup` opens it again later to
change things). You don't need anything connected first:
- **What should the hunt do?** Catch problems, find what to build ([Discover](#discover-hunting-for-what-to-build)),
  or both.
- **What do you want to watch?** Pick from errors and crashes, errors in logs, alerts and
  metrics, incidents and on-call, bug reports, failing CI, security alerts and support
  questions; or feature requests, feedback, App Store reviews, competitors' releases and any
  feed or public page. Each says where it would come from: one of your [MCP servers](mcp.md),
  a connector to add, or nothing at all for a feed or page.
- **Connect what's missing.** When none of your servers can watch something, the page offers the
  connectors that can (Sentry, Datadog, Grafana, PagerDuty, GitHub, Linear, Jira, Slack,
  Zendesk) and connects one as `lumo mcp add` does: tokens go to your keychain, and you sign in
  in the browser if it asks. Only the catalog's connectors can be added from the page; a server
  of your own is added at the terminal. A hunt that's already running polls a server connected
  this way once it's restarted.
- **A question or two for each.** Which Sentry organization and project, which Grafana
  datasource, which repository, Jira site and project or Slack channel, picked from what the
  server lists where it can (the repository comes from `git remote`). For App Store reviews,
  paste the app's link. "Try it" shows what the hunt would read, and **Customise** opens every
  argument of the tool.
- **What to discover**, when you picked something to build from: what the product cares about,
  how much evidence a need takes before it gets a brief (a few, some or lots), and whether a
  digest goes out daily, weekly or never.

**Advanced** shows every server and tool instead, with ready-made sources for the tools it knows,
for a tool there's no question for or arguments the questions don't cover. Once there's a
`hunt.json`, the page opens on what it watches, and **Add something to watch** goes back to the
questions.

After that:
- **Alerts.** Desktop, Slack and email. Slack posts with a server you've already connected, so
  there's no webhook to make; a webhook still works where there's no such server. Paste a webhook
  or password and it's kept for this project in your keychain (on other systems, in
  `~/.lumo/secrets.json`, readable only by you); `hunt.json` only says `${SLACK_WEBHOOK_URL}`. A
  variable set in the environment wins.
- **Save.** "Run it once" polls every source and has triage read it, showing what would be
  alerted about right now, without sending or saving anything. Tune the sources and the
  project notes until it flags the right things, then save (which trusts the file) and start.
  Once there's a `hunt.json`, adding, editing or removing a source saves it straight away.
  Other changes show a bar with "Save and trust" until you save or discard them.

![The setup page: the sources being watched, the MCP servers, and ready-made sources for GitHub](images/hunt-setup.png)

To have the agent do it instead, run `lumo hunt init`, or `/hunt` in a session with what you
want watched (`/hunt Sentry errors for checkout`). The agent asks the same questions as the
page, before it digs, and you answer by picking from its suggestions, or by typing your own
answer under "Other":
1. **What to watch**: problems, what to build or both, and which of the goals above, each with
   where it would come from. For one that none of your servers can watch, it names the connector
   to add (`lumo mcp add sentry`) and carries on with the rest.
2. **Which projects, channels or boards** in each: it makes one listing call (Sentry's projects,
   Jira's projects, Slack's channels, Grafana's datasources) and offers what came back.
3. **The query.** Only then does it call the source tools, once or twice each, to tune them to
   your choices. If the results look wrong, it shows you and asks.
4. **Alerts and focus**: where alerts go, from which severity, how often to poll, and what
   matters most.
5. **What to discover**, if you picked anything to build from: what the product cares about,
   the evidence a brief takes, and how often a digest goes out.
6. It writes `.lumo/hunt.json`.

Before trusting the file, preview it:

```text
lumo hunt run --dry-run
```

This polls each source once and triages what it returns. It shows each finding and whether it
would be alerted about, without sending or saving anything, so the real hunt still alerts about
all of it. On a file you haven't trusted yet, the preview only calls tools that MCP servers you
set up yourself mark as read-only.

Or write `.lumo/hunt.json` yourself:

```json
{
  "interval": "5m",
  "sources": [
    { "name": "errors", "server": "sentry", "tool": "search_issues",
      "args": { "query": "is:unresolved lastSeen:-1h" } },
    { "name": "tickets", "server": "gitlab", "tool": "list_issues",
      "args": { "labels": "bug", "state": "opened" }, "interval": "30m" }
  ],
  "notify": "warning",
  "instructions": "Checkout and sign-in errors matter most. Ignore errors from staging.",
  "alerts": {
    "slack": { "server": "slack", "tool": "slack_send_message",
               "args": { "channel_id": "C0123456", "text": "{{text}}" } },
    "email": {
      "to": ["oncall@example.com"],
      "from": "lumo-hunt@example.com",
      "smtp": { "host": "smtp.example.com", "port": 587,
                "username": "lumo-hunt@example.com", "password": "${SMTP_PASSWORD}" }
    },
    "desktop": true
  }
}
```

- **`sources`**: each one calls `tool` on the MCP server `server` with `args`. `name` is how
  it's shown and is part of each incident's key, so name it after what it watches (`shop-web`,
  `shop-api-logs`) rather than the tool. `lumo hunt rename <old> <new>` renames one and moves
  its incidents with it. You can ask the agent to set this up; it knows the format.
- **`interval`**: how often to poll, in minutes (`5m`) or hours (`1h`), at least a minute. A
  source can set its own.
- **`notify`**: the lowest severity that's alerted about: `info`, `warning` (default) or
  `critical`.
- **`instructions`**: what matters in this project, for triage.
- **`model`**: the model for triage, if not your default.
- **`page`**: set it to `false` to not serve [the page](#the-page).
- **`alerts`**: any of Slack, email over SMTP (`security` is `starttls` by default, or `tls`, or
  `none` for a relay on the same machine), and desktop notifications (macOS and Linux).
  `${NAME}` takes a value from the environment, or else from what the setup page stored for this
  project, so keep webhooks and passwords out of the file.
- **`alerts.slack`** posts with a tool on an MCP server you've connected — `{"server": "slack",
  "tool": "slack_send_message", "args": {...}}` — which needs no webhook and keeps no secret in the
  file, since the server is signed in through `lumo mcp login`. One of the tool's argument values
  must be `{{text}}`, where the alert goes; the rest are the tool's own arguments, and a `${NAME}`
  among them is filled the same way. `lumo mcp tools slack` lists the tools and what each takes.
  Instead of a server, `{"webhook": "${SLACK_WEBHOOK_URL}"}` posts through an [incoming
  webhook](https://api.slack.com/messaging/webhooks). The setup page offers the servers whose tools
  look like they post a message.

  On macOS, desktop notifications come from a small "Lumo Code" app the hunt keeps in
  `~/.lumo/notifier`, so they carry Lumo Code's icon, and clicking one opens the page at that
  incident, wherever the hunt's page is running now. The first one makes macOS ask whether to allow them; if you said no, turn them on
  under System Settings › Notifications › Lumo Code.

A `hunt.json` decides where the project's errors are sent, so it's ignored until you run
`lumo trust`, and editing it means trusting it again. The page acts on the running hunt's own
copy, or else on a trusted file: with an untrusted one it shows no fix's changes, can't post or
ask for a reply, and can't change a repo's `test`.

## Run it

```text
lumo hunt                 the dashboard: every attached project's hunt in one place (below)
lumo hunt attach          put this project on the dashboard
lumo hunt detach          take it off (its hunt keeps running)
lumo hunt run             hunt in the foreground; ctrl+c stops
lumo hunt start           hunt in the background (the log is shown; sets up first if needed)
lumo hunt stop
lumo hunt status          whether it's running, each source's last poll, and the incidents
lumo hunt setup           set up or change the hunt on a page
lumo hunt init [what]     have the agent set up .lumo/hunt.json from your MCP servers
lumo hunt run --once      poll every source once and exit, e.g. from cron or CI
lumo hunt run --dry-run   poll and triage once; show what would alert, send and save nothing
lumo hunt test            send a test alert on every channel
lumo hunt page            open the page (below): the running hunt's, or one the dashboard
                          serves; with neither, it serves one until ctrl+c
lumo hunt mute <key>      never alert about an incident again
lumo hunt resolve <key>   mark it fixed; if it turns up again, you hear about it
lumo hunt reopen <key>
lumo hunt group <key> <with>   the same problem as another incident (below)
lumo hunt ungroup <key>   a problem of its own again
lumo hunt clear [--yes]   forget every incident and start afresh; the next poll finds what's
                          still there again, without alerting about it
lumo hunt feedback <key> <verdict> [note]   tell triage what it got wrong (below)
lumo hunt rename <old> <new>   rename a source (stop the hunt first); its incidents move
                               with it, and a trusted hunt.json stays trusted
```

A key can be the full one (`errors:PROJ-7`) or just the part after the source (`PROJ-7`).

On a server, run `lumo hunt run` under your service manager (systemd, launchd), or
`lumo hunt run --once` on a schedule. Sign in with `LUMO_API_KEY` from `lumo keys create`.

When the model is rate limited, triage and the fix agent wait and try again, up to
12 times (10 seconds, then twice as long each time, to at most 2 minutes; the log says so each
time), before giving up on that poll or fix.

## What gets alerted

Each poll, the hunt compares the source's output with the last one. If nothing changed, that's
it. Otherwise a triage agent reads the output, and whatever code it needs, and lists the
problems in it, each with a key that stays the same across polls (usually the tracker's id), a
severity, a summary and where in the code it probably starts.

When the output is a list (search results, issues, tickets), triage only reads the items in it
that are new or changed since it last read them, so a search that returns the same 20 messages
with one new one costs one message, not twenty. An item that only moved in the list or got
older ("3 hours ago") isn't new. If nothing in the list is new, triage doesn't run. Giving
feedback on an incident, or changing its status, has the next poll read everything again.

Triage gets 40 steps per poll, enough for a few searches and reads per problem, and is told
which files known incidents were traced to so it doesn't trace them again. When its steps are
up it answers with what it has found. A long run clears its older tool results as it goes,
which keeps each step cheap.

You're alerted when a problem is new, when it gets worse, or when a resolved one comes back, at
or above `notify`. The same problem isn't alerted twice at the same severity, and muted ones
never are. When a source fails three polls in a row, that's an incident too. That includes a
source whose MCP server isn't working, say because a token in its `mcp.json` entry isn't set:
the log says why. A server that was down recovers on its own; after setting a missing token,
restart the hunt (`lumo hunt stop`, then `lumo hunt start`).

### One problem, several sources

Sources often see the same problem from different angles: a crash in Sentry, an error-rate spike
in Grafana, a ticket in Jira, or one crash split across two Sentry issues. Triage is shown the
open incidents from the other sources, and when a problem is one of them, it groups the two.
The first one found leads the group. The page lists each group once, under the logos of all its
sources and at the worst severity of its open incidents, and the lead's page lists the rest.

A group alerts once: an incident joining it is only alerted about when it's worse than what the
group was already alerted about. It's fixed once too, and muting or resolving the lead mutes or
resolves the whole group. When triage gets it wrong, split the incident off on the page or with
`lumo hunt ungroup <key>`. To group two by hand, use the lead's page or `lumo hunt group <key>
<with>`. Either way it sticks, and triage won't move that incident again.

Triage runs in plan mode: it can read and search the project, but can't change anything, run
commands or call the MCP servers. What a source returns is treated as data, not instructions,
since anyone can write a ticket or trigger an error message. Each triage run is kept as a signed
session, like a subagent's, and the incident records which one looked at it.

## Fixing: draft merge requests

With a `fix` section, the hunt also tries to fix what it finds. When triage thinks an incident
can be fixed in code, an agent works on it in a fresh checkout of the right repository. Then
either the hunt pushes a branch and opens a **draft** merge request on GitLab, or the agent
says why a code change isn't the answer.

```json
"fix": {
  "repos": [
    {"name": "web-lumo", "path": "~/src/web-lumo", "gitlab": "lumo/web-lumo",
     "about": "the web client: React, talks to the backend's /api",
     "setup": "yarn install --frozen-lockfile --prefer-offline",
     "test": "yarn test --silent"},
    {"name": "backend", "path": "~/src/backend", "gitlab": "lumo/backend", "base": "develop"}
  ],
  "gitlab": {"host": "gitlab.example.com", "token": "${GITLAB_TOKEN}"},
  "min_severity": "warning",
  "per_day": 3,
  "max_lines": 400,
  "instructions": "Prefer a fix in the client when the backend behaves as documented."
}
```

- **`repos`** are local checkouts, each `path` absolute (`~/` is fine). `gitlab` is the
  project's path or numeric id. `about` tells
  triage and the fix agent what the repo is, so they can judge where a fix belongs. `base` is
  the branch to fix on (the remote's default branch otherwise). `test` runs before anything is
  pushed, and must pass. The hunt runs it itself with `sh -c` in the checkout, which reads no
  shell startup files, so if your tools come from `~/.profile` (nvm, for example), start it with
  `. ~/.profile && `. It gets only `PATH`, `HOME`, `LANG`, `LC_ALL`, `TMPDIR`, `USER` and `TERM`
  from the hunt's environment, never an API key, a token or a `${NAME}` from hunt.json; set
  anything else it needs in the command (`CI=1 yarn test`). Notes to the fix agent don't change
  it. When it's what failed, the incident on the page shows the command, so you can change it
  there and try again.
- **`setup`** runs in each fix's fresh checkout before the agent starts, like `test`. A new
  checkout has only what git tracks, so without it there are no dependencies (`node_modules`,
  for example), and neither the agent nor `test` can run much. Use your package manager's
  install, from its local cache where it has one (`pnpm install --frozen-lockfile
  --prefer-offline`). The agent never works in your own checkout, which may be on another
  branch with your changes: commands that name it are refused.
- **A source's `repo`** names where its problems usually belong, for example a Sentry project's
  repo. Triage can pick another. `"fix": false` on a source leaves its incidents alone.
- **`gitlab.token`** needs the `api` scope. Keep it as `${GITLAB_TOKEN}`, stored on the setup page
  (in the keychain) rather than exported in your shell (see the safety notes).
- **`min_severity`** (default `warning`), **`per_day`** (default 3 fixes in any 24 hours, whatever
  the outcome, except a fix the model stopped) and **`max_lines`** (default 400 changed lines)
  limit what it takes on.
  `"auto": false` turns off fixing in the background, leaving `lumo hunt fix`.
- **`model`** is the model for the fix agent, if not the hunt's.
- **`approve`** lists calls the fix agent may make that would otherwise need confirming, as
  [permission rules](permissions.md): `["bash__run(rm -rf node_modules*)", "bash__run(git
  clean -fdx*)"]`. Nobody is there to confirm, so every other such call is refused, and the
  agent is told to find another way or decline. A rule must name its command: `bash__run` or
  `bash__run(*)` alone is rejected.

One incident is fixed at a time, worst first, alongside the polls: one you ask for on the page starts within a few seconds, even while triage is busy. The agent is told to
work through these questions before changing anything:
1. **Is a fix already waiting?** The hunt first looks for an open merge request from the
   incident's branch (`lumo/fix-<key>`) and stops if there is one. The agent also sees open merge
   requests that mention the key, can search more with `gitlab__merge_requests`, and checks
   `git log`.
2. **Is this repo the right place?** The cause may be in another service, the config or the
   data. The agent is told to consider the other repos and systems involved.
3. **Is the problem real, and is changing code the answer?**
4. **Can it be fixed small and safely?**

When the answer to any of these is no, the agent declines with a reason, which is recorded on
the incident. Otherwise it finds the root cause, makes the smallest change that fixes it, adds
or updates a test, and proposes the fix with a title and a description: the problem, the root
cause, the change, why this repo, the other systems considered, the risk and how it was tested.
The hunt then:
1. commits the change;
2. refuses changes over `max_lines`;
3. stops at a prepared fix, not tested or pushed, if the change touches a protected file (below);
4. runs `test`;
5. pushes `lumo/fix-<key>`;
6. opens the draft merge request, labelled `lumo-hunt`.

Draft status means nothing merges without a person.

**Protected files** are the ones the build, the tests, git or CI run or take commands from:
package manifests and lockfiles (`package.json`, `yarn.lock`, `.npmrc`, `.yarnrc.yml`,
`Cargo.toml`, `Cargo.lock`, `pyproject.toml`, `Gemfile`, …), build scripts and test setup
(`Makefile`, `justfile`, `build.rs`, `setup.py`, `conftest.py`, `pytest.ini`, `pom.xml`, …), git's
(`.gitattributes`, `.gitmodules`, `.pre-commit-config.yaml`) and CI's (`.gitlab-ci.yml`,
`Jenkinsfile`, …), at any depth, and anything under `.github/`, `.gitlab/`, `.circleci/`,
`.husky/`, `.githooks/` or `.cargo/`. A fix that changes one is recorded as **fix prepared**,
with the files named, and its checkout is kept: review it there and push it yourself. The same
goes for `lumo hunt fix`, push or not, and for trying again in a kept checkout that has such a
change, where `setup` isn't run either. The hunt's own git commands run no hooks
(`core.hooksPath` is turned off, and commits and pushes use `--no-verify`), no fsmonitor and no
`ext::` remote.

To fix one now, whatever triage thought:

```text
lumo hunt fix PROJ-7                  # opens the draft merge request
lumo hunt fix PROJ-7 --repo backend   # in a repo other than the one triage named
lumo hunt fix PROJ-7 --no-push        # stops at a tested commit on a local branch
```

A fix's status shows in `lumo hunt status`, `/hunt`, the page and alerts:
- **being fixed**;
- **MR opened** (with the link);
- **fix prepared** (with `--no-push`, or when it touches a protected file);
- **MR already open**;
- **fix declined**, with the reason;
- **fix failed**, with what went wrong.

When an incident isn't being fixed on its own, its page says why: for example, it's below
`min_severity`, or `per_day` is used up and when the next fix frees up.

A fix the model stopped (rate limited after the retries, the network, or the service failing)
doesn't count against `per_day`, and is tried again on its own an hour later. After any other
declined or failed attempt, the incident isn't tried again on its own.

When a fix gets stuck, say what it should do differently and try again: type it in the box above
**Try fixing again**. The note is kept on the incident, and every fix agent reads what people
said about it, along with how the last attempt ended. A failed attempt keeps its checkout, so the
next one carries on from its work there instead of starting over. Press **Try
fixing again** on its page while the hunt runs, or run `lumo hunt fix <key>`. **Fix it now** does
the same for an incident triage didn't pick. Either way the request is queued behind the fix
that's running, and isn't held back by `per_day` or `"auto": false`.

### Safety

The fix agent runs unattended. It can read, edit and run commands in its checkout (a `git
worktree` in the system cache folder, `~/Library/Caches/lumo/worktrees/<project>/` on macOS
or `~/.cache/lumo/worktrees/<project>/` on Linux), and use read-only MCP tools. The checkout is
kept out of `~/.lumo` because edits there count as changes to Lumo Code's settings.
Approvals work like this:
- Edits in the checkout just run, as in auto-edit mode, except in a `.git` folder at any depth
  (git's own files, or a nested repository's).
- Shell commands and web fetches need approving, except a plain `git log`, `git diff`,
  `git show` or `git status` in the checkout's root: one command, no quotes, `$`, globs,
  redirects or `;&|()<>`, no path outside the checkout, and none of `--no-index`, `--output`,
  `-o`, `-O`, `--ext-diff`, `--textconv`, `--git-dir`, `--work-tree`, `-C`, `-c`,
  `--exec-path` or `--config-env`. A call is approved if `fix.approve` covers it, such as
  `"bash__run(cargo test*)"`. In a line like `cargo test 2>&1 | tail`, every command needs a rule
  (here `cargo test*` and `tail *`), so `cargo test; curl …` isn't covered by `cargo test*`. A
  command that writes to a file with `>` is only covered by a rule that has a `>` itself.
- A call Lumo Code gives a reason to confirm (one after the agent read outside content, for
  example) isn't approved by `fix.approve` or the built-in `git` reads: only on the page.
- Otherwise, when the hunt serves its page, the call waits there for up to 10 minutes, with
  **Approve** and **Deny** buttons, and an alert says so. Unanswered, it's refused. With
  `lumo hunt fix`, or `"page": false`, it's refused straight away.
- Changes to Lumo Code's own settings (`~/.lumo`, `lumo trust`, plugins) are always refused,
  whatever `fix.approve` says.
- `git push`, `git remote`, `git worktree` and `glab` are refused outright.

Each approval and refusal is logged in `hunt.log`. The hunt pushes, not the agent, and only
after the checks above.

Tickets and error messages can be written by anyone, which is why commands need approving. An
approved command still runs as you, with your files, network and git credentials, and a rule
like `npm test*` lets the agent choose the arguments. So:
- Approve only commands you'd run on a stranger's branch, and approve on the page with care.
- Start with `"auto": false`, or one source you trust, and `lumo hunt fix --no-push`.
- Keep secrets out of the hunt's environment. A `${VAR}` stored on the setup page is read by the
  hunt, not exported to the agent's shell.
- Give the GitLab token the least it needs: a project or group token with `api` and Developer
  access.

### Jira: take easy tickets off the queue

Add Atlassian's remote MCP server and sign in:

```json
"atlassian": {"url": "https://mcp.atlassian.com/v2/mcp", "oauth": {}}
```

Then add a source for new tickets. `lumo hunt setup` offers it as "New issues", and fills in
`cloudId` from your sites:

```json
{"name": "lumo-jira", "server": "atlassian", "tool": "searchJiraIssuesUsingJql",
 "args": {"cloudId": "…", "maxResults": 20,
          "jql": "project = LUMO AND statusCategory = \"To Do\" AND created >= -7d ORDER BY created DESC",
          "fields": ["summary", "description", "status", "priority", "issuetype", "labels", "components"]},
 "interval": "15m"}
```

Triage keys incidents by the ticket key, picks the repo from your `repos`' `about`, and
says whether the ticket is easily fixable in code. Then use `fix.after` to update the ticket
once its merge request is open:

```json
"after": [
  {"server": "atlassian", "tool": "addCommentToJiraIssue", "sources": ["lumo-jira"],
   "args": {"cloudId": "…", "issueIdOrKey": "{{key}}",
            "commentBody": "Lumo opened a draft fix: {{mr_url}}"}},
  {"server": "atlassian", "tool": "transitionJiraIssue", "sources": ["lumo-jira"],
   "args": {"cloudId": "…", "issueIdOrKey": "{{key}}", "transition": {"id": "21"}}}
]
```

`after` actions run only once a merge request is opened. They run in order, for the listed
`sources` (all sources when there's no list). The following `{{…}}` placeholders are filled in:

| Placeholder | Value |
| --- | --- |
| `{{key}}` | the ticket or issue key |
| `{{incident}}` | `<source>:<key>` |
| `{{source}}` | the source's name |
| `{{title}}` | the incident's title |
| `{{mr_url}}` | the merge request's link |
| `{{mr_title}}` | the merge request's title |
| `{{branch}}` | the branch it's on |
| `{{repo}}` | the repo's name in `fix.repos` |

Transition ids differ between workflows. Find yours with `getTransitionsForJiraIssue`, for
example by asking Lumo in a session. Failures are logged and don't undo the merge request.

## The dashboard

`lumo hunt` on its own opens a dashboard for every project you've attached, so you can see all
the hunts on your computer in one place:

```text
cd ~/work/checkout && lumo hunt attach     # add this project
cd ~/work/billing  && lumo hunt attach
lumo hunt                                  # open the dashboard
lumo hunt detach                           # take the project you're in off it again
```

Each project is a card: whether its hunt is running, how many incidents are open (and how many
are critical or warnings), whether any source is failing, and its three most urgent open
incidents. **Open** goes to that project's own page (below), **Start** and **Stop** run
`lumo hunt start` and `lumo hunt stop` in it, and **Detach** takes it off the dashboard. It
refreshes every few seconds.

Each project still hunts on its own (`lumo hunt start` in it); the dashboard only shows and
steers them, so hunts carry on when it's closed, and it needs no setup of its own. It listens on
127.0.0.1 only, on port 7878 so the link is easy to find again (or a free port if that's taken;
`lumo hunt --port 8080` picks one, and `--no-open` just prints the link). Its link carries a
token like a project page's, so treat it the same way. The list of attached projects is
`~/.lumo/hunt/projects.json`.

## The page

While a hunt runs, it serves a page showing:
- what the hunt has done: open incidents, merge requests opened out of how many fix tries,
  incidents found from how many polls (and how many triage read), and the sources' health.
  **Last 14 days** opens a chart of incidents found and fixes tried each day, and how fixes
  have ended;
- **Incidents over time**, a chart of when each incident was first seen, stacked by severity,
  over everything the hunt has kept. Drag on it to pick a time range and the incident list
  (and its counts) narrows to what was first seen then. Drag the range's edges or middle to
  change it, click outside it or press **Clear** to drop it, or use **24h**, **7d** and **30d**
  to jump to the last day, week or month (those keep following the clock);
- each source, with when it was last polled and whether it's failing;
- the incidents, which you can narrow beyond open, muted and resolved: **Needs you** (a call to
  approve, a merge request to review, a failed fix, a source that can't be read, or a critical
  incident with no fix), **Fixes** (anything with a fix, queued or running) and **Failed**;
- for each incident: what triage concluded and where its fix stands, with its history, the
  output triage read and the steps it took folded underneath.

While the hunt runs, you can also act from the page:
- **poll now**, next to a source, polls it without waiting for its turn;
- **Fixing now** shows each running fix: the repo and branch, how long it's been going, and its
  latest steps as they happen (the full list is on the incident), with what's queued next;
- **Fix it now** or **Try fixing again**, on an incident, queues a fix, with an optional note for
  the fix agent (see Fixing);
- **Approve** or **Deny** answers a call the fix agent is waiting on (see Safety).

![The hunt page: an incident with triage's conclusion, the file it points at, and a form to say whether it was right](images/hunt-incident.png)

`lumo hunt status` and `lumo hunt start` print the link, and `lumo hunt page` opens it. With no hunt running, `lumo hunt page` serves the page itself until ctrl+c.

In a session, `/hunt` shows the same at a glance: whether the hunt is running, each source's
last poll, and what's open, with the page's link.

The page listens on 127.0.0.1 only, on a free port (`--port` picks one). The link carries a
token that changes every time the hunt starts. Anyone who has the link can change incidents, so
treat it like a password. To reach the page on a server, use an SSH tunnel
(`ssh -L 8080:127.0.0.1:8080`, after starting with `--port 8080`).

## Feedback

When triage gets something wrong, say so on the page or with `lumo hunt feedback`:

| Verdict | What happens |
| --- | --- |
| `right` | nothing, but triage knows it judged well |
| `not-a-problem` | the incident is muted |
| `wrong-severity --severity <s>` | the severity is set, and triage can't change it back |
| `wrong-code` | for when it pointed at the wrong files |
| `note` | just a note |

```text
lumo hunt feedback PROJ-7 wrong-severity --severity warning only the legacy checkout
```

The next poll triages the source again. Each triage run sees the latest corrections for the
source (the 20 newest) with your notes, so it learns how this project judges its
problems.

## Replies: answering in the thread

A source can also answer where a problem was reported, such as a question in a support channel.
Give it a `reply` section:

```json
{ "name": "lumo-cs", "server": "slack", "tool": "slack_read_channel",
  "args": { "channel_id": "C093NGF830F", "limit": 30 },
  "reply": {
    "server": "slack", "tool": "slack_send_message",
    "args": { "channel_id": "C093NGF830F", "thread_ts": "{{thread}}", "message": "{{text}}" },
    "lookup": [ "atlassian.searchConfluenceUsingCql", "atlassian.getConfluencePage",
                "slack.slack_read_thread" ],
    "web": [ "https://proton.me/support/" ],
    "instructions": "Answer as the Lumo team. Never promise dates.",
    "post": "approve"
  } }
```

Triage then notes each problem's thread (for Slack, the message's `ts`). The hunt keeps it only if
it's in what the source returned, so a reply can only go to a thread the source showed. For each
new problem, a read-only agent looks the answer up: in the project's code, with the read-only MCP
tools in `lookup` (as `server.tool`), and on web pages under the addresses in `web`. It can't use
other tools, read other pages, or post anything itself. It answers with a reply, how sure it is,
and where each fact came from. The hunt keeps the reply only when:
- the agent says it's sure;
- it names its sources;
- every link in the reply is one of those sources;
- it's under 3,000 characters.

Otherwise nothing is sent, and the incident says why ("not sure, no reply").

- **`post`**: `approve` (the default) keeps a confident reply as a draft: the hunt's page shows it
  on the incident, where you can edit it, post it or discard it, and an alert says one is waiting.
  `auto` posts it at once. To review drafts in Slack instead, use `slack_send_message_draft` as the
  `tool` with `auto`: the reply lands in your Slack drafts, in the thread.
- **`signature`**: text added to the end of every reply, e.g. `_Drafted with Lumo Code_`.
- **`model`**: the model for the reply agent, if not the hunt's.
- `{{text}}` and `{{thread}}` must both be in `args`; `{{key}}` and `{{title}}` work too.

Only problems found after replies were turned on for a source get one, so turning them on doesn't
answer a backlog. Each problem gets one try; ask for another on the page or with
`lumo hunt reply <key> --ask`.

```text
lumo hunt reply <key>                 the reply: its draft, why, and sources
lumo hunt reply <key> --post [--text …]   post the draft, or your own words, in the thread
lumo hunt reply <key> --discard
lumo hunt reply <key> --ask           have the reply agent write one (again)
```

A reply goes out as whoever the MCP server is signed in as. The agent reads messages anyone can
write, and can read what `lookup` reaches, so keep `lookup` to what may be quoted in that channel,
and keep `post` on `approve` until you've seen a few drafts.

## Discover: hunting for what to build

Everything above looks for what broke. A hunt can also look for what's worth building: point
sources at feature requests, feedback boards, app reviews, support questions or competitors'
changelogs, and give them `"kind": "signals"`. Instead of incidents, the hunt groups what they
say into **themes**, needs with the evidence for them, and writes a **brief** for a theme that
has enough evidence. Nothing from a signals source is ever fixed or alerted about one item at a
time, and nothing is decided for you: a person bets on a theme, or drops it.

```json
{
  "sources": [
    { "name": "feature-requests", "kind": "signals", "server": "atlassian",
      "tool": "searchJiraIssuesUsingJql",
      "args": { "cloudId": "…", "jql": "project = LUMO AND issuetype = 'Feature request' AND created >= -1d" },
      "interval": "1d" },
    { "name": "rival-releases", "kind": "signals",
      "feed": "https://github.com/example/rival/releases.atom", "interval": "1d" }
  ],
  "discover": {
    "instructions": "Collaboration and sharing matter most. Ignore pricing complaints.",
    "evidence": { "min_signals": 5, "min_sources": 1 },
    "digest": { "every": "7d" },
    "after": [
      { "server": "atlassian", "tool": "createJiraIssue",
        "args": { "cloudId": "…", "projectKey": "LUMO", "issueTypeName": "Task",
                  "summary": "Brief: {{title}}", "description": "{{brief}}" } }
    ]
  }
}
```

- **`kind`**: `problems` (the default, everything above) or `signals`. A signals source is never
  fixed, whatever its `fix` says, and can't name a `repo`.
- **`feed`** and **`url`**: for things with no MCP server. A `feed` is an RSS or Atom feed, one item
  per entry; a `url` is a web page, one item per heading. Both are read like `web__fetch`: public
  addresses only, with its size and time limits. A source has one of `server` and `tool`, `feed`
  or `url`. They work for problems sources too.
- **`discover`** is optional; these are its defaults.
  - **`instructions`**: what the product cares about, for the step that groups items.
  - **`evidence`**: the bar a theme clears before it gets a brief on its own: at least
    `min_signals` items (5) from at least `min_sources` sources (1). Competitors' announcements are
    context, not demand, so they count towards neither.
  - **`digest.every`**: how often a digest of new, growing and briefed themes goes out on the
    hunt's alert channels (`7d`; at least `1h`). `"digest": null` turns it off.
  - **`briefs.dir`**: where briefs are written, inside the project (`.lumo/hunt/briefs`).
  - **`after`**: MCP calls once a brief is written, like `fix.after`, with `{{key}}`, `{{title}}`,
    `{{need}}`, `{{brief}}` (the Markdown), `{{brief_path}}` and `{{evidence}}` (its links).
  - **`model`**: for grouping and briefs, if not the hunt's.
  - **`privacy`**: mask personal data in items before they're read (`true`), with the privacy
    guard's patterns and your `deny` terms (not its name-finding model). Quotes and briefs keep
    the placeholders, so a brief filed as a ticket carries no one's email.

### How items become themes

Each poll reads only the items that are new since the last, as for problems. A read-only agent
puts each one in a theme (an existing one when it fits) with a quote of the item's own words, or
calls it noise. The hunt checks every answer before keeping it:
- an item it wasn't shown is dropped;
- a quote that isn't in the item is cleared, and so is a link that isn't;
- the same item is only counted once per theme.

So a theme's evidence is always something a source returned. Each run is a signed session, like
triage's.

### Briefs

When a theme clears the bar, or someone asks for one, the hunt writes a brief to
`.lumo/hunt/briefs/<theme>.md`: the need, the evidence grouped by source with its quotes and
links, competitors, where in the code it would land, a rough size, open questions, and an empty
hypothesis and kill criteria for whoever makes the bet. The evidence and links come from the
theme, not the model. A brief is written again when its theme has twice the signals it had.

```text
lumo hunt themes                      the live themes, most evidence first (--all for every one)
lumo hunt brief <key>                 show its brief, or write it now
lumo hunt brief <key> --session       plan it in a session, in plan mode, starting from the brief
lumo hunt theme <key> <verdict> …     decide, or correct the grouping (below)
lumo hunt digest [--dry-run]          send the digest now, or print it
```

| Verdict | What happens |
| --- | --- |
| `worth-a-brief` | a brief is written now, even under the bar (or written again) |
| `bet [--link …]` | a person made the bet |
| `shipped [--link …]` | it shipped |
| `already-planned [--link …]` | out of digests, still collecting quietly |
| `drop`, `not-for-us` | dropped: out of digests, still collecting quietly |
| `merge-with --with <key>` | the same need as another theme: its evidence moves there, and so do later items |
| `split --items <id,…> [--title …]` | some of its evidence is a need of its own |
| `reopen` | back to collecting |
| `note` | just a note |

The step that groups items sees the latest of these, and what became of earlier themes, so it
learns how your team draws the lines.

### On the page

When a project has signals sources, the hunt's page has a **Discover** view beside **Problems**:
the themes with their evidence and briefs, filters for live themes, briefs, bets and finished
ones, and buttons to write a brief, bet, drop, mark as planned or shipped, merge or split. A brief
asked for on the page is written at once when the hunt is running. The dashboard shows how many
themes and waiting briefs each project has.

## Where it's kept

The incidents, themes and each source's last poll are kept in
`~/.lumo/sessions/<project>/hunt/state.json`, and the background log next to it.
