# Use fewer tokens: short replies and shorter command output

Every message the agent sends and reads uses tokens. They count toward your Lumo limits, and
fill up the model's memory for the session (see [Long sessions and compaction](compaction.md)).
Lumo Code saves tokens in two ways, both on by default and both done on your computer. Nothing
extra is sent anywhere.

## Short replies

Lumo Code asks the model to keep its replies short: no introductions, no repeating your
question, and no offers of more help at the end. When it finishes a task, it says what changed
and what you need to do, in a few lines. Code, commands, file paths, numbers and error messages
are always given in full.

To get fuller explanations:

- In a session, type `/terse off`. Type `/terse on` to go back to short replies, or `/terse` to
  switch between the two.
- For every session, start Lumo Code with `lumo --full-replies`, or set `LUMO_FULL_REPLIES=1`.

You can also just ask for more detail, for example "explain that in more depth". The model
explains at length when you ask, or when there's a risk you should know about.

## Shorter command output

Builds, tests and installs often print hundreds of lines that say the same thing, such as
`Compiling …`, `Downloading …`, passing tests, or the same log line with a different time.
Before the model reads a command's output, Lumo Code:

- collapses runs of lines like these into the first and last, with a note of how many were left
  out;
- removes colour codes, and progress bars that redraw themselves;
- keeps every line that mentions an error, failure, warning or panic, whatever the run around
  it.

Output shorter than 30 lines is left as it is.

You still see the full output in the session: only what the model reads is shortened. And the
model can read the full output when it needs to. It's told the output was shortened, and can
look up the whole of it, or search it, with the `bash__output` tool. (The last 20 outputs are
kept, until you quit.)

## See what you've saved

Type `/usage`. The **saved** row shows about how many tokens were left out of command output
this session. Each request the model makes includes the conversation so far, so every later
request saves those tokens again. The **replies** row shows whether short replies are on.
