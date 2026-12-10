Feature: Where results come from
  What a search reads, how the sources it reads are combined into one list, and what that list is
  ordered by.

  Rule: Scopes

    Scopes are filters over one merged list, not separate commands. They are read from config when the
    overlay opens; a picker to change them from inside the overlay is not specified yet, and what it
    lists depends on which scopes are available, of which there may be many. Defaults are only the
    scopes whose index already exists, so start-up stays cheap. The empty state names what was
    searched, so "no results" is never mistaken for "nothing searched". Session history has no
    backend yet: turning it on changes what the overlay claims to read and nothing more, and the
    scenarios that need a session result say so by failing.

    Scenario: the default scopes are the ones already indexed
      Given Lumo starts with no saved scope choice
      When the overlay opens
      Then files, contents and docs are on
      And session history is off
      And other projects are off

    Scenario: a scope choice is remembered
      Given session history is turned on
      When the overlay is closed and opened again
      Then session history is on

    Scenario: an empty result set names the scopes searched
      Given files is the only scope on
      And the query matches nothing
      When the search finishes
      Then the overlay says which scopes were searched

    @draft
    Scenario: turning the last scope off is refused
      Given files is the only scope on
      When files is turned off
      Then files stays on
      And the overlay says at least one scope must stay on

    @pending
    Scenario: another project's files are walked, not indexed
      Given another project path is added to the search
      When the search finishes
      Then its files and contents are searched by walking
      And no index is written for it

    @pending
    Scenario: another project's history needs an engine per project
      Given session history for other projects is turned on
      And two projects hold sessions
      When the search finishes
      Then each project is searched by its own engine
      And the results are ranked together

    @pending
    Scenario: subagent sessions stay out of search
      Given session history is turned on
      And a subagent session holds the only match
      When the search finishes
      Then the results are empty

  Rule: Federation

    Sources differ in freshness, latency and coverage, so each answers when it can. One list, sorted
    by relevance: BM25 is comparable across providers once the statistics are merged, so grouping by
    source is not needed and would only hide the best hit. What cannot be compared is a score from a
    provider that ran without ranking, so every provider ranks or says it did not.

    Late arrivals never move what is on screen. The first two seconds are collected and shown ranked;
    anything after that waits behind an action, because re-sorting under the cursor is worse than one
    keystroke.

    Scenario: search never writes an index
      Given the overlay is open
      When any search is run
      Then no index is written

    @pending
    Scenario: a fast scope renders while a slow one runs
      Given files answers at once and session history is still running
      When the search is in flight
      Then the file results are already listed
      And the overlay says session history is still running

    @pending
    Scenario: everything within two seconds is ranked together
      Given files, contents and docs all answer within 2 seconds
      When the results are listed
      Then they are ordered by relevance across the three sources
      And no source is grouped ahead of another

    @pending
    Scenario: a late provider waits behind an action
      Given files answered and session history is still running
      When 2 seconds have passed
      Then the file results are listed
      And the overlay says "still searching..."
      When session history answers
      Then the listed results are unchanged
      And "show more findings" is offered

    @pending
    Scenario: showing more findings keeps the cursor on what it was on
      Given session history answered after the deadline
      And "show more findings" is offered
      When "show more findings" is chosen
      Then the results are re-ranked across both sources
      And the overlay no longer says "still searching..."
      And the cursor is on the result it was on

    @pending
    Scenario: the cursor holds its result however far it moved
      Given the cursor is on a result ranked 40th
      And late results are waiting behind "show more findings"
      When "show more findings" is chosen
      Then the cursor is on that same result
      And the view scrolls so that result is visible

    @pending
    Scenario: a provider that gives up is reported
      Given docs exceeds its timeout
      When the search finishes
      Then the footer says docs timed out
      And results from other scopes are unaffected

    @pending
    Scenario: a provider that did not rank says so
      Given a provider returns scores it cannot compare
      When the results are listed
      Then those results are listed after the ranked ones
      And the overlay names the unranked provider

  Rule: Backends

    Split on purpose: a fast walk for mutable trees, a persistent index for append-only corpora. A
    checkout can swap thousands of files in one command, so an index over the working tree would be
    wrong at best; session history and attached documents never change once written and have no
    working-tree presence at all, which is where an index pays.

    Scenario: a checkout does not stale the results
      Given the overlay shows file results
      When "git checkout" swaps the working tree
      And the same query is run again
      Then the results come from the files as they are now

    @pending
    Scenario: proton-foundation-search is optional
      Given proton-foundation-search is unavailable
      When the overlay opens
      Then files, contents and docs still work
      And session history is shown as unavailable, with the reason

    @pending
    Scenario: indexed session text agrees with the trace
      Given a session is indexed
      When its text is retrieved from the index
      Then it equals the text in the signed trace

  @draft
  Rule: Sorting

    Not built: results are listed in the order they arrive, and no order is offered until sorting by
    rank is specified. Relevance is the default and is not a stable order, since it depends on the
    query and on what has arrived. Every result therefore carries one canonical lexical handle, so a
    computed order breaks its ties the same way every time rather than by arrival.

    Scenario Outline: every result carries a sort handle
      Given a result of kind {kind}
      Then its handle is {handle}

      Examples:
        | kind       | handle                                   |
        | file       | the workspace-relative path              |
        | session    | the session id, then the entry sequence  |
        | attachment | the session id, then the entry, then name |
        | blob       | the content hash                         |

    Scenario Outline: a computed order breaks its ties by handle
      Given results arrived in arrival order
      When sorted by {order}
      Then the order is {outcome}

      Examples:
        | order     | outcome                             |
        | relevance | most relevant first, ties by handle |
        | time      | newest first, ties by handle        |

    Scenario: two runs of the same sort agree
      Given a set of results
      And the sort is by relevance
      When the sort is applied twice
      Then both orders are equal

    Scenario: results that rank alike are ordered by handle
      Given two results with equal relevance
      Then they are ordered by handle
