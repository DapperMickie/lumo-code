Feature: Moving through the results
  One cursor and one picker, driven exactly as review drives them, so the two overlays are one thing
  to learn.

  Rule: The picker chooses a result, the cursor a line

    Up, down, j and k move the cursor through the right pane only; Tab, [ ], ← →, h and l move the
    picker between results. Moving the picker puts the cursor at the top of the new file, so a note is
    never committed to a line the user was looking at in a different one.

    Scenario: the cursor moves through the right pane, not the list
      Given the overlay lists results for "anchor"
      And the selected file is "src/app.rs"
      When the cursor moves down
      Then the selected file is still "src/app.rs"
      And the cursor is one line below where it was

    Scenario: moving the picker puts the cursor at the top of the new file
      Given the overlay lists results for "anchor"
      And the cursor is past the first line shown
      When the picker moves to the next result
      Then the cursor is at the top of what is shown

    Scenario Outline: every picker key moves the picker and nothing else
      Given the overlay lists results for "anchor"
      When {key} is pressed
      Then the picker moved
      But the query is unchanged

      Examples:
        | key     |
        | tab     |
        | right   |
        | l       |
        | ]       |
        | backtab |
        | left    |
        | h       |
        | [       |

    Scenario Outline: every cursor key moves the cursor and not the picker
      Given the overlay lists results for "anchor"
      When {key} is pressed
      Then the picker did not move

      Examples:
        | key    |
        | down   |
        | j      |
        | up     |
        | k      |
        | g      |
        | G      |
        | space  |

  Rule: Jumping between matches

    `n` and `p` walk what the user came to look at: matches here, changes in review, which behaves the
    same way. `N` answers like `p`, as it does in review.

    A match is a line that answered, and the jump counts matches, not rows: the preview mixes context
    in with them, so counting rows would land somewhere different depending on how much context
    fitted. Several hits on one line are one stop, since a line is also what a note attaches to. From
    between matches, the step back is to the nearest match above.

    Running out of matches in one result moves on to the next, because stopping at the end of a file
    only sends the user to Tab. The list is a ring: a key that silently stops at the last match reads
    as broken. A result whose name matched but whose text did not is still a stop, on its first line:
    it was listed for a reason, and a key that skipped it would hide what Tab shows. Only an empty
    list has nowhere to go, and the overlay says so.

    A jump moves the picker only when the match is in another result, and scrolls only when the match
    is out of view. The neighbouring result is whichever the list shows next, and the list arrives in
    the order of the walk, which differs between machines, so scenarios that cross results pin the
    order they mean.

    Scenario: n walks the matches in the open file
      Given the overlay lists results for "anchor"
      And "src/app.rs" has matches on lines 120 and 1936
      And the cursor is on the match at line 120
      When n is pressed
      Then the cursor is on line 1936
      And the selected file is still "src/app.rs"

    Scenario: p walks them back
      Given the overlay lists results for "anchor"
      And "src/app.rs" has matches on lines 120 and 1936
      And the cursor is on the match at line 1936
      When p is pressed
      Then the cursor is on line 120
      And the selected file is still "src/app.rs"

    Scenario: N walks back like p
      Given the overlay lists results for "anchor"
      And "src/app.rs" has matches on lines 120 and 1936
      And the cursor is on the match at line 1936
      When N is pressed
      Then the cursor is on line 120
      And the selected file is still "src/app.rs"

    Scenario: p from between matches goes back to the one above
      Given the overlay lists results for "anchor"
      And "src/app.rs" has matches on lines 40, 120 and 1936
      And the cursor is on context line 122
      When p is pressed
      Then the cursor is on line 120

    Scenario: the jump crosses into the next result when this one runs out
      Given the overlay lists results for "anchor"
      And the results are listed in the order "src/anchor.rs", "src/app.rs", "src/more_anchor.rs"
      And "src/app.rs" has matches on lines 120 and 1936
      And the cursor is on the last match in "src/anchor.rs"
      When n is pressed
      Then the selection is "src/app.rs"
      And the cursor is on line 120

    Scenario: the jump crosses back into the previous result
      Given the overlay lists results for "anchor"
      And the results are listed in the order "src/anchor.rs", "src/app.rs", "src/more_anchor.rs"
      And "src/anchor.rs" has matches on lines 40 and 120
      And the cursor is on the first match in "src/app.rs"
      When p is pressed
      Then the selection is "src/anchor.rs"
      And the cursor is on line 120

    Scenario: the jump wraps rather than stopping
      Given the overlay lists results for "anchor"
      And the results are listed in the order "src/anchor.rs", "src/app.rs", "src/more_anchor.rs"
      And the cursor is on the last match in "src/more_anchor.rs"
      When n is pressed
      Then the selection is "src/anchor.rs"
      And the cursor is on a match, not on context above it

    Scenario: a result that matched by name alone is a stop on its first line
      Given the overlay lists results for "anchor"
      And the results are listed in the order "src/anchor.rs", "src/app.rs", "src/more_anchor.rs"
      And "src/more_anchor.rs" matched by name alone
      And the cursor is on the last match in "src/app.rs"
      When n is pressed
      Then the selection is "src/more_anchor.rs"
      And the cursor is on line 1
      And the line the cursor is on is on screen

    Scenario: p steps back out of a result that matched by name alone
      Given the overlay lists results for "anchor"
      And the results are listed in the order "src/anchor.rs", "src/app.rs", "src/more_anchor.rs"
      And "src/app.rs" has matches on lines 120 and 1936
      And "src/more_anchor.rs" matched by name alone
      And the selected file is "src/more_anchor.rs"
      When p is pressed
      Then the selection is "src/app.rs"
      And the cursor is on line 1936

    Scenario: when only names matched, n still walks the results
      Given the overlay lists results for "file:anchor"
      And the results are listed in the order "src/anchor.rs", "src/more_anchor.rs"
      When n is pressed
      Then the selection is "src/more_anchor.rs"
      And the cursor is on line 1

    Scenario: with nothing listed there is nothing to jump to
      Given the overlay lists results for "zzqx-nowhere"
      When n is pressed
      Then the overlay says no match to jump to

    Scenario: a jumped-to match is on screen, however far it was
      Given the overlay lists results for "anchor"
      And "src/app.rs" has matches on lines 120 and 1936
      And the cursor is on the match at line 120
      When n is pressed
      Then the line the cursor is on is on screen

    Scenario: jumping to a match already in view does not scroll
      Given the overlay lists results for "anchor"
      And "src/app.rs" has matches on lines 120, 1933 and 1936
      And the cursor is on the match at line 1936
      When p is pressed
      Then the cursor is on line 1933
      And the pane did not scroll
      And the picker did not move

    Scenario: the jump keys are offered where the other keys are
      Given the overlay lists results for "anchor"
      Then the keys offered include "n"
      And the keys offered include "p"
