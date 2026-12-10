---
name: dashboard
description: Turn data into a clean dashboard page - metrics, trends, breakdowns, comparisons or a report from MCP tools (Grafana, Sentry, Databricks, analytics, revenue, usage), as one HTML file with Vega-Lite charts in the Proton style
---

# Dashboards

Use this when the answer is data the user will look at: metrics over time, a breakdown by
product or team, a comparison, a report from MCP query results, or when they ask for a dashboard,
charts or a report page. Don't use it when they asked for a dashboard *in a tool* (a Grafana
dashboard is made in Grafana), or for a number or two that fit in a sentence.

The deliverable is one self-contained HTML file. Start from `template.html` in this skill, and
read `charts.md` for the chart you need. Load them with `skills__load` and `file`.

## Steps

1. **Get the data first.** Query it (MCP tools, files, the shell), and check it: units, currency,
   time range, gaps, totals that should add up. Say in the page what you couldn't get.
2. **Decide what the page answers.** One title that states it ("API traffic, last 14 days",
   "Signups by plan, 2026 year to date"), and a subtitle with the one or two things a reader should take away.
3. **Copy `template.html`** to the file, and replace everything in `DATA` and the chart calls
   with the real data. Keep the CSS, the theme and the helpers as they are.
4. **Write it** where the user asked, or else `dashboards/<kebab-name>.html` in the project.
   Tell the user the path; on macOS `open <path>` shows it (ask before running it).

## Layout

Top to bottom, leaving out any part with nothing real in it:

- **Header**: eyebrow (area · organisation), title, subtitle, and a meta line with the source,
  the time range and when it was generated.
- **KPI cards** (3 to 8): the headline numbers, each with a delta saying against what
  ("+8.0% vs previous 14 days", "−8 ms vs last week") and a sparkline when there's a series. `tone` is whether
  the change is good or bad, not its sign: latency going down is `good`.
- **One main chart**, full width: usually the trend of the headline metric.
- **Breakdowns** in a two- or three-column grid: by product, by route, by region.
- **Findings** (optional, at most 4): what the data says that the charts don't make obvious,
  each a sentence or two. `level` is `info`, `warning` or `critical`.
- **Detail table** last: the numbers behind the charts, right-aligned, with a total row when the
  rows add up.
- **Footer notes**: caveats on how the numbers were made (allocations, snapshots, missing days).

## Rules

- **Real data only.** Every value comes from what you queried. No sample, placeholder or made-up
  numbers, and no empty cards or charts: leave a section out instead.
- **Data inline.** Put it in `DATA` in the file; no `fetch`, since the page is opened from disk.
  Keep it under about 5,000 rows; aggregate before embedding, not in the browser.
- **Label everything.** Each chart card has a title naming the metric and a caption with units and
  source. Axes have units in their titles ("Revenue (USD, millions)", "Latency (ms)"). A legend only
  when there's more than one series.
- **Format numbers for reading**: compact for big values (`$346M`, `48.2k`), signs on changes
  (`+6.1%`), consistent decimals in a column, dates as `30 Sep 2026` or `Sep 2026`.
- **Few colours.** One series is the accent purple. Several series use the theme's category
  colours in order; green and red only for good and bad. At most 6 series on a chart: group the
  rest into "Other".
- **Keep the look.** Light and dark come from the CSS variables; don't add gradients beyond the
  area fill, shadows, emoji, icons or extra fonts. Use `chart()` for every chart so the theme
  applies.
- **Text from data goes in with `textContent`** (the template's `el()`), never `innerHTML`.
- The page needs the network once to load Vega and the fonts from their CDNs. If the user needs it
  offline, say so; don't hand-draw charts in SVG instead.

## Checking it

Before saying it's done, read the file back and check: the title answers the question; every
number on the page matches the queried data; totals add up; every chart has a title, units and a
source; no section is empty; and the JavaScript has no syntax errors (balanced brackets, no
trailing references to sample fields you removed).
