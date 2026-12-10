Feature: The preview
  The pane beside the list shows the selected result, so the reason a file is listed is what the user
  reads, not just its name.

  Rule: The preview is the answer in context

    The selected result is previewed at once: a list of names on its own says only that something
    matched, which is not enough to decide where to look. A content hit opens at the line that
    answered, with two lines either side, and the pane title says how much it leaves out, so a window
    is not mistaken for the file. A file whose text cannot be shown says so rather than showing
    nothing, and can still be annotated. A query the scope cannot answer is reported where the results
    would be.

    Scenario: the selected result is previewed without another key
      Given the overlay lists results for "anchor"
      Then the selected file's contents are shown
      And no key was needed to open it

    Scenario: moving the picker previews the file it lands on
      Given the overlay lists results for "anchor"
      When the picker moves to the next result
      Then that file's contents are shown

    Scenario: a content hit is previewed at the line that answered
      Given the overlay lists results for "anchor"
      And the selected file is "src/app.rs" whose match is on line 120
      Then line 120 is among the lines shown
      And the lines either side are shown

    Scenario: the preview is the answer in context, not the file
      Given the overlay lists results for "anchor"
      And the picker is on "src/app.rs"
      Then the line that answered is on screen
      And two lines either side are on screen
      And the pane says how many lines are missing

    Scenario: the preview shows a window around one hit
      Given the overlay lists results for "anchor"
      And the picker is on "src/app.rs"
      Then the rest of the file is not shown

    Scenario: a file whose text cannot be shown says so rather than showing nothing
      Given the overlay lists results for "logo"
      Then the preview says "display is not implemented yet"
      And the file can still be annotated

    Scenario: a query the scope cannot answer is reported where results would be
      Given the overlay lists results for "one two"
      Then the reason is shown instead of an empty list

  Rule: Showing the whole file

    Sometimes the answer is in the lines between the matches, and leaving the overlay to read them
    loses the place. `f` shows the whole file, as it does in review, and pressed again goes back to the
    matches in context.

    It is a setting of the overlay, not of one result: Tab keeps it, because someone who asked to read
    whole files wants the next one whole too, and a result still opens on its first match rather than
    at line 1. The cursor stays on the line it was on, so the key changes what surrounds the line being
    read and never which line that is; going back to the windows from a line they leave out moves to
    the nearest line still shown. The matches stay the stops for `n` and `p`: showing more context must
    not turn a jump into a step down one line.

    Scenario: f shows the lines between the matches
      Given the overlay lists results for "anchor"
      And "src/app.rs" has matches on lines 120 and 1936
      When f is pressed
      Then the pane shows line 1000
      And the pane says no lines are left out

    Scenario: f again goes back to the matches in context
      Given the overlay lists results for "anchor"
      And "src/app.rs" has matches on lines 120 and 1936
      And the whole file is shown
      When f is pressed
      Then the pane does not show line 1000
      And the pane shows line 1936

    Scenario: the cursor stays on the line it was on
      Given the overlay lists results for "anchor"
      And "src/app.rs" has matches on lines 120 and 1936
      And the cursor is on the match at line 1936
      When f is pressed
      Then the cursor is on line 1936
      And the line the cursor is on is on screen

    Scenario: going back from a line the windows leave out lands on the nearest one shown
      Given the overlay lists results for "anchor"
      And "src/app.rs" has matches on lines 120 and 1936
      And the whole file is shown
      And the cursor is on context line 130
      When f is pressed
      Then the cursor is on line 122

    Scenario: Tab keeps the whole file
      Given the overlay lists results for "anchor"
      And the results are listed in the order "src/anchor.rs", "src/app.rs", "src/more_anchor.rs"
      And "src/app.rs" has matches on lines 120 and 1936
      And the selected file is "src/anchor.rs"
      And the whole file is shown
      When Tab is pressed
      Then the selection is "src/app.rs"
      And the pane shows line 1000
      And the cursor is on line 118

    Scenario: the jump still counts matches with the whole file shown
      Given the overlay lists results for "anchor"
      And "src/app.rs" has matches on lines 120 and 1936
      And the cursor is on the match at line 120
      And the whole file is shown
      When n is pressed
      Then the cursor is on line 1936

    Scenario: the whole-file key is offered where the other keys are
      Given the overlay lists results for "anchor"
      Then the keys offered include "f"

  Rule: Marking what answered

    The preview marks the words that answered, through the same matcher that produced the result, so
    the list and the pane cannot disagree about why a file is there. A term scoped to a field the
    previewed text is not leaves it unmarked: `file:x` over a line of code has no business colouring
    it. `content:` is a field of its own, not a spelling of the plain term: it asks about a file's text,
    so it is answered by lines and never by a name, and it marks contents while leaving the path dark.

    A word is a run of letters, digits and underscores, as an identifier is. `select_file` is one word,
    found and marked whole; split at the underscore, no word would ever hold it, and code search could
    not find most of the names people type. A whole-word term such as `content=select` does not reach
    inside it, as `grep -w` would not.

    Scenario: a plain term marks the word that answered and nothing around it
      Given the overlay lists results for "anchor"
      And the picker is on "src/app.rs"
      Then the answer is marked
      But the words around it are not

    Scenario: a term naming a file leaves the previewed code unmarked
      Given the overlay lists results for "file:anchor"
      And the picker is on "src/anchor.rs"
      Then nothing in the preview is marked

    Scenario: a term naming the content finds the lines holding it
      Given the overlay lists results for "content:anchor"
      Then the results are for "content:anchor"
      And every result answers in its text

    Scenario: a term naming the content marks the preview and not the title
      Given the overlay lists results for "content:anchor"
      And the picker is on "src/app.rs"
      Then the answer is marked
      But the file's name is not marked

    Scenario: an identifier with an underscore is one word
      Given the overlay lists results for "select_file"
      Then "src/pick.rs" is listed
      And "select_file" is marked whole in "src/pick.rs"

    Scenario: a whole-word term does not reach inside an identifier
      Given the overlay lists results for "content=select"
      Then "src/pick.rs" is not listed

  Rule: Each result says how it answered

    A row says how its file answered, the way review's rows carry `+N −M`: `L120` for a line, `N` for
    the name, both when both. The word is the search's own, since only the search knows whether a
    name or a line put the file here.

    Scenario: a result that answered by its text names the line
      Given the overlay lists results for "anchor"
      And the picker is on "src/app.rs"
      Then its row says "L120"
      But its row omits "118"

    Scenario: a result that answered by its name says so
      Given the overlay lists results for "logo"
      Then its row says "N"

    Scenario: a result that answered both ways says both
      Given the overlay lists results for "app"
      And the picker is on "src/apply.rs"
      Then its row says "N,L1"
