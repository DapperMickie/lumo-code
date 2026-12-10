Feature: The completion menu holds its ground
  Typing `/` or `@` opens a menu of what matches. It keeps the same number of rows whatever matches,
  so the prompt doesn't move while the user types. A menu that grows and shrinks with each keystroke
  drags the prompt up and down the screen, which is what this file exists to prevent.

  It sits above the prompt in the full-screen UI, and below it with `--inline`:
  the inline renderer anchors its live region at the top, so rows added above the prompt would push
  it down when the menu opens. Both keep the prompt still, because both hold the same number of rows
  open or shut, with the status line last.

  The keys are unchanged by all this: ↑ ↓ pick, Tab and Enter accept, Esc closes. Because ↑ ↓ belong
  to the menu while it's open, alt+↑ ↓ is how the prompt history is reached without closing it;
  plain ↑ ↓ still recall history once the menu is gone.

  Rule: the menu never hides what it would accept
    Whatever the selection, its row is on screen. Accepting an item the user can't see is worse than
    a shorter menu, so the window slides to hold the selection, and on a terminal too short for the
    full menu it shows fewer rows rather than cutting the selection off.

    Scenario: the selection stays on screen all the way through the list
      Given a fresh prompt
      When "/" is typed
      Then the menu is open
      And the selected command is on screen
      When every command below is stepped to
      Then the menu is open
      And the selected command is on screen

    Scenario: a short terminal shows fewer rows, not a hidden selection
      Given a fresh prompt 10 rows high
      When "/" is typed
      Then the menu is open
      And the selected command is on screen

  Rule: the prompt does not move while the menu is open
    The rows the menu takes come from a slot, not from the matches. Narrowing the list, and scrolling
    through it, leave the live region exactly as tall as it was.

    Scenario: narrowing the list keeps the prompt where it was
      Given a fresh prompt
      When "/" is typed
      And the prompt's row is noted
      And "m" is typed
      Then the menu matches fewer commands than before
      And the prompt has not moved

    Scenario: scrolling the menu keeps the prompt where it was
      Given a fresh prompt
      When "/" is typed
      And the prompt's row is noted
      And ↓ is pressed at the prompt 9 times
      Then the prompt has not moved

  Rule: the prompt does not move when the menu closes either
    Typing a command out fully narrows the list to the one thing typed, and a typo matches nothing.
    Closing the menu there would move the prompt on the last letter of a command, which is the most
    common keystroke there is. So the menu stays, passive: it holds its rows, but its keys go back to
    the editor, and Enter runs what the user typed rather than inserting a signature's arguments.

    Scenario: finishing a command does not move the prompt
      Given a fresh prompt
      When "/" is typed
      And the prompt's row is noted
      And "fork" is typed
      Then the prompt has not moved

    Scenario: a typo does not move the prompt
      Given a fresh prompt
      When "/" is typed
      And the prompt's row is noted
      And "forx" is typed
      Then the prompt has not moved
      And the menu is holding its rows

    Scenario: enter runs a finished command, not a completion
      Given a fresh prompt
      When "/clear" is typed
      And ↵ is pressed at the prompt
      Then the prompt is empty
      And the engine was asked to clear

  Rule: history stays reachable
    With the menu shut, ↑ ↓ walk the prompt history as they always have. With it open, alt+↑ ↓ does
    the same without closing the menu first, so the user sees what they're recalling. Recalling a
    message that isn't a command closes the menu, as it should: no token is left to complete.

    Scenario: alt+up recalls the last message with the menu open
      Given a fresh prompt
      And "remember this" was sent
      When "/mo" is typed
      Then the menu is open
      When alt+↑ is pressed at the prompt
      Then the prompt says "remember this"
      And the menu is closed

    Scenario: plain up still recalls history with the menu shut
      Given a fresh prompt
      And "remember this" was sent
      When ↑ is pressed at the prompt
      Then the prompt says "remember this"
      And the menu is closed
