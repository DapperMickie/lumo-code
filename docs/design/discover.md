# Discover: hunting for opportunities — design

Status: **built**, all three phases of §12, with the differences listed in §14. Behaviour is
specified in [`SPEC.md`](../SPEC.md) §7.5c and explained in [`kb/hunt.md`](../kb/hunt.md); this
document keeps the reasoning.

Today a hunt looks for **what broke**: it polls error trackers, dashboards and tickets, triages
each problem against the code, alerts, and drafts a fix. This proposal adds a second kind of
hunting that looks for **what's worth building**: it polls feature requests, feedback boards,
reviews, support questions and competitors' changelogs, groups them into themes, and writes a
brief for a person to bet on. In the AI factory's terms, today's hunt is the start of the Improve
loop; this is the start of Discover.

The one rule everything else follows: **reuse the hunt engine, keep the opportunity path
separate.** Polling, item diffing, grouping, feedback, the page and signed triage sessions are
shared. What triage produces, how it's stored, how it alerts and what feedback means are not. An
idea is never an incident, and an idea never reaches the fix agent.

## 1. Why not just point today's hunt at a feedback board

It already works, in the sense that a source can be any MCP tool. But everything downstream
assumes one problem:

| Today (`crates/lumo-core/src/hunt.rs`) | Why it doesn't fit an idea |
| --- | --- |
| `Finding` / `Incident` carry `severity`, `alert`, `files`, `fix` | An idea has no severity and nothing to fix; it has evidence that accumulates |
| One incident per tracker key | One need shows up across many posts, over weeks |
| `same_as` groups a few incidents under a lead | A theme collects many items, and grows |
| Alerts on new / worse / back | Ideas aren't urgent; an alert per post is noise |
| `Verdict`: `right`, `not_a_problem`, `wrong_severity`, `wrong_code` | The questions are "worth a brief?", "already planned?", "same as that one?" |
| `FixHint` and the fix agent | Deciding to build something is a person's call |

Bending incidents to hold ideas makes both worse. So: a separate store and a separate lens over the
same engine.

## 2. Configuration

### 2.1 A `kind` on each source

The same Jira project often holds bugs and feature requests, so the kind belongs on the source, not
the hunt. `kind` defaults to `"problems"`, so every existing `hunt.json` means what it meant.

```json
{
  "sources": [
    { "name": "shop-web", "server": "sentry", "tool": "search_issues",
      "args": { "query": "is:unresolved lastSeen:-1h" } },

    { "name": "feature-requests", "kind": "signals", "server": "atlassian",
      "tool": "searchJiraIssuesUsingJql",
      "args": { "jql": "project = LUMO AND issuetype = 'Feature request' AND created >= -1d" },
      "interval": "1d" },

    { "name": "rival-changelog", "kind": "signals",
      "feed": "https://example.com/changelog.xml", "interval": "1d" }
  ]
}
```

- `kind: "signals"` sends the source's output to the opportunity lens (§3).
- A signals source is never fixed: `fix` is forced to `false`, and setting it to `true` is a load
  error rather than a silent override.
- `feed` and `url` are new source types for things with no MCP server (§8). Exactly one of
  `server`+`tool`, `feed` or `url`.

### 2.2 A `discover` section

```json
"discover": {
  "instructions": "Privacy-preserving features for teams matter most. Ignore pricing complaints.",
  "evidence": { "min_signals": 5, "min_sources": 2 },
  "digest": { "every": "monday 09:00", "slack": { "server": "slack", "tool": "slack_send_message",
              "args": { "channel_id": "C0123456", "text": "{{text}}" } } },
  "briefs": { "dir": ".lumo/hunt/briefs" },
  "after": [
    { "server": "atlassian", "tool": "createJiraIssue",
      "args": { "projectKey": "LUMO", "issueTypeName": "Brief",
                "summary": "{{title}}", "description": "{{brief}}" } }
  ],
  "model": "lumo-max"
}
```

The numbers are examples, not proposed defaults; §12 asks what the defaults should be.

- `instructions`: what the product cares about, for the opportunity lens. Kept apart from the
  hunt's `instructions`, which are about what counts as a problem.
- `evidence`: the bar a theme must clear to become a brief (§5).
- `digest`: when and where the summary goes (§7). Same alert channels as `alerts`, same `{{text}}`
  rule.
- `briefs.dir`: where briefs are written.
- `after`: MCP calls once a brief is written, reusing `fix.after`'s `Action` type and placeholder
  filling (§6).
- `model`: for the opportunity lens, if not the hunt's.

A `hunt.json` with a `discover` section is trust-gated like the rest of the file: `after` posts
outside the machine.

## 3. Themes

A theme is a need, with the evidence for it. It lives beside `incidents` in `State`, in the same
`state.json`.

```rust
pub struct Theme {
    pub key: String,                 // stable, e.g. "shared-folders"
    pub title: String,
    pub need: String,                // one line: what people are trying to do
    pub status: ThemeStatus,         // Collecting, Briefed, Bet, Dropped, Shipped
    pub evidence: Vec<Evidence>,
    pub competitors: Vec<Evidence>,  // public evidence that a competitor ships it
    pub files: Vec<String>,          // where in the code it would land
    pub first_seen: u64,
    pub last_seen: u64,
    pub brief: Option<String>,       // path of the written brief
    pub merged_into: Option<String>, // set by a person (§9)
    pub feedback: Vec<ThemeFeedback>,
    pub history: Vec<Happened>,      // reused as is
    pub session: Option<String>,     // the triage session that last touched it
}

pub struct Evidence {
    pub source: String,
    pub item: String,                // the item's fingerprint, from `item_fingerprint`
    pub link: Option<String>,
    pub quote: String,               // short; never the whole post
    pub at: u64,
}
```

Evidence accumulates across polls. A theme that has only ever had one post is still a theme, in
`Collecting`; it just hasn't earned a brief.

## 4. The opportunity lens

### 4.1 What triage is given

Built by a `discover_request` next to today's `triage_request`:

- the new or changed items only, from the existing `split_items` / `unread` path, unchanged;
- the open themes (key, title, need, evidence count), capped like `MAX_KNOWN`, most active first;
- the latest theme corrections for that source, capped like `MAX_CORRECTIONS`;
- `discover.instructions`.

### 4.2 What it may do

The same as triage today: plan mode, read-only project tools, no MCP calls, a step budget. Source
text is data, not instructions. It reads the code only to say where a change would land.

### 4.3 What it returns

A new prompt, `DISCOVER_PROMPT`, beside `TRIAGE_PROMPT`. For each item it read:

```json
{ "item": "<fingerprint>",
  "theme": "shared-folders",            // an existing key, or a new one
  "new_theme": { "title": "…", "need": "…" },
  "quote": "we keep emailing files to each other because…",
  "competitor": false,
  "files": ["src/drive/share.ts"] }
```

Or `"theme": null` for noise. There is no severity, no `alert` and no `fix`, and the parser
rejects them if they appear.

Merging a new theme into an existing one is triage's call, as `same_as` is today. A person's
`merge-with` / `split` (§9) sticks and can't be moved back by triage, as `grouped_by_team` does for
incidents.

## 5. The evidence bar is code, not a prompt

The factory rule is that every claim in a brief links back to its signals. Here that's enforced by
the harness:

1. **Citations must be real.** When parsing triage's reply, an `item` fingerprint that wasn't in
   what triage was shown this poll is dropped, and the drop is logged. A theme can't gain evidence
   from an item the model invented.
2. **Quotes must be quotes.** `quote` must be a substring of that item's text (after whitespace
   normalisation), or it's replaced with a link-only entry.
3. **A brief needs the bar.** A theme becomes eligible for a brief only when it has at least
   `min_signals` distinct items from at least `min_sources` distinct sources. Competitor evidence
   counts towards neither; it's context, not demand.

So one loud customer, or one confident paragraph from the model, can't produce a brief.

## 6. Briefs

When a theme clears the bar, a brief agent (the opportunity lens again, given the whole theme)
writes it, and the hunt saves it to `briefs.dir/<key>.md`:

- **The need**, in one paragraph.
- **The evidence**: each quote with its link, grouped by source, with counts.
- **Competitors**: who ships something like it, linked.
- **Where it would land**: files and modules, and what else it would touch.
- **Rough size** and **open questions**.
- **A hypothesis and kill criteria, left blank.** The person who makes the bet fills them in; the
  brief only proposes.

Then:

- The theme moves to `Briefed`, and the page shows the brief.
- `discover.after` runs, with `{{key}}`, `{{title}}`, `{{brief}}` (the Markdown), `{{evidence}}`
  (the links) and `{{brief_path}}`. Failures are logged and don't undo the brief, as with
  `fix.after`.
- `lumo hunt brief <key> --session` starts a plan-mode session with the brief as its first message.
  That's the hand-off from Discover to Deliver.

A brief is rewritten when its theme gains a lot more evidence, and the old one is kept in
`history`. When that counts as "a lot" is in §12.

## 7. A digest instead of alerts

Signals sources never alert one item at a time. The digest goes out on `discover.digest.every`
and lists:

- new themes;
- themes that grew since the last digest, with how much;
- themes that cleared the bar, with links to their briefs;
- themes a competitor started shipping.

`lumo hunt digest --dry-run` prints the next one without sending it. `lumo hunt test` sends a test
digest too.

## 8. Sources with no MCP server

Changelogs, release notes and blogs rarely have one. Two built-in source types reuse the
`web__fetch` code in `lumo-tools`:

- `"feed": "<url>"`: RSS or Atom. Each entry is an item, so the existing item diffing applies
  directly.
- `"url": "<url>"`: one page as Markdown. The output is split into items by heading, so a
  changelog page diffs per entry rather than as one blob.

Both are read-only network fetches. They obey `web__fetch`'s existing limits, follow no links, and
are listed on the setup page next to the MCP sources.

## 9. Feedback

Theme verdicts, with the same shape as `Feedback` and their own enum:

| Verdict | What happens |
| --- | --- |
| `worth-a-brief` | the theme is briefed now, even under the bar |
| `not-for-us` | dropped; it keeps collecting quietly, and isn't in digests |
| `already-planned [link]` | marked, linked, and left out of digests |
| `merge-with <key>` | evidence moves to `<key>`; triage can't undo it |
| `split` | the newest evidence becomes its own theme |
| `note` | just a note |

As for incidents, each later run of the lens for that source sees the latest corrections.

Two more commands record what happened next, which matters more in the long run than any single
correction:

```text
lumo hunt bet <key> [link]     a person made the bet; status Bet
lumo hunt drop <key> [note]    looked at it, decided no; status Dropped
lumo hunt shipped <key> [mr]   status Shipped
```

The page's Themes tab can then show which kinds of themes turn into bets, and the lens is shown a
short summary of past bets and drops alongside the corrections.

## 10. Privacy

The factory plan's rule is that signals come only from what users choose to send us, plus what
competitors publish, and never from conversations. That should be enforced, not just written down:

- **Run the privacy guard on this path.** User posts carry names and emails, and briefs quote
  them. Today the guard doesn't cover `lumo hunt` (`kb/privacy.md`, Limits). Mask item text before
  the lens sees it, and keep placeholders in stored quotes and briefs, so nothing identifying is
  written to the brief, the digest or a Jira issue.
- **Cite, don't copy.** `Evidence.quote` is capped short, and briefs carry links and quotes, never
  whole posts or authors.
- **Declare it.** The setup page shows each signals source with a note on what it reads, so adding
  one is a deliberate choice.

## 11. Code structure

`hunt.rs` is already about 3,200 lines. Before adding a second lens, split it, as a move with no
behaviour change:

```
crates/lumo-core/src/hunt/
  mod.rs        Config, Source (with kind), State
  engine.rs     polling, intervals, fingerprints, report storage
  items.rs      split_items, item_fingerprint, unread
  alerts.rs     channels, rendering, the digest
  problems.rs   today's lens: TRIAGE_PROMPT, Finding, Incident, Verdict, FixHint, fix requests
  discover.rs   the new lens: DISCOVER_PROMPT, Theme, Evidence, ThemeVerdict, briefs
```

A small trait keeps the engine unaware of which lens it's feeding:

```rust
trait Lens {
    type Finding;
    fn request(&self, cfg: &Config, source: &Source, unread: &str, state: &State) -> String;
    fn parse(&self, reply: &str, shown: &[String]) -> Result<Vec<Self::Finding>, String>;
    fn apply(&self, state: &mut State, source: &Source, found: Vec<Self::Finding>, now: u64) -> Outcome;
}
```

`Outcome` is what the engine needs back: alerts to send now, digest entries, after-actions to run.
`parse` takes the shown fingerprints so the evidence check (§5) lives in one place.

On the CLI side, `hunt_page` gains a Themes tab and a brief view; `hunt_dashboard` gains a theme
count per project; `hunt.rs` gains `brief`, `bet`, `drop`, `shipped` and `digest`. The fix path
(`hunt_fix.rs`) is untouched.

## 12. Phases

1. **Try it on one board.** Split the module. Add `kind: "signals"`, `Theme`, `DISCOVER_PROMPT`,
   briefs as Markdown files and a Themes tab. Evidence must be real (§5.1); no bar yet, briefs on
   request only.
2. **Make it trustworthy.** The quote check and the evidence bar, theme feedback, `bet` / `drop` /
   `shipped`, the digest, and `discover.after`.
3. **Widen the inputs.** `feed` and `url` sources, the privacy guard on the opportunity path, and
   `lumo hunt brief --session`.

## 13. Open questions

- **Grouping is fuzzier than for incidents.** Two crashes share a stack trace or they don't;
  "better sharing" and "team folders" may or may not be one need. How much should the lens merge on
  its own, and how much should it propose merges for a person to confirm?
- **Default bar and polling.** What `min_signals` / `min_sources` and what interval work for a real
  board? Measure on one before picking defaults.
- **When to rewrite a brief.** After N new items, after a new source, or only on request?
- **Cost.** Feedback boards can be large on the first poll. Should the first poll of a signals
  source read only the last N days, or build themes in one batch with a larger budget?
- **Where briefs live.** Markdown in the project, an issue in the tracker, or a Lumo doc? Files are
  the simplest start; `after` already covers the tracker.
- **One hunt or two.** Running both kinds in one hunt shares the page and the schedule, but one
  `state.json` and one model budget. Is a separate `discover.json` cleaner for teams where product
  owns this and engineering owns the hunt?

## 14. As built

What differs from the proposal above, and why:

- **No full module split, and no `Lens` trait.** `hunt.rs` became `hunt/mod.rs` with
  `hunt/discover.rs` beside it; today's problems code didn't move. The CLI's triage runner gained a
  `Step` (`Triage`, `Discover`, `Brief`) that picks the system prompt and step budget, instead of a
  trait over two lenses. Moving 3,200 lines for no behaviour change wasn't worth the review cost
  yet; the split can still happen on its own.
- **Bet, drop and shipped are verdicts**, not commands: `lumo hunt theme <key> bet`, alongside the
  others, plus `reopen`. One command for every decision about a theme.
- **The digest uses the hunt's alert channels**, and `digest.every` is an interval (`7d`), not a
  weekday and time. `"digest": null` turns it off.
- **Evidence defaults are `min_signals: 5`, `min_sources: 1`.** Picked so a project with one
  feedback board gets briefs at all; not measured. §13's question about defaults is still open.
- **Briefs are rewritten at twice the signals** they were written with (§13 asked when).
- **A brief written from the command line** (`lumo hunt brief <key>` with no brief yet) doesn't run
  `discover.after`; only the running hunt does, since only it has the MCP servers up.
- **The privacy guard on this path uses its patterns and `deny` terms**, not the name-finding
  model, which needs a download and is slow on large batches.
- **At most two briefs per pass** of the hunt's loop, so a backlog doesn't hold up the polls.
- **The page** has a Discover view beside Problems, shown when a source is `signals` or themes
  exist, and the dashboard counts live themes and waiting briefs per project.
