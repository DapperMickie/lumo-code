Feature: The review overlay
  Behaviour spec for reviewing what a session changed: one diff per file, a file list beside it,
  and comments that go back to the agent as one message.

  Rule: Jumping between changes

    `n` and `p` walk what the user came to look at: changes here, matches in search, which behaves the
    same way. `N` answers like `p`.

    A stop is a run of changed lines, and the jump lands on its first one. Not the hunk header: hunks
    are cut by how much context is shown, so with the whole file on screen a file is one hunk and a
    jump between hunks would leave every change in it unreachable. Not context either: a cursor two
    lines above the change looks almost right and is not where a comment should go. The review opens
    on a hunk header, so the first `n` reaches the change below it. From partway down a change, `p`
    goes back to its start, as vim's `[c` does; going further would leave the start of the change
    being read out of reach.

    The layout does not move the stops: side by side lands on the same change as unified, including a
    line that was only added and has nothing on its left. A comment is drawn as a row under its line,
    and neither splits the change it sits in nor starts a stop of its own.

    Running out of changes in one file moves on to the next, because stopping at the end of a file
    only sends the user to Tab. The list is a ring: a key that silently stops at the last change
    reads as broken. A file whose change cannot be shown as lines, such as a binary, is still a
    stop, on its first row: it is listed for review, and a key that skipped it would hide what Tab
    shows. Only an empty review has nowhere to go, and the overlay says so. A jump moves the selection
    only when the change is in another file, and scrolls only when the change is out of view.

    Scenario: n walks the changes in the open file
      Given a review of "src/app.rs" changed on lines 10 and 80
      And the cursor is on the change at line 10 of "src/app.rs"
      When n is pressed
      Then the cursor is on the change at line 80
      And the review is on "src/app.rs"

    Scenario: p walks them back
      Given a review of "src/app.rs" changed on lines 10 and 80
      And the cursor is on the change at line 80 of "src/app.rs"
      When p is pressed
      Then the cursor is on the change at line 10
      And the review is on "src/app.rs"

    Scenario: N walks back like p
      Given a review of "src/app.rs" changed on lines 10 and 80
      And the cursor is on the change at line 80 of "src/app.rs"
      When N is pressed
      Then the cursor is on the change at line 10

    Scenario: p from partway through a change goes back to its start
      Given a review of "src/app.rs" changed on lines 5, 10, 11 and 12
      And the cursor is on the change at line 12 of "src/app.rs"
      When p is pressed
      Then the cursor is on the change at line 10

    Scenario: the first n reaches the first change
      Given a review of "src/app.rs" changed on lines 40 and 80
      When n is pressed
      Then the cursor is on the change at line 40

    Scenario: the jump crosses into the next file when this one runs out
      Given a review of "src/app.rs" changed on lines 10 and 80
      And "src/lib.rs" changed on line 5
      And the cursor is on the change at line 80 of "src/app.rs"
      When n is pressed
      Then the review is on "src/lib.rs"
      And the cursor is on the change at line 5

    Scenario: the jump crosses back into the previous file
      Given a review of "src/app.rs" changed on lines 10 and 80
      And "src/lib.rs" changed on line 5
      And the cursor is on the change at line 5 of "src/lib.rs"
      When p is pressed
      Then the review is on "src/app.rs"
      And the cursor is on the change at line 80

    Scenario: the jump wraps rather than stopping
      Given a review of "src/app.rs" changed on lines 10 and 80
      And "src/lib.rs" changed on line 5
      And the cursor is on the change at line 5 of "src/lib.rs"
      When n is pressed
      Then the review is on "src/app.rs"
      And the cursor is on the change at line 10

    Scenario: showing the whole file does not merge the changes into one stop
      Given a review of "src/app.rs" changed on lines 10 and 80
      And "src/lib.rs" changed on line 5
      And the review shows whole files
      And the cursor is on the change at line 10 of "src/app.rs"
      When n is pressed
      Then the review is on "src/app.rs"
      And the cursor is on the change at line 80

    Scenario: side by side stops on the same changes
      Given a review of "src/app.rs" changed on lines 10 and 80
      And the review is side by side
      And the cursor is on the change at line 10 of "src/app.rs"
      When n is pressed
      Then the cursor is on the change at line 80

    Scenario: side by side stops on lines that were only added
      Given a review of "src/app.rs" with a line added after lines 10 and 80
      And the review is side by side
      And the cursor is on the change at line 11 of "src/app.rs"
      When n is pressed
      Then the cursor is on the change at line 82

    Scenario: a comment inside a change does not split it
      Given a review of "src/app.rs" changed on lines 10, 11, 12 and 80
      And "src/app.rs" has a comment on the change at line 10
      And the cursor is on the change at line 10 of "src/app.rs"
      When n is pressed
      Then the cursor is on the change at line 80

    Scenario: a binary file is a stop on its first row
      Given a review of "src/app.rs" changed on lines 10 and 80
      And "logo.png" changed as a binary
      And "src/lib.rs" changed on line 5
      And the cursor is on the change at line 5 of "src/lib.rs"
      When p is pressed
      Then the review is on "logo.png"
      And the cursor is on the first row

    Scenario: a jumped-to change is on screen, however far it was
      Given a review of "src/app.rs" changed on lines 10 and 1936
      And the cursor is on the change at line 10 of "src/app.rs"
      When n is pressed
      Then the line the cursor is on is on screen

    Scenario: jumping to a change already in view does not scroll
      Given a review of "src/app.rs" changed on lines 10 and 13
      And the cursor is on the change at line 13 of "src/app.rs"
      When p is pressed
      Then the cursor is on the change at line 10
      And the pane did not scroll

    Scenario: with nothing to review there is nothing to jump to
      Given a review with nothing in it
      When n is pressed
      Then the review says no change to jump to
