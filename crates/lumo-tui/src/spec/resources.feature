Feature: Resource identity
  Behaviour spec for what an annotation points at. Nothing is built, so every scenario is @pending.

  No new URN scheme is minted. Three content-addressed identities already exist and are reused:
  the blob store keyed by SHA-256 ($LUMO_HOME/blobs, changes.rs, integrity re-checked on read),
  Attachment.sha256 as it already travels with @ mentions, and the session hash chain
  (Entry {seq, prev, hash} plus Ed25519 checkpoints). project_dir's slug identifies a project
  across a move. Git is a provider of blobs, never the identity layer.

  Rule: Locators

    @pending
    Scenario Outline: each resource renders its own locator
      Given an annotation on resource {resource}
      When the annotations are rendered
      Then the locator says {locator}

      Examples:
        | resource            | locator                                            |
        | file                | src/app.rs:4-9                                     |
        | session             | session 4f2ac1 entry 88                            |
        | attachment          | @notes.md line 12 of the file attached to entry 88 |
        | blob                | blob 3c7d90                                        |

    @pending
    Scenario: an attachment outlives its file on disk
      Given an annotation on "notes.md" attached to entry 88
      And "notes.md" no longer exists on disk
      When the annotations are rendered
      Then the block holds the snippet
      And the block names the attachment's hash

  Rule: Git is a source of blobs, not an identity

    Preference order: our own blob store, which is written before every agent edit and needs no
    git; then HEAD:<path> with the git blob OID when the file is tracked and clean, since that is
    resolvable outside the app with `git show <oid>`; otherwise a plain file plus its hash.

    Stashes are never anchors: one slot per worktree, movable, unrecoverable after a drop.

    @pending
    Scenario Outline: a git-backed hit is identified in this order
      Given a hit in "src/app.rs" where {state}
      When the resource is identified
      Then it is identified as {identity}

      Examples:
        | state                                    | identity                     |
        | the agent changed it, so a blob exists   | blob                         |
        | it is tracked and clean                  | HEAD:src/app.rs and a blob OID |
        | it is untracked                          | the file and its hash        |

    @pending
    Scenario: a stash is not used as an anchor
      Given a hit whose only other copy is in a stash
      When the resource is identified
      Then it is not identified through the stash

    @pending
    Scenario: commit references say which repo and commit
      Given an annotation identified through "HEAD:src/app.rs"
      When the annotations are rendered
      Then the annotation records the repository root
      And the annotation records the commit it was HEAD at

  Rule: Known weaknesses, stated

    @pending
    Scenario: a session hash proves position, not authorship
      Given an annotation on session 4f2ac1 entry 88
      When the annotations are rendered
      Then the annotation is attributed to this machine's device key
      But it is not attributed to a Proton key

    @pending
    Scenario: two roots whose slugs collide stay distinguishable
      Given a project at "/work/a-b"
      And a project at "/work/a_b"
      When both are searched
      Then each result carries its own absolute path
      And the results are not merged
