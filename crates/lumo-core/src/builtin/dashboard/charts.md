# Charts

Vega-Lite v5 specs for `chart(id, spec)` in `template.html`. `chart()` adds `$schema`,
`width: "container"` and the Proton theme, so a spec only needs `height`, `data`, the marks and
the encodings. Put each chart in a card:

```html
<div class="card">
  <div class="card-title">p99 latency by day</div>
  <div class="card-caption">ms · Source: Grafana, api-gateway · last 14 days</div>
  <div class="chart" id="c-latency"></div>
</div>
```

## Which chart

| The question | Chart |
| --- | --- |
| How did it change over time? | line; area for one series that's a total |
| How do a few series compare over time? | multi-series line (at most 6) |
| What's it made of, over time? | stacked bar, or stacked area for many points |
| Which is biggest? | horizontal bar, sorted |
| What changed, up or down? | diverging bar, green and red |
| What share of the whole? | donut, at most 5 slices plus Other; a bar if the shares are close |
| How is it spread out? | histogram; box plot to compare groups |
| Do two measures move together? | scatter; bubble for a third measure |
| When does it happen? | heatmap, hour × day |

Dates are `"YYYY-MM-DD"` strings with `type: "temporal"`. They're read as midnight UTC, so give
the axis `scale: { type: "utc" }` and tooltips `timeUnit: "utcyearmonthdate"`, or west of UTC
every label shows the day before. For daily data, choose the ticks with `axis.values` (the
template's `everyOtherDay`); left to itself the axis can tick twice a day or bunch up at a month
end. Every chart gets a `tooltip`.

## Line, several series

```js
chart("#c-latency", {
  height: 220,
  data: { values: rows }, // [{ day: "2026-11-01", series: "p99", ms: 212 }, ...]
  mark: { type: "line", point: { size: 24 } },
  encoding: {
    x: { field: "day", type: "temporal", title: null, scale: { type: "utc" }, axis: { format: "%d %b" } },
    y: { field: "ms", type: "quantitative", title: "Latency (ms)" },
    color: { field: "series", type: "nominal" },
    tooltip: [
      { field: "day", type: "temporal", timeUnit: "utcyearmonthdate", format: "%d %b %Y" },
      { field: "series" },
      { field: "ms", format: ",.0f" },
    ],
  },
});
```

For one series that's a total, use the area + line + hover rule layers of `#c-trend` in the
template. An area mark stacks from zero, which flattens a small change: when the axis shouldn't
start at zero, give the area `stack: null` on `y`, `y2: { value: "height" }`, and
`scale: { zero: false }`, as the template does. Start at zero when the size of the whole matters
more than the change (bars always start at zero).

## Stacked bar

```js
chart("#c-sessions", {
  height: 220,
  data: { values: rows }, // [{ week: "2026-W44", region: "Europe", sessions: 212 }, ...]
  mark: { type: "bar", cornerRadiusEnd: 0 },
  encoding: {
    x: { field: "week", type: "ordinal", title: null, axis: { labelAngle: 0 } },
    y: { field: "sessions", type: "quantitative", title: "Sessions", stack: "zero" },
    color: { field: "region", type: "nominal" },
    tooltip: [{ field: "week" }, { field: "region" }, { field: "sessions", format: "," }],
  },
});
```

`stack: "normalize"` and `axis: { format: "%" }` on `y` show shares instead of totals.

## Horizontal bar, sorted

```js
chart("#c-errors", {
  height: { step: 26 },
  data: { values: rows }, // [{ route: "/search", errors: 42 }, ...]
  mark: { type: "bar" },
  encoding: {
    y: { field: "route", type: "nominal", sort: "-x", title: null, axis: { domain: false } },
    x: { field: "errors", type: "quantitative", title: "Errors (last 24 h)", axis: { grid: true } },
    tooltip: [{ field: "route" }, { field: "errors", format: "," }],
  },
});
```

`height: { step: 26 }` gives each bar the same height however many there are. For values on the
bars, add a layer: `{ mark: { type: "text", align: "left", dx: 4 }, encoding: { text: { field: "errors", format: "," } } }`.

## Diverging bar

`#c-change` in the template: `color: { condition: { test: "datum.change < 0", value: "#F26B4D" }, value: "#34C77B" }`.

## Donut

```js
chart("#c-auth", {
  height: 220,
  data: { values: rows }, // [{ method: "Password", share: 42 }, ...]
  mark: { type: "arc", innerRadius: 62 },
  encoding: {
    theta: { field: "share", type: "quantitative", stack: true },
    color: { field: "method", type: "nominal", sort: { field: "share", order: "descending" }, legend: { orient: "right" } },
    tooltip: [{ field: "method" }, { field: "share", format: ".1f", title: "Share (%)" }],
  },
});
```

## Histogram

```js
chart("#c-dist", {
  height: 200,
  data: { values: rows }, // [{ ms: 182 }, ...]
  mark: { type: "bar", binSpacing: 1, cornerRadiusEnd: 0 },
  encoding: {
    x: { field: "ms", type: "quantitative", bin: { maxbins: 30 }, title: "Latency (ms)" },
    y: { aggregate: "count", type: "quantitative", title: "Requests" },
    tooltip: [{ field: "ms", bin: true, title: "Latency (ms)" }, { aggregate: "count", title: "Requests" }],
  },
});
```

## Box plot

```js
chart("#c-tiers", {
  height: 220,
  data: { values: rows }, // [{ tier: "standard", ms: 214 }, ...]
  mark: { type: "boxplot", extent: 1.5, size: 28, median: { color: "#ffffff" }, outliers: { color: "#F26B4D", size: 20 } },
  encoding: {
    x: { field: "tier", type: "ordinal", title: null, axis: { labelAngle: 0 } },
    y: { field: "ms", type: "quantitative", title: "Latency (ms)" },
    color: { field: "tier", type: "nominal", legend: null },
  },
});
```

## Scatter and bubble

```js
chart("#c-endpoints", {
  height: 240,
  data: { values: rows }, // [{ endpoint: "/orders", requests: 1820, p99: 240, errors: 12, tier: "mid" }, ...]
  mark: { type: "circle", opacity: 0.75 },
  encoding: {
    x: { field: "requests", type: "quantitative", title: "Requests per hour" },
    y: { field: "p99", type: "quantitative", title: "p99 latency (ms)" },
    size: { field: "errors", type: "quantitative", title: "Errors", scale: { range: [20, 600] } },
    color: { field: "tier", type: "nominal", title: "Error tier",
      scale: { domain: ["low", "mid", "high"], range: ["#6D4BFF", "#F2B84B", "#F26B4D"] } },
    tooltip: [{ field: "endpoint" }, { field: "requests", format: "," }, { field: "p99" }, { field: "errors" }],
  },
});
```

Leave out `size` for a plain scatter.

## Heatmap

```js
chart("#c-heat", {
  height: 220,
  data: { values: rows }, // [{ hour: 9, day: "Mon", rate: 0.41 }, ...]
  mark: { type: "rect", cornerRadius: 2 },
  encoding: {
    x: { field: "hour", type: "ordinal", title: "Hour of day (UTC)", axis: { labelAngle: 0 } },
    y: { field: "day", type: "ordinal", title: null, sort: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] },
    color: { field: "rate", type: "quantitative", title: "Error rate (%)", scale: { range: "heatmap" } },
    tooltip: [{ field: "day" }, { field: "hour" }, { field: "rate", format: ".2f" }],
  },
  config: { axis: { grid: false, domain: false } },
});
```

## Formats

d3-format strings for `format` in axes and tooltips: `","` 1,234 · `",.1f"` 1,234.5 ·
`".3s"` 1.23M · `"$,.0f"` $1,234 · `"+.1f"` +4.2 · `".0%"` 42% (for 0.42). Dates:
`"%d %b %Y"` 30 Sep 2026 · `"%b %Y"` Sep 2026 · `"%d %b"` 30 Sep · `"%H:%M"` 14:20.

## Reference lines and annotations

A target or threshold: a layer `{ mark: { type: "rule", strokeDash: [4, 4] }, encoding: { y: { datum: 1.0 } } }`.
An event (a deploy): `{ data: { values: [{ at: "2026-11-04" }] }, mark: { type: "rule", color: "#F26B4D" }, encoding: { x: { field: "at", type: "temporal" } } }`
as a layer over the line. Label it in the caption rather than on the chart when space is tight.
