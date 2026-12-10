Feature: Acting on a result
  What a result offers beyond being read: the notes sent to the agent, and later, actions of its own.

  Rule: Context budget

    Only what the user annotated is sent, never a whole result set. A broad question stays the agent's
    job, which is why fs_search and agent__explore exist. A snippet is a pointer, not a payload: the
    locator is precise enough for the agent to fetch the rest in one call. Two clamps bound it, lines
    and characters, and whichever binds first wins. The block says whether it was cut rather than
    assuming: a short line inside a five-line window arrives whole, and a notice there would cry wolf
    about a snippet that is complete.

    Scenario: unannotated results cost nothing
      Given 40 results of which 2 are annotated
      When the annotations are sent
      Then the message carries 2 blocks

    Scenario: a snippet keeps two lines either side
      Given an annotation whose match sits mid-file
      When the annotations are rendered
      Then the block holds 5 lines
      And the block holds the matched line

    Scenario Outline: whichever clamp binds first wins
      Given an annotation whose snippet is {lines} holding {bytes}
      When the annotations are rendered
      Then the block holds {kept}
      And the block says whether it was cut

      Examples:
        | lines | bytes  | kept        |
        | 200   | 100 B  | 5 lines     |
        | 3     | 4 KiB  | 1 KiB       |
        | 200   | 4 KiB  | 1 KiB       |

    Scenario: a cut snippet still names where the rest is
      Given an annotation on "src/app.rs" at lines 1936 to 1960
      When the annotations are rendered
      Then the block says "src/app.rs:1936-1960"

  @draft
  Rule: Other actions on a result

    Annotating and navigating are the first cut. A result should offer more once it exists, the way
    review offers revert on a file: picked from the result, not typed. Which actions depend on the
    kind, so they are listed per kind rather than as one generic menu.

    Scenario Outline: a result offers the actions its kind supports
      Given a result of kind {kind} is selected
      Then it offers {actions}

      Examples:
        | kind       | actions                              |
        | file       | open at the line, open the full file |
        | session    | open at the entry, fork from here    |
        | attachment | open the file as of that entry       |
        | blob       | open the diff                        |

    Scenario: forking from a session hit rewinds to that entry
      Given a session hit at entry 88 is selected
      When "fork from here" is chosen
      Then the session forks rewound to entry 88
