# Long sessions and compaction

A model can only take in so much text at once: its **context window**. The status line shows
how much of it the conversation is using, for example `41k/128k ctx`, and turns amber from 80 %.

## What Lumo Code does when it fills up

When the conversation reaches 85 % of the window, Lumo Code makes room before the next request:

1. First it clears the output of older tool calls (keeping the three most recent). File
   contents and command output are usually most of the space, and the agent can read them
   again if it needs to.
2. If that isn't enough, it has the model write a summary of the older part of the
   conversation: what you asked for, what's been done, what's left, and the details that matter.
   The summary replaces the older messages, and the most recent part is kept word for word.

You'll see a line like **✻ Compacted · summarised 42 earlier messages · ~118k → ~31k tokens ·
the context was nearly full**. Press **ctrl+o** to open the transcript, where the summary sits at that point.

If a request is rejected because it's too long, Lumo Code compacts and tries once more.

## Change when it happens

85 % suits Lumo's own models. A model from another provider may get worse well before its window
is full, or have a window the provider doesn't report (Lumo then assumes 128k). Say what you
want:

```sh
lumo --compact-at 100k          # at 100k tokens
lumo --compact-at 60%           # at 60 % of the window
lumo --context-window 32k       # the model's window, if it isn't reported
```

The same can be set with `LUMO_COMPACT_AT` and `LUMO_CONTEXT_WINDOW`. A provider in
`providers.json` can carry its own `context_window`, so you don't have to repeat it; the flag
wins over it.

## Compact when you choose

Type `/compact` to compact now, for example before starting on something new. You can say what
to keep:

```text
/compact keep the failing test names and the plan for the parser
```

## Good to know

- Compaction is recorded in the session, so resuming it later gives the model the same summary.
- The full history stays in the session file on your computer, and in your Lumo account. The
  agent can read it back with `sessions__read` when it needs something the summary left out.
- Starting a new session for a new task is often better than compacting a long one.
