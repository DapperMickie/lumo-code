Feature: The search overlay
  One full-screen overlay drawn over the conversation, like review and the transcript pager, so
  nothing lands in the scrollback. Deliberately not a plugin side pane: panes are hidden in
  --inline, so search would silently vanish in half the runs.

  Rule: Opening and closing

    A query given to /search is answered as the overlay opens: nothing should stand between asking
    and seeing. Esc leaves without sending, whatever was annotated.

    Scenario: /search opens the overlay with the query typed
      Given the prompt is empty
      When "/search anchor" is run
      Then the overlay is open
      And the query is "anchor"

    Scenario: a query passed to /search is answered before any key is pressed
      Given "/search anchor" is run
      Then the overlay is open
      And the query is "anchor"
      And the selected file's contents are shown
      And the picker is on "src/app.rs"
      When down is pressed
      Then the cursor moved
      But the picker did not move

    @pending
    Scenario: search works the same inline and full screen
      Given Lumo runs with --inline
      When "/search anchor" is run
      Then results are shown
      And nothing is drawn into the scrollback as an overlay

    Scenario: esc closes without sending
      Given the overlay is open
      And a result carries an annotation
      When Esc is pressed
      Then the overlay closes
      And nothing is sent to the agent

  Rule: Writing the query is a mode of its own

    Not a state the result keys happen to be paused in. Every keystroke is text there, including the
    ones that act while reading, so a query can hold any word; and the footer says which mode is live,
    so the user does not find out by losing a view or a note. The results wait for Enter, and Esc puts
    back the query they came from.

    `/` opens the editor. `ctrl+f` is an alias, borrowed from browsers and Windows apps, and is not
    advertised: some terminals swallow it as forward-char. Backspace while reading starts editing from
    the end of the query: one character goes and the editor takes over with the rest. Discarding the
    whole query on the first press reads as the view resetting, and erasing while still reading would
    change the query with nothing saying it is being written.

    Scenario: typing edits the query rather than moving anything
      Given the overlay is open with an empty query
      When "appl" is typed
      Then the query is "appl"
      And nothing has been searched yet

    Scenario: a single-key action becomes an ordinary letter while the query is being written
      Given the overlay lists results for "app"
      And the query is cleared and being edited
      When "quit" is typed
      Then the query is "quit"
      And the overlay is still open

    Scenario: the mode says which keys are live
      Given the overlay lists results for "app"
      Then the keys offered are for reading results
      When the query editor is opened
      Then the keys offered are for writing the query

    Scenario: escape leaves the query unwritten and the results where they were
      Given the overlay lists results for "app"
      And the query is cleared and being edited
      When "anchor" is typed
      And escape is pressed
      Then the query is "app"
      And the results are what they were

    Scenario: enter runs what was written and returns to reading
      Given the overlay lists results for "app"
      And the query is cleared and being edited
      When "anchor" is typed
      And enter is pressed
      Then the query is "anchor"
      And the results are for "anchor"

    Scenario: backspace erases one character and opens the editor
      Given the overlay lists results for "src/a"
      When backspace is pressed
      Then the query is "src/"
      And the overlay is writing a query
      And the results are what they were

    Scenario: escape after backspace puts the query back
      Given the overlay lists results for "app"
      When backspace is pressed
      And escape is pressed
      Then the query is "app"
      And the overlay is reading results

    Scenario: ctrl+f opens the query the slash opens
      Given the overlay lists results for "app"
      When ctrl+f is pressed
      Then the overlay is writing a query
      And the query is "app"

    Scenario: ctrl+f while writing a note stays in the note
      Given the overlay lists results for "app"
      And a note is being written
      When ctrl+f is pressed
      Then the note is still being written
      But the overlay is reading results

  Rule: Enter belongs to the list

    Enter annotates the line under the cursor, as it does in review. It never opens the editor: a key
    that means "commit this" in one view must not mean "start over" in another that looks much the
    same.

    Scenario: enter annotates the line under the cursor
      Given the overlay lists results for "app"
      And the cursor is on a line
      When enter is pressed
      Then the overlay is reading results
      And it is asking for a note
