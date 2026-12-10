# Sessions: resuming, branching and saving to your Lumo account

Every time you run `lumo`, it starts a session: your messages, the agent's replies, and every
file it read or changed and command it ran. Sessions are kept on your computer, and saved to
your Lumo account so you can read them in the Lumo apps.

## Continue where you left off

| Command | What it does |
|---|---|
| `lumo -c` | continue the latest session in this project |
| `lumo -r` | pick a session to resume from a list |
| `lumo -r 0f1e` | resume the session whose id starts with `0f1e` |
| `lumo -r waveform` | resume the session you named "waveform fix" (the whole name, or its start) |
| `lumo sessions` | list this project's sessions, with their branches |

Inside Lumo Code, `/sessions` lists them and `/tree` shows how they branch.

## Name a session

`/rename waveform fix` names the session you're in, or start one named with
`lumo -n "waveform fix"`. The name shows on the line above where you type, in your terminal tab's
title, and in every session list, and a branch of the session keeps it. `/rename` alone shows the name, and
`/rename -` removes it. A session without a name is listed by your first message.

## Talk to your other sessions

When you run Lumo Code in several terminals on the same computer, the sessions can message each
other. Ask in plain words, and the agent sends the message itself:

```text
Tell the session in the api folder that the schema migration is done
Ask lumo-web whether its tests pass, and tell me when it's finished
```

A session goes by its name (`/rename`), or else by its folder's, with the start of its id when two
have the same name: `api [0f1e2d]`. `/peers` lists the sessions that are running.

A message arrives as `✉ from api [0f1e2d]`, joins the current turn or starts one, and the
agent can answer it. It comes from the other session, not from you: it can't approve anything,
and the receiving session asks you for anything it needs as usual. In yolo mode, where nothing
would ask you, messages wait for you instead; `/peers drop` drops them.

A message says whether its session had [read something from outside](permissions.md#after-the-agent-reads-something-from-outside)
(a web page, an MCP result). If it had, the receiving session counts as having read it too, from
then on and after resuming, so it asks before commands, URLs and file changes. A session that has
read such content asks you before it sends a message.

To choose for the session you're in:

| Command | Messages from other sessions |
|---|---|
| `/peers auto` | go to the agent, but wait for you in yolo mode (the default) |
| `/peers accept` | go to the agent in every mode, and the waiting ones go now |
| `/peers hold` | wait for you in every mode |
| `/peers refuse` | aren't taken; other sessions are told when they try |

Messages go straight
from one session to the other on your computer, never through a server, and only your user can
send them. Not on Windows yet.

## Try something else from an earlier point

- `/fork` continues this conversation in a new session, leaving the current one as it is.
- `/rewind` goes back to before your last message, so you can reword it. `/rewind 3` goes back
  three messages. The message is put back in the editor.
- `lumo -r <id> --fork-session` branches an earlier session instead of adding to it.

Branching only changes the conversation. Files the agent changed after that point stay as they
are; use git, or [review](verify-and-review.md), to undo them.

## Saved to your Lumo account

When you're signed in, each project gets a **project** in Lumo, named after its folder, and each
session becomes a **conversation** in it, titled with the session's name if you gave it one
before your first message was sent, or else with your first message. Renaming later only
changes the name in Lumo Code for now. Open Lumo on the web
or your phone to read them, including the agent's tool calls and results.

- Nothing is saved until you send your first message to the model.
- Each message you send is saved when the model starts working on it.
- Each reply is saved, with its tool calls and results, when the turn ends. (Lumo messages
  can't be changed once saved, so a reply is saved whole rather than as it streams.)
- Everything is encrypted on your computer with your project's key before it's sent, so Proton
  can't read it. See [Privacy and encryption](privacy.md).
- Tool output longer than 8 KB is shortened in the saved copy. The copy on your computer keeps
  all of it.

The first time a session is saved, Lumo Code says so: "Saving to your Lumo account (…) in the
project “my-project”, zero-access encrypted."

### Keeping a session off your account

- `lumo --no-sync` keeps that session on this computer only.
- Setting `LUMO_NO_SYNC=1` does the same for every session.
- Sessions run with an API key (`LUMO_API_KEY`) are never saved to the account.

### If saving fails

If you're offline, or Lumo can't be reached, Lumo Code shows a note and tries again as the
session goes on. Nothing is lost or saved twice. To catch up on everything in a project later,
run `lumo sync` there.

## Where sessions are kept

On your computer, in `~/.lumo/sessions/<project>/`, one file per session. These files are plain
text; anyone who can read your home folder can read them.
