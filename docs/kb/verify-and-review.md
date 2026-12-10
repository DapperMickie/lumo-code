# Review and verify what the agent did

## Review the changes

Press **ctrl+r** (or type `/review`) to see everything the session changed, compared with how
the files were before it started:

- a list of changed files;
- unified or side-by-side diffs;
- comments on particular lines, which go back to the agent as one message when you close the
  review.

![The review: changed files on the left, the diff on the right](images/review.png)

Move with **j** and **k**, jump between changes with **n** and **p**, and switch files with
**tab**. **s** switches to side by side, **f** shows the whole file, **v** marks a file as
viewed, **c** comments on the line, and **R** reverts a change. Press **q** when you're done.

This covers the agent's changes, not ones you made yourself in the meantime.

## Verify a session

Every session is a **signed record**: each entry is linked to the one before by a hash, and the
record is signed with a key kept on your computer (`~/.lumo/keys/device.ed25519`). If anything
in the file is changed afterwards, the chain breaks.

Run `lumo verify` in the project to check the latest session, or `lumo verify <id>` for
another. Inside Lumo Code, use `/verify`. It checks:

- that no entry has been changed, removed or reordered;
- the signatures;
- for a branched session, that it matches the session it branched from;
- the records of any subagents the agent sent to research the code, which are signed and linked
  from the session;
- whether each file the agent wrote is still as it left it, or has changed since.

`lumo verify --json` prints the result for scripts.

`/trace` shows where the current session's file is.

## Good to know

- A session whose record is broken can't be resumed.
- Today the signing key belongs to this computer. Signing with a key linked to your Proton
  account, so others can check a session is yours, is planned.
