Feature: Search annotations behave exactly like review comments
  Behaviour spec for search and the annotated references it produces. Scenarios not built yet are
  tagged @pending: they fail naming what is missing, and spedri fails the build if one starts passing.

  The load-bearing rule, and the reason this file exists: annotating a search result feels identical
  to commenting on a diff line. Same keys, same discard rules, same send path, same shape of message
  to the agent — a user who learned one needs to learn nothing for the other. That alignment is the
  requirement; sharing structs or methods to get there is an implementation choice this spec does not
  make. What it does insist on is that the two never drift apart in behaviour: if search gains a rule
  review lacks, review adopts it in the same change.

  review.rs today: `c` opens an input line, `Enter` commits one comment, empty text is discarded,
  `q` then `y` sends everything accumulated as one message through App::submit_text. Search matches
  that exactly, including stage-vs-send: search sends, it does not draft into the editor.

  Rule: Keys

    A search result with no annotation.

    Scenario: c annotates the selected result
      Given a search result is selected
      When c is pressed
      Then an annotation input is open for that result

    Scenario: Enter commits the annotation and keeps the overlay open
      Given an annotation input holding "why this matters"
      When Enter is pressed
      Then the result carries 1 annotation
      And the overlay stays open
      And nothing is sent to the agent

    Scenario: empty text never becomes an annotation
      Given an annotation input holding ""
      When Enter is pressed
      Then the result carries 0 annotations

    Scenario: an annotation edited down to nothing is deleted
      Given an annotation "first draft" being edited to ""
      When Enter is pressed
      Then the result carries 0 annotations

    Scenario: Enter on an unannotated result navigates and never sends
      Given a search result is selected
      And the result carries no annotation
      When Enter is pressed
      Then the result is opened
      And nothing is sent to the agent

    Scenario: q then y sends every annotation as one message
      Given 3 results each carrying 1 annotation
      When q is pressed
      And y is pressed
      Then one message is submitted to the agent
      And that message carries 3 annotations

    Scenario: q with nothing pending closes without asking
      Given a search result is selected
      And the result carries 0 annotations
      When q is pressed
      Then the overlay closes
      And no confirmation is shown
      And nothing is sent to the agent

    Scenario: n at the confirmation discards
      Given 2 results each carrying 1 annotation
      When q is pressed
      And n is pressed
      Then the overlay closes
      And nothing is sent to the agent

    Scenario: the pending count is shown
      Given 2 results each carrying 1 annotation
      Then the overlay says "2 annotations"

  Rule: The message the agent sees

    The agent receives prose, not a marker token. One preamble naming where the annotations came
    from, then one block per annotation grouped by resource: a locator line, the snippet fenced,
    the note quoted with "> ". feedback() in review.rs is generalised rather than duplicated, so
    both producers share the block shape.

    Scenario: an annotated file is cited by path and lines
      Given an annotation on "src/app.rs" at line 1936 with note "reuse this"
      When the annotations are rendered
      Then the message contains "src/app.rs:1936"
      And the message contains a fenced block holding the snippet
      And the message contains a line "> reuse this"

    @pending
    Scenario: annotations on one resource are grouped
      Given 2 annotations on "src/app.rs"
      And 1 annotation on "src/pager.rs"
      When the annotations are rendered
      Then the two "src/app.rs" blocks come before the "src/pager.rs" block
      And "src/app.rs" is named once as a group heading

    @pending
    Scenario: a review comment and a search annotation render identically
      Given a review comment on "src/app.rs" at line 12 with note "same note"
      And a search annotation on "src/app.rs" at line 12 with note "same note"
      When both are rendered
      Then their blocks are equal

  Rule: Anchors outlive the moment they were taken

    Line numbers drift between searching and sending, and review has the same exposure. The content
    hash is the trust anchor: it says what the human actually looked at, whatever the file does
    afterwards.

    @pending
    Scenario: every annotation carries the hash of what was seen
      Given an annotation on any resource
      When the annotations are rendered
      Then that annotation carries the SHA-256 of the content its snippet came from

    @pending
    Scenario: an unchanged file keeps its lines
      Given an annotation on "src/app.rs" at lines 10 to 12
      And "src/app.rs" is unchanged since
      When the annotations are rendered
      Then the block says "src/app.rs:10-12"

    @pending
    Scenario: a moved snippet is re-pointed
      Given an annotation on "src/app.rs" at lines 10 to 12
      And "src/app.rs" gained 5 lines above the snippet
      When the annotations are rendered
      Then the block says "src/app.rs:15-17"
      And the note is unchanged

    @pending
    Scenario: a vanished snippet is admitted, never mispointed
      Given an annotation on "src/app.rs" at lines 10 to 12
      And the snippet is gone from "src/app.rs"
      When the annotations are rendered
      Then the block holds the snippet
      And the block says the location no longer resolves
      But the block does not claim a line range

    @pending
    Scenario: review comments gain the same treatment
      Given a review comment whose anchored line moved
      When the annotations are rendered
      Then the comment is re-pointed the same way
