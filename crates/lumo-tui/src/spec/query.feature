Feature: One query, every provider
  Behaviour spec for how a search query reaches the providers. Design prose:
  `docs/design/search.md`.

  The query string is the unifying input: it is parsed once, with Foundation Search's own grammar,
  and each provider is asked only what it can answer. A provider that cannot satisfy the parsed
  expression is excluded before it is contacted rather than returning nothing, so "no results" and
  "I can't do that" stay different facts. Support widens one expression shape at a time; what is not
  supported yet is declined, never guessed at.

  Shape supported today: one term, on its own or scoped to a field (`file`, `path`, and `content`
  for a search that reads files). Everything else
  — conjunctions, disjunctions, negation, comparisons, ranges, phrases — is declined as a whole,
  because answering half a query silently would report something the user never asked for.

  Rule: A provider is asked only what it can answer

    @pending
    Scenario: a single term goes out to every provider that indexes terms
      Given a search for "anchor"
      When the query is dispatched
      Then the file provider is asked
      And no provider is told the query is unsupported

    @pending
    Scenario: a term scoped to a field the provider knows
      Given a search for "path:src/main.rs"
      When the query is dispatched
      Then the file provider is asked
      And it searches the path field

    Scenario: a conjunction is declined rather than answered halfway
      Given a search for "one two"
      When the query is dispatched
      Then the file provider says it does not support this query
      And it returns no results rather than wrong ones

    Scenario: an explicit conjunction is declined the same way
      Given a search for "one & two"
      When the query is dispatched
      Then the file provider says it does not support this query

    Scenario: a disjunction is declined
      Given a search for "one OR two"
      When the query is dispatched
      Then the file provider says it does not support this query

    Scenario: a negation is declined
      Given a search for "!draft"
      When the query is dispatched
      Then the file provider says it does not support this query

    Scenario: a comparison is declined
      Given a search for "size>100"
      When the query is dispatched
      Then the file provider says it does not support this query

    Scenario: a field the provider does not have declines it
      Given a search for "subject:hello"
      When the query is dispatched
      Then the file provider says it does not support this query

    Scenario: a provider that cannot rank is still distinguishable from one with no hits
      Given a query the file provider cannot satisfy
      And a query the file provider can satisfy but that matches nothing
      When both are dispatched
      Then the first is reported as unsupported
      And the second is reported as no results

  Rule: The file provider matches paths

    Scenario Outline: the shapes that find a file
      Given a workspace holding "src/app.rs"
      When {query} is run against the file provider
      Then "src/app.rs" is among the results

      Examples:
        | query            |
        | app              |
        | src/app.rs       |
        | /src/app.rs      |
        | path=src/app.rs  |
        | path:app.rs      |
        | *app*            |
        | app*             |
        | *app.rs          |
        | *.rs             |
        | APP              |

    Scenario Outline: the shapes that leave a file alone
      Given a workspace holding "src/app.rs"
      When {query} is run against the file provider
      Then no file matches

      Examples:
        | query       |
        | zip         |
        | src/zip.rs  |
        | *zip*       |
        | zpp         |

    Scenario: a wildcard is a glob over the path, not a fuzzy guess
      Given a workspace holding "src/app.rs" and "src/apply.rs" and "vendor/app.rs"
      When the query "src/app*" is run against the file provider
      Then "src/app.rs" and "src/apply.rs" match
      But "vendor/app.rs" does not

    Scenario: a lone wildcard is declined rather than listing everything
      Given a workspace holding "src/app.rs" and "README.md"
      When the query "*" is run against the file provider
      Then the file provider says it does not support this query
      And no file matches

    Scenario: results respect .gitignore
      Given a workspace holding "src/app.rs" and "target/app.rs" ignored by git
      When the query "app" is run against the file provider
      Then "src/app.rs" matches
      But "target/app.rs" does not

    Scenario: an empty query matches nothing
      Given a workspace holding "src/app.rs"
      When the query "" is run against the file provider
      Then no file matches

    Scenario: a quoted value with a space is one term
      Given a workspace holding "notes/meeting minutes.md"
      When the query "\"meeting minutes\"" is run against the file provider
      Then "notes/meeting minutes.md" matches

    Scenario: a literal star is escaped, not treated as a wildcard
      Given a workspace holding "a*b.rs"
      When the query "a\*b" unquoted is run against the file provider
      Then "a*b.rs" matches

  Rule: Results carry where they came from

    @pending
    Scenario: a file result names its provider and its path
      Given a workspace holding "src/app.rs"
      When the query "app" is run against the file provider
      Then the result's provider is "files"
      And the result's path is "src/app.rs"
      And the result carries the SHA-256 of the file's content

    Scenario: a file that vanished between index and read is dropped
      Given a workspace holding "src/app.rs"
      And "src/app.rs" is deleted after the index is taken
      When the query "app" is run against the file provider
      Then no file matches

  Rule: Cost stays bounded

    @pending
    Scenario: a term search over a large workspace reads no file contents
      Given a workspace of 20000 files
      When the query "anchor" is run against the file provider
      Then cost at most 1 MiB read
