# Search — design

Status: **design.** Behaviour is specified in the spedri features beside this file
([`annotations.feature`](../crates/lumo-tui/src/spec/annotations.feature),
[`query.feature`](../crates/lumo-tui/src/spec/query.feature),
[`resources.feature`](../crates/lumo-tui/src/spec/resources.feature),
[`search.feature`](../crates/lumo-tui/src/spec/search.feature)). Prose lives here; rules live there. Fold landed parts back into [`SPEC.md`](../SPEC.md) §8.4, §10 and §13 as they
ship.

The one rule everything else follows: **annotating a search result behaves exactly like commenting
on a diff line.** Same keys, same discard rules, same send path, same message shape — nobody learns
the feature twice. The requirement is that alignment; whether the two share structs or methods is an
implementation choice, and this document proposes one rather than mandating it. What is mandated is
that the behaviour never drifts: if search gains a rule review lacks, review adopts it in the same
change.

## 1. Parity with review

Behaviour must match; the code below is how to get there without maintaining two of anything.

Review today (`crates/lumo-tui/src/review.rs`):

| Step | Review | Search |
| --- | --- | --- |
| Annotate | `c` | `c` |
| Commit one | `Enter` in the input line (`:369`) | same |
| Empty text | discarded (`:484`); editing one to empty deletes it (`:477`) | same |
| Send all | `q` → confirm → `y` → `Outcome::Send(feedback())` → `App::submit_text` (`:406`, `app.rs:1322`) | same |
| Discard | `q` closes when empty; `n` at the confirm | same |
| Enter | acts on the cursor row (`:451`) | navigates, unless the result carries an annotation |
| Counter | `· N comments` (`:647`) | same |
| Navigate | `↑↓jk`, `space`/`b`, `PgUp/PgDn`, `g`/`G`, `^d`, `Tab`/`]`/`→`/`l`, `BackTab`/`[`/`←`/`h` | same |

`c` never sends. `Enter` means *commit this annotation*; there is no "annotate with empty text"
case, so no extra binding is wanted for "add without a note". `Enter` on an unannotated result
navigates and never sends.

Stage vs send: search **sends**, as review does now. A later move to drafting into the editor
applies to both, in one change.

`feedback()` (`:519`) is generalised rather than duplicated — one producer of the block shape, two
preambles. A preamble plus one block per annotation grouped by resource: locator line, fenced
snippet, note as `> ` lines. The agent reads one format either way. This is the suggested route to
identical output, chosen because a second renderer is how the two would start to disagree.

```rust
pub enum Resource { Fs { .. }, Session { .. }, Attachment { .. }, Blob { .. } }
pub enum Pos { Lines { .. }, Entry { .. }, Hunk(usize), Old(usize) }

pub struct Annotation {
    pub resource: Resource,
    pub pos: Pos,
    /// What the human actually looked at. Trust anchor when the position goes stale.
    pub content_sha256: String,
    pub snippet: String,
    pub note: String,
}
```

`review::Comment` becomes a constructor over it (`Fs` + `Pos::Lines`, or `Hunk`/`Old` as now), so
review's behaviour is unchanged. Again: the shared type is the cheapest way to keep the behaviour
aligned, not the point of the exercise. If it ever costs more than it saves, the spec in
`annotations.feature` is what has to keep passing.

## 2. Identity

Reuse, don't mint: `sha256_hex` + `$LUMO_HOME/blobs/<sha>` with integrity re-checked on read
(`changes.rs:11-32`); `Attachment.sha256`, which already travels with `@` mentions; the session
chain `Entry {seq, prev, hash}` with Ed25519 checkpoints (§8.1); `project_dir`'s slug for a project
across a move (`session.rs:50-63`).

`content_sha256` is mandatory on every annotation. Positions lie after an edit; a hash does not.

Git is a provider of blobs, not the identity layer: our blob store first (written before every
agent edit, no git needed), then `HEAD:<path>` + blob OID when tracked and clean — resolvable
outside the app with `git show <oid>`, the closest thing here to a real URN — then file + hash.
Stashes are never anchors: one slot per worktree, movable, gone after a drop. Record `repo_root`
and `head_commit` so commit references stay meaningful.

Stated weaknesses: `sha256_hex` is unsalted and checkpoints use the per-machine device key, so a
session hash proves position and integrity, not authorship by a person (authorship waits for
Proton-certified signing, §13). `project_dir`'s slug is lossy — non-alphanumerics become `-` — so
keep the absolute path in `Resource` and use the slug for lookup only.

## 3. Overlay (built for files and contents)

Full screen over the conversation, like review and `pager.rs`, so nothing lands in scrollback.
Layout from `review.rs`: query line, results list left, preview right. Not a plugin side pane
(`mods.rs:363`): panes are suppressed in `--inline` (`app.rs:329`), so search would silently vanish
in half the runs. `--inline` gets `/search` as plain transcript lines, the way `/sessions` prints
today (`app.rs:1936`).

Entry points `/search [query]` and `ctrl+f`.

Keys follow review exactly, because two overlays that move differently is two things to remember:

| Keys | Moves |
| --- | --- |
| `↑↓` `j` `k` `g` `G` `space` `PgUp/PgDn` | the cursor, through the right pane only |
| `Tab` `[` `]` `←` `→` `h` `l` | the picker, between results |

Moving the picker resets the cursor to the top of the newly selected file — otherwise a note typed
after a jump lands on a line the user was reading in a different file.

The selected file previews as it is selected; no key opens it. A list of bare names says only that
something matched, which is not enough to decide where to look, and review already works this way —
the commented hunk is on screen without a second press. What the query answered is where the preview
starts: a content hit opens at the line that matched, a name match at the top.

Backspace belongs to the query, since that is what is being edited; `/` and Enter return to it from
the results — Enter does not annotate, since a stray press would otherwise open a note box on
whatever line the cursor happened to rest on. Typing therefore never moves a selection, and the
picker keys never type into the query.

Scopes are filters over one merged list, persisted in `search.scopes`, never all off:

| Scope | Default | Backend |
| --- | --- | --- |
| Files by name | on | `FileIndex` (`complete.rs:158`), background, `ignore`-aware — already paid for |
| Contents | on | ripgrep-style walk, `fs_search` rules: `.gitignore`, 2 MiB/file |
| Docs | on | plain files: `docs/kb`, `README.md`, skill `SKILL.md` and instructions from `context.rs` |
| Session history, this project | off | `proton-foundation-search` |
| Session history, other projects | off | one engine per project, stats merged (§6) — no single federated index |
| Other project paths, files and contents | off | the same ripgrep-style walk rooted at each path |

Defaults are only what's already indexed, so start-up stays cheap. Subagent sessions stay excluded,
as they already are from `list()`, `-c`, sync and `insights` (`session.rs:65-66`).

## 4. Federation

Each scope is a read-only `Provider` streaming batches, with no global spinner and timeouts reported
in the footer rather than looking empty.

**One list, ranked by BM25.** `Ranking::TermFrequency` collects term statistics and
`CollectionStats::rank` applies BM25 afterwards, so scores from different providers become
comparable — and `CollectionStats` implements `+=`, which is exactly what merging across scopes and
across per-project engines needs. Grouping by source is therefore wrong: it would bury the best hit
under a heading. Providers rank, or say they didn't; an unranked provider's results go last and are
named, never silently mixed in.

**Two seconds, then stop moving the screen.** Collect what answers within 2 s and show it ranked.
Anything later does not re-sort what's on screen — the cursor would end up on a different result
under the user. Instead the footer says `still searching...`, and when late results land, offer
`show more findings`, which re-ranks the whole set on the user's terms. The deadline is a UI
convention, not a provider timeout: providers keep running and report their own failures.

Re-ranking does move rows, so the cursor is the anchor: it follows the result it was on, wherever
the new order puts it, and the view scrolls only as far as keeping that result visible. Scrolling to
the top instead would fight the cursor — a result can fall from 40th to 1st, and then "cursor on its
result" and "top row is the first result" cannot both hold.

## 5. Sort handles

Relevance is the default but is not a stable order — it depends on the query and on what has arrived
so far. Time and alphabetical sorts need a total, reproducible order, so every result carries one
canonical lexical handle:

| Kind | Handle |
| --- | --- |
| File | workspace-relative path |
| Session | session id, then zero-padded entry `seq` |
| Attachment | session id, entry `seq`, then file name |
| Blob | the content hash |

Handles come from §2's identity, so they cost nothing extra. Ties in relevance break by handle,
which makes the default order deterministic too — two runs of the same search agree.

## 6. The query language is the seam

One string in, from every provider's point of view. A query is parsed with Foundation Search's own
grammar and each provider decides for itself whether it can answer — so adding a source never means
changing the callers, and widening a provider never means changing the query a user types.

`proton-foundation-search` v3 (beta, `>=3.0.0-beta,<4`) is what makes this practical: its permissive
grammar admits `/`, `-`, `.`, `_`, `(`, `)` in unquoted values, so a path or a filename parses as one
term instead of needing quotes. Verified against the beta rather than assumed:

| Typed | Parses as | The file scope does |
| --- | --- | --- |
| `app`, `src/app.rs`, `/src/app.rs`, `docs/report.pdf` | one term | substring over paths, then contents |
| `path=src/app.rs`, `path:app.rs`, `file:app*` | one term, scoped | same, restricted to that field |
| `*file*`, `app*`, `*.rs` | term with wildcards | glob over paths; contents skipped, since `*` spans `/` |
| `"meeting minutes"` | one term | keeps its space, so names with spaces work |
| `a\*b` | one term, literal star | matches `a*b.rs` |
| `one two`, `a & b`, `a OR b`, `!x`, `size>100` | wider than a term | **declined**, naming why |

Two rules fall out of that table and both are load-bearing:

- **Decline, never approximate.** A conjunction is parsed as `And[...]`; answering it by searching
  only the first term would report files the user did not ask for. So a provider that cannot answer
  the whole expression says so before it is searched, and "nothing matched" stays a different fact
  from "I can't do that". `Declined` carries the reason into the overlay's header.
- **Wildcards are globs, not fuzziness.** `*` is any run of characters including none, literal runs
  must abut without one between them, and matching is case-insensitive. `?` reads as `*` because the
  grammar treats them identically today.

A lone `*` is declined too: it parses, and upstream treats it as an existence check over indexed
text, which is not a search a human meant.

Dispatch to several providers is the next slice and is specified (`query.feature`, "One query, every
provider") but not built: today there is one provider, called directly.

## 7. Backends

**Fast walk for mutable trees, persistent index for append-only corpora.**

- Working tree (names, contents) and git refs/history: a ripgrep-style walk (`ignore` + our
  matcher, or the `grep` crates). A checkout swaps thousands of files in one command; an index
  would be wrong at best and misleading at worst, and the walk is already gitignore-correct. No
  always-on daemon for the working tree — anyone proposing one must answer the checkout case.
- `proton-foundation-search` (Proton registry, v3 beta — `>=3.0.0-beta,<4`, GPL-3.0-only, sans-IO;
  the v3 permissive grammar is what lets a path parse as one term, see §6): session history
  across projects and documents attached to sessions, which have no working-tree presence at all,
  only blobs. Append-only, expensive to recompute, and the natural home for any future cross-device
  corpus.

Integration notes that shape the code:

- Sans-IO: the engine never touches the filesystem. Writes and queries yield `Load`/`Save`/
  `Release`/`Found`/`Stats` events and **we are the cache** — store blobs under `BlobId`, whose
  string form is stable across restarts; `BlobId(0,0)` is the manifest.
- `engine.write()` is exclusive at runtime; readers see the last committed snapshot concurrently.
- Default query mode tracks no positions and no collection stats — trigram similarity only. Line
  numbers need `Highlighting::Positions`, ranking needs `Ranking::TermFrequency`, and `Stats`
  arrives at the end and must be applied afterwards (`stats.rank(found)`).
- **Cross-scope ranking is solved for us:** `CollectionStats` implements `+=`, so per-project
  engines can be queried, their stats merged, and all results ranked in one pass. That is the
  mechanism for §4's cross-scope BM25 ranking.
- Prefer `Highlighting::QueryHighlighter` to stay on bitmaps when we only need to mark matches.
- Cache tiers (`README.CACHING.md`): admit `<= N` by priority, evict `BUCKET` then `SEGMENT` then
  `DIRECTORY`; tag ingest `INGEST` so writes never warm the query cache. Lean tier (baseline only)
  is the low-memory target.
- `cleanup()` reclaims superseded blobs and reports `Tracked`; anything absent is an orphan. Never
  race it against in-flight searches, and expect a no-op pass to emit `Save` never.
- Enable `compile-time-tracing-filters` in release: it prevents user data leaking through tracing.
- The `index` module is exempt from SemVer — pin an exact version if we implement `Index`; engine
  API and storage format are covered normally.
- GPL-3.0-only: linking it into a distributed binary needs a licensing review before it ships. See
  §12 — the parser dependency is already in `lumo-tools`.
- Only the `query::expression` parser is used so far. Nothing constructs an `Engine`, so no index,
  storage format, cache tiers or `Index` trait are in play yet; the notes above apply when they are.

Whatever indexes session text indexes the trace **as signed** and never re-derives text in a way
that could disagree with `lumo verify` (§8.3).

## 8. Context budget

Annotations only, never result sets. Reuse `mentions.rs` limits (20 attachments, 256 KiB each, 200
directory entries, truncation flagged) rather than inventing new ones.

A snippet is the pointer, not the payload: the agent has `fs_read` with `offset`/`limit` and
`fs_search`, so it can fetch what it needs rather than being handed a wall of text. So start at the
matched line and clamp by whichever limit binds first:

- 2 lines above and 2 below, 5 lines total;
- 512 B before the match, 512 B after.

These clamp the **snippet sent to the agent**, which is where a wall of text would cost context, and
the **preview** too: the pane shows each matched line with two lines either side, merged where
matches are close, and its title says how many lines are shown. It is a preview, not a file reader —
`fs_read` is one call away for the rest, which is the whole argument for keeping the block small.

What it must not be is *silent* about being a window. An earlier version showed the whole file, which
made the cursor feel dead once the pane filled; showing a window without saying so makes the file look
truncated. So the count is in the title.

Say so in the block when a clamp bit, and keep the locator precise (`path:1936-1960`) so fetching
the rest is one call. Bulk searching stays with `fs_search` and `agent__explore` (§6.2, §6.7) —
precisely so it stays out of the main context.

## 10. Cost criteria

spedri budgets belong on the indexed paths once they exist, as `And cost at most N blob loads; at
most NKiB read` lines. Two to aim at: a session-history query should stay under a fixed blob-load
count regardless of corpus size (the bucketed `StandardSearch` path streams, growing with result
size, not corpus size), and indexing one session should stay linear in its entries. Memory and
instruction figures need the wasm32 host, so those lines report "not measured" until search code
runs there.

## 11. What the spec already proves, and what it only claims

Thirty-eight scenarios run live. Six drive `Review` directly, so parity with review is a fact rather
than a promise: `c`, `Enter` commits, empty text discarded, `q`→`y` as one message, `q` closing when
nothing is pending, `n` discarding. The rest cover the query language and the file provider: which
shapes parse as one term, which are declined and why, and that `/src/app.rs`, `path=app.rs`, `*app*`
and `a\*b` all find the file they mean while `vendor/` stays hidden and a `git checkout` is reflected
on the next query.

Beyond the spec, `crates/lumo-tools/src/search.rs` and `crates/lumo-tui/src/search.rs` carry unit
tests for what Gherkin states badly: the overlay's key handling end to end (typing, the picker/cursor
split wrapping both ways, noting a line, editing a note to nothing, `x`, `q`→`y` producing one
message), the window merge that must not repeat lines, and content hits reporting the 1-based lines
that answered.

Everything else is `@pending`: every step is claimed by a parser, and each scenario fails naming the
missing piece (`there is no registry to dispatch a query to`, `a result carries no provider name
yet`, `review comments carry no content hash, so a moved anchor cannot be re-pointed`). A pending scenario that passes flips itself into a build
failure, so a claim cannot quietly outrun the code. Five are `@draft`: the follow-up actions on a
result, which are not scoped yet.

## 12. Open questions

1. Cross-project *history* needs one engine per project with stats merged (§6), since no single
   index spans projects. Worth doing; not before the single-project index works.
2. **Live now, and it changes the binary's licence.** `lumo-tools` depends on
   `proton-foundation-search` (GPL-3.0-only), so `lumo-cli` links it and a distributed binary is a
   GPL work. Only the parser is used today (§6); no engine, no index. Either the licensing review
   clears it, or the parser moves behind a feature flag before the next release build. Session
   history itself stays absent until that is settled — the toggle would say why. Everything
   filesystem-based is unaffected either way.
3. Actions beyond annotating, on any result rather than only foreign-session hits: `open` the file
   at the line, `open` the whole file, and "fork from here" (`Control::Fork { rewind }`, §8.2) for a
   session hit. Out of scope for the first cut, which only annotates and navigates — follow-up.
4. Docs hits may duplicate text already injected from skills/instructions (§7.1-§7.3). Suppress, or
   show it so the user can cite it back?
5. `/search` in `--inline`: print-outs only, or a compact list region?
6. No ticket tags on the scenarios. spedri accepts that; it only means `spedri check` groups open
   work per feature file rather than per ticket.
