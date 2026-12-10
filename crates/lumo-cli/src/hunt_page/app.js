"use strict";

// The token arrives in the link's fragment, which is never sent to a server. Keep it for this
// tab and take it out of the address bar.
const TOKEN_KEY = "lumo-hunt-token";
const THEME_KEY = "lumo-hunt-theme";
const fragment = new URLSearchParams(location.hash.slice(1));
if (fragment.get("token")) sessionStorage.setItem(TOKEN_KEY, fragment.get("token"));
const START_VIEW = ["setup", "discover"].includes(fragment.get("view")) ? fragment.get("view") : "monitor";
const START_INCIDENT = fragment.get("incident");
if (location.hash) history.replaceState(null, "", location.pathname);
const token = sessionStorage.getItem(TOKEN_KEY) || "";

const VERDICTS = [
  ["right", "Right"],
  ["not_a_problem", "Not a problem"],
  ["wrong_severity", "Wrong severity"],
  ["wrong_code", "Wrong code"],
  ["other", "Just a note"],
];
const VERDICT_LABEL = Object.fromEntries(VERDICTS);
const FIX_LABEL = { working: "being fixed", proposed: "MR opened", prepared: "fix prepared", existing: "MR already open", declined: "fix declined", failed: "fix failed" };
const SEVERITY_RANK = { critical: 0, warning: 1, info: 2 };
const STATUS_RANK = { open: 0, muted: 1, resolved: 2 };
const INTERVALS = ["5m", "10m", "15m", "30m", "1h", "6h", "24h"];
const DEFAULT_INTERVAL = "5m";

const $ = (id) => document.getElementById(id);

let view = "monitor";
let filter = "open";
let selected = null;
let last = null;

// ------------------------------------------------------------------------------ helpers

// Like replaceChildren, but skipping null, undefined and false as el does.
function fill(node, ...children) {
  node.replaceChildren(...el("div", {}, children).childNodes);
}

function el(tag, props, ...children) {
  const node = document.createElement(tag);
  let value;
  for (const [k, v] of Object.entries(props || {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k === "class") node.className = v;
    else if (k === "text") node.textContent = v;
    else if (k === "value") value = v;
    // An object, applied through CSSOM: the page's CSP refuses style attributes.
    else if (k === "style") Object.assign(node.style, v);
    else if (k === "checked" || k === "selected" || k === "disabled") node[k] = true;
    else if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
    else node.setAttribute(k, v === true ? "" : String(v));
  }
  for (const c of children.flat(Infinity)) {
    if (c === null || c === undefined || c === false) continue;
    node.append(typeof c === "string" || typeof c === "number" ? document.createTextNode(String(c)) : c);
  }
  if (value !== undefined) node.value = value;
  return node;
}

async function api(path, body) {
  const init = { headers: { "X-Lumo-Token": token } };
  if (body !== undefined) {
    init.method = "POST";
    init.headers["Content-Type"] = "application/json";
    init.body = JSON.stringify(body);
  }
  const res = await fetch(path, init);
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(data.error || res.statusText);
  return data;
}

function ago(ms, now) {
  if (!ms) return "never";
  const s = Math.max(0, Math.round(((now || Date.now()) - ms) / 1000));
  if (s < 60) return s + "s ago";
  if (s < 3600) return Math.round(s / 60) + "m ago";
  if (s < 86400) return Math.round(s / 3600) + "h ago";
  return Math.round(s / 86400) + "d ago";
}

function inFuture(ms) {
  const s = Math.round(ms / 1000);
  if (s <= 0) return "due";
  if (s < 60) return "in " + s + "s";
  if (s < 3600) return "in " + Math.round(s / 60) + "m";
  return "in " + Math.round(s / 3600) + "h";
}

function when(ms) {
  return new Date(ms).toLocaleString(undefined, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
}

function every(ms) {
  if (!ms) return "";
  const m = Math.round(ms / 60000);
  return m < 60 ? "every " + m + "m" : "every " + Math.round(m / 60) + "h";
}

function cut(s, n) {
  s = String(s || "");
  return s.length > n ? s.slice(0, n - 1) + "…" : s;
}

function plural(n, one, many) {
  return n + " " + (n === 1 ? one : many || one + "s");
}

function notice(text) {
  const n = $("notice");
  n.hidden = !text;
  n.textContent = text || "";
}

// A short-lived message in the corner, for something that worked.
let flashTimer = null;
function flash(text) {
  let f = document.querySelector(".flash");
  if (!f) {
    f = el("div", { class: "flash", role: "status" });
    document.body.append(f);
  }
  f.textContent = text;
  f.hidden = false;
  clearTimeout(flashTimer);
  flashTimer = setTimeout(() => (f.hidden = true), 6000);
}

// Asks before something that can't be undone. Resolves true for yes; Escape or a click outside is no.
function ask(title, text, yes, no) {
  return new Promise((resolve) => {
    const d = el("dialog", { class: "ask", "aria-labelledby": "ask-title" });
    const done = (ok) => {
      d.close();
      d.remove();
      resolve(ok);
    };
    d.append(
      el("h2", { id: "ask-title", text: title }),
      text ? el("p", { text }) : null,
      el(
        "div",
        { class: "ask-actions" },
        el("button", { class: "pixel-btn ghost small", type: "button", text: no || "Cancel", onclick: () => done(false) }),
        el("button", { class: "pixel-btn small danger", type: "button", text: yes, onclick: () => done(true) }),
      ),
    );
    d.addEventListener("cancel", (e) => {
      e.preventDefault();
      done(false);
    });
    // The dialog itself is the target for clicks on its padding too; only outside its box is
    // the backdrop. Keyboard "clicks" on a button have no position.
    d.addEventListener("click", (e) => {
      const r = d.getBoundingClientRect();
      const outside = e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
      if (e.target === d && outside) done(false);
    });
    document.body.append(d);
    d.showModal();
    d.querySelector(".ghost").focus();
  });
}

// Where a queued fix stands: next to start, or behind the one running.
function queueState(key, s) {
  const desk = (s && s.desk) || {};
  const running = (desk.fixing || [])[0];
  const ahead = (desk.queued || []).indexOf(key);
  const title = (k) => cut((s.incidents.find((i) => i.key === k) || {}).title || k, 60);
  if (!running) return ahead > 0 ? "Queued, " + ahead + " ahead of it." : "Starting…";
  return "Queued behind the fix for “" + title(running.key) + "”" + (ahead > 0 ? ", with " + ahead + " more ahead" : "") + ".";
}

function quiet(title, text) {
  return el("div", { class: "quiet" }, el("img", { src: "/cat.svg", alt: "" }), el("h2", { text: title }), text ? el("p", { text }) : null);
}

// ------------------------------------------------------------------------------ theme

const THEMES = { auto: "◐ Auto", light: "☀ Light", dark: "☾ Dark" };
let theme = localStorage.getItem(THEME_KEY) || "auto";
function applyTheme() {
  if (theme === "auto") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
  $("theme").textContent = THEMES[theme];
}
$("theme").addEventListener("click", () => {
  const order = Object.keys(THEMES);
  theme = order[(order.indexOf(theme) + 1) % order.length];
  localStorage.setItem(THEME_KEY, theme);
  applyTheme();
});
applyTheme();

// ------------------------------------------------------------------------------ views

function setView(v) {
  view = v;
  $("monitor").hidden = v !== "monitor";
  $("setup").hidden = v !== "setup";
  $("discover").hidden = v !== "discover";
  for (const b of document.querySelectorAll("#views button")) b.setAttribute("aria-pressed", String(b.dataset.view === v));
  window.scrollTo(0, 0);
}

for (const b of document.querySelectorAll("#views button")) {
  b.addEventListener("click", async () => {
    if (view === "setup" && !(await leaveOk())) return;
    setView(b.dataset.view);
    refresh();
  });
}

// The cat goes back to the dashboard of every project, starting it if it isn't running.
$("home").addEventListener("click", async (e) => {
  if (e.metaKey || e.ctrlKey || e.shiftKey || e.button === 1) return;
  e.preventDefault();
  if (view === "setup" && !(await leaveOk())) return;
  const home = $("home");
  home.classList.add("busy");
  try {
    const { url } = await api("/api/dashboard");
    location.href = url;
  } catch (err) {
    home.classList.remove("busy");
    notice("Couldn't open the dashboard of all projects: " + err.message + ". Run `lumo hunt` to open it.");
    setView("monitor");
    refresh();
  }
});

$("setup-btn").addEventListener("click", () => {
  if (last && !last.setup) {
    notice("This page can't reach your MCP servers. Run `lumo hunt setup` in the project to set the hunt up.");
    return;
  }
  openSetup();
});

// ------------------------------------------------------------------------------ monitor

function renderHeader(s) {
  $("project").textContent = s.project || "";
  $("project").title = s.root || "";
  const status = $("status");
  status.className = "badge" + (s.running ? " on" : "");
  fill(status, el("span", { class: "led" + (s.running ? " ok" : "") }), s.running ? "Hunting" : "Stopped");
  status.title = s.running ? "pid " + s.running : "Not running. `lumo hunt start` starts it.";
  $("setup-btn").textContent = s.configured ? "Setup" : "Set up";
  if (view !== "monitor") return;
  if (s.config_error) notice("hunt.json: " + s.config_error);
  else if (!token) notice("No token. Open the link `lumo hunt status` prints.");
  else if (s.configured && !s.trusted) notice("hunt.json has changed since it was trusted, so the hunt won't use it. Review it, then run `lumo trust`.");
  else if (s.env_error && !s.running) notice("In hunt.json, " + s.env_error + ". Paste it under Setup › Alerts, or export it before `lumo hunt start`: the hunt won't start without it.");
  else notice(null);
}

function renderHero(s) {
  const hero = $("empty-hero");
  hero.hidden = s.configured;
  $("board").hidden = !s.configured;
  $("sources-panel").hidden = !s.configured;
  $("stats").hidden = !s.configured;
  if (s.configured) return;
  fill(hero,
    el(
      "section",
      { class: "panel hero" },
      el("img", { src: "/cat.svg", alt: "" }),
      el(
        "div",
        {},
        el("p", { class: "kicker", text: "Hunt" }),
        el("h1", {}, "Nothing's being ", el("em", { text: "watched" }), " yet"),
        el("p", {
          class: "lede",
          text:
            "A hunt polls your error tracker, logs, alerts and tickets through your MCP servers, " +
            "has Lumo triage what changed against this code, and tells you when something needs you.",
        }),
        s.setup
          ? el("button", { class: "pixel-btn", type: "button", text: "Set up the hunt", onclick: openSetup })
          : el("p", {}, "Run ", el("code", { text: "lumo hunt setup" }), " in the project to set it up."),
      ),
    ),
  );
}

function stat(label, value, sub, cls) {
  return el("div", { class: "panel stat" }, el("div", { class: "label", text: label }), el("div", { class: "value " + (cls || ""), text: value }), el("div", { class: "sub", text: sub }));
}

function renderStats(s) {
  const open = problems(s).filter((i) => i.status === "open");
  const count = (sev) => open.filter((i) => i.severity === sev).length;
  const bySeverity = ["critical", "warning"].filter(count).map((sev) => count(sev) + " " + sev);
  const st = s.stats || { fixes: {} };
  const f = st.fixes;
  const running = ((s.desk && s.desk.fixing) || []).length;
  const fixSub = f.attempts ? [plural(f.attempts, "try", "tries"), f.failed ? f.failed + " failed" : null, running ? running + " running" : null] : [running ? "1 running" : "none tried yet"];
  fill($("stats"),
    stat("Open", String(open.length), bySeverity.join(" · ") || "nothing urgent", count("critical") ? "crit" : ""),
    stat("Merge requests", String(f.opened || 0), fixSub.filter(Boolean).join(" · ")),
    stat("Incidents", String(st.incidents || 0), "from " + plural(st.polls || 0, "poll") + ", " + (st.triaged || 0) + " triaged"),
  );
}

const DAY = 24 * 60 * 60 * 1000;
const ACTIVITY_KEY = "lumo-hunt-activity";
// A fix's status, its field in stats.fixes, its label and its colour.
const OUTCOMES = [
  ["proposed", "opened", "MR opened", "ok"],
  ["existing", "existing", "MR already open", "ok-2"],
  ["prepared", "prepared", "prepared", "info"],
  ["declined", "declined", "declined", "dim"],
  ["failed", "failed", "failed", "bad"],
];

// The last two weeks, a day per column, and how fixes have ended.
function renderActivity(s) {
  const box = $("activity");
  const st = s.stats;
  box.hidden = !st || !st.incidents;
  if (box.hidden) return;
  const r = st.recent;
  const tomorrow = new Date(s.now);
  tomorrow.setHours(24, 0, 0, 0);
  const days = 14;
  const dayOf = (at) => days - 1 - Math.floor((tomorrow - at) / DAY);
  const cols = Array.from({ length: days }, () => ({ found: 0, alerted: 0, fixes: [] }));
  for (const at of r.found) if (dayOf(at) >= 0) cols[dayOf(at)].found++;
  for (const at of r.alerted) if (dayOf(at) >= 0) cols[dayOf(at)].alerted++;
  for (const [at, status] of r.fixes) if (dayOf(at) >= 0) cols[dayOf(at)].fixes.push(status);
  const max = Math.max(1, ...cols.map((c) => c.found + c.fixes.length));
  const tone = Object.fromEntries(OUTCOMES.map(([k, , , t]) => [k, t]));
  const f = st.fixes;
  const opened = r.fixes.filter(([, x]) => x === "proposed").length;
  const summary = [(r.found.length === 1 ? "incident" : "incidents") + " found", plural(r.alerted.length, "alert"), plural(r.fixes.length, "fix try", "fix tries"), plural(opened, "MR") + " opened"].join(" · ");
  const worked = f.opened + f.existing + f.prepared;

  if (!box.dataset.wired) {
    box.dataset.wired = "1";
    box.open = localStorage.getItem(ACTIVITY_KEY) === "open";
    box.addEventListener("toggle", () => localStorage.setItem(ACTIVITY_KEY, box.open ? "open" : "closed"));
  }
  const day = (n) => new Date(tomorrow - (days - n) * DAY).toLocaleDateString(undefined, { month: "short", day: "numeric" });
  fill(box,
    el(
      "summary",
      { title: "The last two weeks day by day, and how fixes ended" },
      el("span", { class: "label act-title", text: "Last 14 days" }),
      el("span", { class: "value", text: String(r.found.length) }),
      el("span", { class: "sub act-sum", text: summary }),
    ),
    el(
      "div",
      { class: "act-body" },
      el(
        "div",
        { class: "chart", role: "img", "aria-label": "Incidents found and fixes tried per day, for the last 14 days" },
        ...cols.map((c, n) =>
          el(
            "div",
            { class: "col", title: day(n) + ": " + plural(c.found, "found", "found") + ", " + plural(c.alerted, "alert") + ", " + plural(c.fixes.length, "fix try", "fix tries") },
            el(
              "div",
              { class: "bars" },
              ...c.fixes.map((x) => el("i", { class: "fix " + tone[x], style: { height: 100 / max + "%" } })),
              c.found ? el("i", { class: "found", style: { height: (100 * c.found) / max + "%" } }) : null,
            ),
            el("span", { class: "d", text: n === 0 || n === days - 1 || n === 7 ? day(n) : "" }),
          ),
        ),
      ),
      el(
        "div",
        { class: "outcomes" },
        el("div", { class: "legend" }, el("span", {}, el("i", { class: "key found" }), "found"), el("span", {}, el("i", { class: "key fix ok" }), "fix tried, by how it ended")),
        el("p", { class: "act-head" }, f.attempts ? plural(f.attempts, "fix try", "fix tries") + " since " + when(st.since) + ", " + Math.round((100 * worked) / f.attempts) + "% ended in a change" : "No fixes tried yet."),
        f.attempts
          ? el("div", { class: "meter" }, ...OUTCOMES.filter(([, n]) => f[n]).map(([, n, label, t]) => el("i", { class: t, style: { flexGrow: f[n] }, title: f[n] + " " + label })))
          : null,
        el("ul", { class: "tally" }, ...OUTCOMES.map(([, n, label, t]) => el("li", {}, el("i", { class: "key " + t }), el("b", { text: String(f[n] || 0) }), " " + label))),
        el("p", { class: "hint", text: plural(st.alerts, "alert") + " sent · " + st.resolved + " resolved · " + plural(st.polls, "poll") + ", " + st.triaged + " read by triage (the rest were unchanged)" }),
      ),
    ),
  );
}

// ------------------------------------------------------------------------------ timeline

const HOUR = 60 * 60 * 1000;
// Bar widths to pick from: the smallest that keeps the chart to about 60 bars.
const BAR_SIZES = [HOUR, 3 * HOUR, 6 * HOUR, 12 * HOUR, DAY, 7 * DAY];
const RANGES = [["24h", DAY], ["7d", 7 * DAY], ["30d", 30 * DAY]];
const SVG_NS = "http://www.w3.org/2000/svg";
const CHART_H = 46;
// The slider under the bars: a track with a knob at each end of the picked range.
const SLIDER_H = 18;
const KNOB_R = 5;
const GRAB = 8;

// The time range the reader has picked on the chart: `to` is null while it runs up to now, so it
// keeps following the clock. Null when nothing is picked.
let range = null;
let brushing = false;

function inRange(i) {
  return !range || (i.first_seen >= range.from && (range.to === null || i.first_seen <= range.to));
}

function svgEl(tag, attrs, ...children) {
  const n = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs || {})) n.setAttribute(k, String(v));
  n.append(...children.filter(Boolean));
  return n;
}

function setRange(r) {
  range = r;
  if (last) {
    renderTimeline(last);
    renderIncidents(last);
  }
}

// A small chart of incidents by when they were first seen, stacked by severity, over a slider:
// drag on the bars or pull a knob to pick a range (drag its middle to move it, click outside it
// to clear it), and the incident list below follows.
function renderTimeline(s) {
  const box = $("timeline");
  const all = problems(s).filter(fromSource);
  box.hidden = !all.length;
  // Redrawing would cut a drag short.
  if (box.hidden || brushing) return;

  const first = Math.min(...all.map((i) => i.first_seen));
  const size = BAR_SIZES.find((b) => Math.max(s.now - first, HOUR) / b <= 60) || 7 * DAY;
  const t0 = Math.floor(first / size) * size;
  const t1 = Math.ceil((s.now + 1) / size) * size;
  const n = Math.round((t1 - t0) / size);
  const W = Math.max(200, box.clientWidth - 2 * KNOB_R);
  const H = CHART_H + SLIDER_H;
  const x = (t) => ((t - t0) / (t1 - t0)) * W;
  const timeAt = (px) => t0 + (px / W) * (t1 - t0);

  const bins = Array.from({ length: n }, () => ({ critical: 0, warning: 0, info: 0 }));
  for (const i of all) bins[Math.min(n - 1, Math.floor((i.first_seen - t0) / size))][i.severity]++;
  const tall = Math.max(1, ...bins.map((b) => b.critical + b.warning + b.info));
  const withTime = size < DAY;
  const fmt = (t) => new Date(t).toLocaleString(undefined, withTime ? { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" } : { month: "short", day: "numeric" });
  const bw = W / n;

  const bars = bins.map((b, k) => {
    let y = CHART_H;
    const parts = ["critical", "warning", "info"].filter((sev) => b[sev]).map((sev) => {
      const h = (b[sev] / tall) * (CHART_H - 2);
      y -= h;
      return svgEl("rect", { class: "tl-bar " + sev, x: k * bw + 0.5, y, width: Math.max(1, bw - 1), height: h });
    });
    const total = b.critical + b.warning + b.info;
    return svgEl("g", { class: "tl-bin" }, svgEl("title", {}, total ? fmt(t0 + k * size) + ": " + ["critical", "warning", "info"].filter((sev) => b[sev]).map((sev) => b[sev] + " " + sev).join(", ") : ""), ...parts);
  });

  const trackY = CHART_H + SLIDER_H / 2 + 1;
  const picked = svgEl("line", { class: "tl-picked", y1: trackY, y2: trackY });
  const left = svgEl("circle", { class: "tl-knob", cy: trackY, r: KNOB_R });
  const right = svgEl("circle", { class: "tl-knob", cy: trackY, r: KNOB_R });
  const chart = svgEl(
    "svg",
    { class: "tl-chart", viewBox: `${-KNOB_R} 0 ${W + 2 * KNOB_R} ${H}`, width: "100%", height: H, role: "img", "aria-label": "Incidents over time, by when each was first seen. Drag on the bars or the slider's knobs to show only a time range." },
    ...bars,
    svgEl("line", { class: "tl-track", x1: 0, x2: W, y1: trackY, y2: trackY }),
    picked,
    left,
    right,
  );
  const from = el("span");
  const to = el("span");
  const caption = el("span", { class: "tl-caption" });
  const clear = el("button", { class: "ghost-btn small", type: "button", text: "All", title: "Every incident, whenever it was first seen", onclick: () => setRange(null) });

  // The pixel span of the picked range, or null; the knobs sit at the ends when nothing is picked.
  const clamp = (px) => Math.min(W, Math.max(0, px));
  const span = () => (range ? [clamp(x(range.from)), clamp(x(range.to === null ? s.now : range.to))] : null);
  const knobs = () => span() || [0, W];
  const paint = () => {
    const [a, b] = knobs();
    left.setAttribute("cx", a);
    right.setAttribute("cx", b);
    picked.setAttribute("x1", a);
    picked.setAttribute("x2", b);
    bars.forEach((g, k) => {
      const start = t0 + k * size;
      g.classList.toggle("out", !!range && (start + size <= range.from || (range.to !== null && start > range.to)));
    });
    from.textContent = fmt(range ? range.from : first);
    to.textContent = range && range.to !== null ? fmt(range.to) : "now";
    clear.hidden = !range;
    caption.textContent = range ? `${all.filter(inRange).length} of ${plural(all.length, "incident")}` : plural(all.length, "incident");
  };

  let frame = 0;
  chart.addEventListener("pointerdown", (e) => {
    const rect = chart.getBoundingClientRect();
    const px = (ev) => clamp(((ev.clientX - rect.left) * (W + 2 * KNOB_R)) / rect.width - KNOB_R);
    const start = px(e);
    const sp = span();
    const ks = knobs();
    let mode = "new";
    if (Math.abs(start - ks[0]) <= GRAB && start <= ks[1]) mode = "left";
    else if (Math.abs(start - ks[1]) <= GRAB) mode = "right";
    else if (sp && start > sp[0] && start < sp[1]) mode = "move";
    const was = [...ks];
    brushing = true;
    chart.setPointerCapture(e.pointerId);
    let moved = false;
    const set = (a, b) => {
      [a, b] = [Math.min(a, b), Math.max(a, b)];
      const toNow = b >= x(s.now) - 1;
      range = a <= 0 && toNow ? null : { from: timeAt(a), to: toNow ? null : timeAt(b) };
      paint();
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => renderIncidents(last));
    };
    const move = (ev) => {
      const here = px(ev);
      if (Math.abs(here - start) > 3) moved = true;
      if (!moved) return;
      if (mode === "new") set(start, here);
      else if (mode === "left") set(here, was[1]);
      else if (mode === "right") set(was[0], here);
      else {
        const d = Math.min(W - was[1], Math.max(-was[0], here - start));
        set(was[0] + d, was[1] + d);
      }
    };
    const done = () => {
      chart.removeEventListener("pointermove", move);
      chart.removeEventListener("pointerup", done);
      chart.removeEventListener("pointercancel", done);
      brushing = false;
      // A click that didn't drag clears the range, unless it was on the range itself.
      if (!moved && (mode === "new" || mode === "move")) range = null;
      if (range && span() && span()[1] - span()[0] < 4) range = null;
      renderTimeline(last);
      renderIncidents(last);
    };
    chart.addEventListener("pointermove", move);
    chart.addEventListener("pointerup", done);
    chart.addEventListener("pointercancel", done);
  });
  chart.addEventListener("pointermove", (e) => {
    if (brushing) return;
    const sp = span();
    const ks = knobs();
    const rect = chart.getBoundingClientRect();
    const here = ((e.clientX - rect.left) * (W + 2 * KNOB_R)) / rect.width - KNOB_R;
    chart.style.cursor = Math.abs(here - ks[0]) <= GRAB || Math.abs(here - ks[1]) <= GRAB ? "ew-resize" : sp && here > sp[0] && here < sp[1] ? "grab" : "crosshair";
  });

  fill(box,
    chart,
    el("div", { class: "tl-ends" }, from, to),
    el(
      "div",
      { class: "tl-foot" },
      caption,
      ...RANGES.map(([label, ms]) => el("button", { class: "ghost-btn small", type: "button", text: label, title: "Only the last " + label, onclick: () => setRange({ from: s.now - ms, to: null }) })),
      clear,
    ),
  );
  paint();
}

let resizeFrame = 0;
window.addEventListener("resize", () => {
  cancelAnimationFrame(resizeFrame);
  resizeFrame = requestAnimationFrame(() => last && renderTimeline(last));
});

// Pixel logos for the usual sources, 12×12, matched against the MCP server's name. `.` is
// transparent; `k` follows the text colour.
const LOGOS = {
  sentry: {
    colours: { s: "#6c5fc7" },
    rows: [
      "............",
      ".....##.....",
      "....####....",
      "...##..##...",
      "..##.##.##..",
      "..#.####.#..",
      ".##.#..#.##.",
      ".#.##..##.#.",
      "##.#....#.##",
      "#..#....#..#",
      "#.##....##.#",
      "###......###",
    ].map((r) => r.replaceAll("#", "s")),
  },
  grafana: {
    colours: { o: "#f46800", y: "#fbca0a" },
    rows: [
      "...o.oo.o...",
      "..oooooooo..",
      ".ooo....ooo.",
      "ooo..yy..ooo",
      ".o..y..y..o.",
      "oo.y..y.y.oo",
      "oo.y.yy.y.oo",
      ".o..y...y.o.",
      "ooo..yyy.ooo",
      ".ooo....ooo.",
      "..oooooooo..",
      "...o.oo.o...",
    ],
  },
  gitlab: {
    colours: { d: "#e24329", m: "#fc6d26", l: "#fca326" },
    rows: [
      "............",
      ".d........d.",
      ".dd......dd.",
      ".ddd....ddd.",
      "lmddddddddml",
      "llmddddddmll",
      ".llmddddmll.",
      "..llmddmll..",
      "...llmmll...",
      "....lmml....",
      ".....mm.....",
      "............",
    ],
  },
  github: {
    colours: { k: "currentColor" },
    rows: [
      "...kkkkkk...",
      ".kkkkkkkkkk.",
      ".kk.kkkk.kk.",
      "kk........kk",
      "kk........kk",
      "k..........k",
      "k..........k",
      "kk........kk",
      ".kk......kk.",
      ".kkk....kkk.",
      "..kk....kk..",
      "...k....k...",
    ],
  },
  jira: {
    colours: { b: "#2684ff", c: "#0052cc" },
    rows: [
      "......b.....",
      ".....bbb....",
      "....bb.bb...",
      "...bb.c.bb..",
      "..bb.ccc.bb.",
      ".bb.cc.cc.bb",
      "..bb.ccc.bb.",
      "...bb.c.bb..",
      "....bb.bb...",
      ".....bbb....",
      "......b.....",
      "............",
    ],
  },
  linear: {
    colours: { v: "#5e6ad2" },
    rows: ["...vvvvvv...", ".vvvvvvvvvv.", ".vvvvvvvvvv.", "vvvvvvvvvvvv", "vvvvvvvvvvvv", "vvvvvvvvvvvv", "vvvvvvvvvvvv", "vvvvvvvvvvvv", "vvvvvvvvvvvv", ".vvvvvvvvvv.", ".vvvvvvvvvv.", "...vvvvvv..."]
      .map((r, y) => [...r].map((c, x) => ([2, 5, 8].includes(y - x) ? "." : c)).join("")),
  },
  slack: {
    colours: { b: "#36c5f0", g: "#2eb67d", y: "#ecb22e", r: "#e01e5a" },
    rows: [
      "...bb..gg...",
      "...bb..gg...",
      "...bb.......",
      "bb.bb..ggggg",
      "bb.bb..ggggg",
      "............",
      "............",
      "rrrrr..yy.yy",
      "rrrrr..yy.yy",
      ".......yy...",
      "...rr..yy...",
      "...rr..yy...",
    ],
  },
};

// Any other server: a plug.
const PLUG = {
  colours: { k: "currentColor" },
  rows: [
    "............",
    "...k....k...",
    "...k....k...",
    "..kkkkkkkk..",
    "..k......k..",
    "..k......k..",
    "..k......k..",
    "...k....k...",
    "....kkkk....",
    ".....kk.....",
    ".....kk.....",
    "............",
  ],
};

// The sources panel shows a line per server until the reader opens it, and remembers which.
const SOURCES_KEY = "lumo-hunt-sources";
let sourcesOpen = localStorage.getItem(SOURCES_KEY) === "open";

function showSources(open) {
  sourcesOpen = open;
  localStorage.setItem(SOURCES_KEY, open ? "open" : "closed");
  $("sources-panel").classList.toggle("collapsed", !open);
  const toggle = $("sources-toggle");
  toggle.textContent = open ? "Hide details" : "Show details";
  toggle.setAttribute("aria-expanded", String(open));
}
$("sources-toggle").addEventListener("click", () => showSources(!sourcesOpen));
showSources(sourcesOpen);

// The incidents can be narrowed to one server's sources, or to one source: { label, server, names }.
let from = null;
const serverOf = (s, name) => (s.sources.find((x) => x.name === name) || {}).server || "";
const fromSource = (i) => !from || (i.sources || [i.source]).some((n) => from.names.has(n));

function pickSource(next) {
  from = next && !(from && from.label === next.label) ? next : null;
  if (!last) return;
  renderSources(last);
  renderTimeline(last);
  renderIncidents(last);
}

// The server's pixel logo, `size` pixels square.
function logo(server, size = 24) {
  const name = (server || "").toLowerCase();
  const key = Object.keys(LOGOS).find((k) => name.includes(k));
  const { colours, rows } = key ? LOGOS[key] : PLUG;
  return svgEl(
    "svg",
    { class: "src-logo", viewBox: "0 0 12 12", width: size, height: size, "shape-rendering": "crispEdges", "aria-hidden": "true" },
    ...rows.flatMap((row, y) => [...row].map((c, x) => (colours[c] ? svgEl("rect", { x, y, width: 1.02, height: 1.02, fill: colours[c] }) : null))),
  );
}

// Sources grouped by the MCP server they poll, each group under the server's logo and how its
// sources are doing.
function renderSources(s) {
  $("alerts-line").textContent = "Alerts: " + (s.channels && s.channels.length ? s.channels.join(", ") : "the log only") + (s.notify ? ", " + s.notify + " and up" : "");
  const list = $("sources");
  if (!s.sources.length) {
    fill(list, el("li", { class: "empty-row", text: "No sources in .lumo/hunt.json." }));
    return;
  }
  const groups = new Map();
  for (const src of s.sources) {
    if (!groups.has(src.server)) groups.set(src.server, []);
    groups.get(src.server).push(src);
  }
  const open = (names) => s.incidents.filter((i) => i.status === "open" && names.includes(i.source)).length;
  $("sources").classList.toggle("picking", !!from);
  const row = (src) => {
    const led = src.failures >= 3 ? "err" : src.failures ? "warn" : src.polled_at ? "ok" : "idle";
    const next = src.polled_at && src.interval_ms ? inFuture(src.polled_at + src.interval_ms - s.now) : "waiting";
    const label = src.name;
    return el(
      "li",
      {
        class: from && from.label === label ? "picked" : "",
        title: "Show only the incidents from " + src.name,
        onclick: (e) => e.target.closest("button") || pickSource({ label, server: src.server, names: new Set([src.name]) }),
      },
      el("span", { class: "led " + led }),
      el("span", { class: "name", text: src.name, title: src.name }),
      el("span", { class: "when", text: src.polled_at ? ago(src.polled_at, s.now) : "not polled yet", title: src.polled_at ? "Next poll " + next : "" }),
      el("span", { class: "meta" }, src.tool + " · " + every(src.interval_ms), s.desk ? pollButton(src.name) : null),
      src.failures ? el("span", { class: "fail", text: plural(src.failures, "failed poll") + " in a row" }) : null,
    );
  };
  fill(list,
    ...[...groups].map(([server, srcs]) => {
      const failing = srcs.filter((x) => x.failures >= 3).length;
      const retrying = srcs.filter((x) => x.failures && x.failures < 3).length;
      const health = failing ? failing + " failing" : retrying ? retrying + " retrying" : srcs.some((x) => x.polled_at) ? "all answering" : "not polled yet";
      const names = srcs.map((x) => x.name);
      const picked = from && (from.label === server || names.includes(from.label));
      return el(
        "li",
        { class: "src-group" + (picked ? " picked" : "") },
        el(
          "button",
          {
            class: "src-head",
            type: "button",
            "aria-pressed": String(!!from && from.label === server),
            title: "Show only the incidents from " + server,
            onclick: () => pickSource({ label: server, server, names: new Set(names) }),
          },
          logo(server),
          el(
            "span",
            { class: "src-title" },
            el("span", { class: "src-server", text: server }),
            el(
              "span",
              { class: "src-health" + (failing ? " err" : retrying ? " warn" : "") },
              // Each part stays whole; a narrow column wraps between them, not into its neighbour.
              ...[plural(open(names), "open incident"), plural(srcs.length, "source"), health].flatMap((t, k) => [k ? " · " : null, el("span", { class: "part", text: t })]),
            ),
          ),
        ),
        el("ul", { class: "src-list" }, ...srcs.map(row)),
      );
    }),
  );
}

const polling = new Set();

function pollButton(name) {
  const busy = polling.has(name);
  return el("button", {
    class: "link-btn",
    type: "button",
    text: busy ? "polling…" : "poll now",
    disabled: busy,
    title: "Poll this source and triage what it returns, without waiting for its turn",
    onclick: async () => {
      polling.add(name);
      if (last) renderSources(last);
      try {
        await api("/api/poll", { source: name });
      } catch (e) {
        notice(e.message);
      }
      setTimeout(() => {
        polling.delete(name);
        refresh();
      }, 4000);
    },
  });
}

// The fixes running now, with their latest steps, and the ones queued.
function renderFixing(s) {
  const box = $("fixing");
  const fixing = (s.desk && s.desk.fixing) || [];
  const queued = (s.desk && s.desk.queued) || [];
  box.hidden = !fixing.length && !queued.length;
  const title = (key) => (s.incidents.find((i) => i.key === key) || {}).title || key;
  const link = (key) => el("button", { class: "link-btn", type: "button", text: cut(title(key), 70), title: key, onclick: () => select(key) });
  fill(box,
    ...fixing.map((p) =>
      el(
        "div",
        { class: "panel fix-run" },
        el(
          "div",
          { class: "ask-head" },
          el("span", { class: "chip accent blink", text: "fixing" }),
          link(p.key),
          el("span", { class: "mono hint", text: p.repo + (p.branch ? " · " + p.branch : "") }),
          p.resumed ? el("span", { class: "chip outline", text: "carrying on" }) : null,
          el("span", { class: "hint", text: "started " + ago(p.started, s.now) }),
        ),
        progressBox(p, 6),
      ),
    ),
    queued.length ? el("p", { class: "hint queued" }, "Queued next: ", ...queued.flatMap((k, n) => [n ? ", " : "", link(k)])) : null,
  );
}

// A running fix's latest `max` steps, newest last.
function progressBox(p, max) {
  const steps = p.steps.slice(-max);
  if (!steps.length) return el("p", { class: "hint", text: "Getting a checkout ready…" });
  const time = (ms) => new Date(ms).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  return el(
    "ol",
    { class: "fix-steps" },
    ...steps.map((st, n) => el("li", { class: n === steps.length - 1 ? "now" : "" }, el("span", { class: "t", text: time(st.at) }), el("span", { class: "s", text: tidyStep(st.text, p.tree) }))),
  );
}

// A step as people read it: the checkout's long path is just "the checkout", `cd` into it is
// implied, and a shell command reads like one.
function tidyStep(text, tree) {
  let s = text;
  if (tree) {
    s = s.split("cd " + tree + " && ").join("").split("cd '" + tree + "' && ").join("");
    s = s.split(tree + "/").join("").split(tree).join("‹checkout›");
  }
  return s
    .replace(/^bash__run /, "$ ")
    .replace(/^filesystem__fs_(\w+) /, (_, v) => v + " ")
    .replace(/^fix__(\w+) /, (_, v) => v + ": ");
}

// What a fix changed, as a diff: one fold per file with its +/- counts, opened when it's small.
function changesBox(i) {
  const box = el("div", { class: "changes" }, el("p", { class: "hint", text: "Loading what changed…" }));
  api("/api/changes?key=" + encodeURIComponent(i.key))
    .then((c) => fill(box, ...renderChanges(c)))
    .catch((e) => fill(box, el("p", { class: "hint", text: "Couldn't load the changes: " + e.message })));
  return box;
}

function renderChanges(c) {
  if (c.error) return [el("p", { class: "hint", text: "Couldn't read the changes: " + c.error })];
  const files = [];
  for (const line of (c.diff || "").split("\n")) {
    const m = line.match(/^diff --git a\/(.*?) b\/(.*)$/);
    if (m) {
      files.push({ path: m[2], lines: [], add: 0, del: 0, isNew: false });
      continue;
    }
    const f = files[files.length - 1];
    if (!f) continue;
    if (line.startsWith("new file")) f.isNew = true;
    if (line.startsWith("+++") || line.startsWith("---") || line.startsWith("index ") || line.startsWith("new file") || line.startsWith("similarity") || line.startsWith("rename ") || line.startsWith("deleted file")) continue;
    if (line.startsWith("+")) f.add++;
    else if (line.startsWith("-")) f.del++;
    f.lines.push(line);
  }
  if (!files.length) return [el("p", { class: "hint", text: c.live ? "No changes yet." : "No changes on the branch." })];
  const add = files.reduce((n, f) => n + f.add, 0);
  const del = files.reduce((n, f) => n + f.del, 0);
  const small = add + del <= 120;
  return [
    el("p", { class: "changes-head" },
      el("b", { text: plural(files.length, "file") + " changed" }), " ",
      el("span", { class: "plus", text: "+" + add }), " ", el("span", { class: "minus", text: "−" + del }),
      el("span", { class: "hint", text: " · against " + c.base + (c.live ? ", live from the checkout" : ", on " + c.branch) }),
    ),
    ...files.map((f) =>
      el(
        "details",
        { class: "change", open: small },
        el("summary", {}, el("code", { text: f.path }), f.isNew ? el("span", { class: "chip outline", text: "new" }) : null, " ", el("span", { class: "plus", text: "+" + f.add }), " ", el("span", { class: "minus", text: "−" + f.del })),
        el("pre", { class: "diff" }, f.lines.map((l) => el("span", { class: l.startsWith("@@") ? "hunk" : l.startsWith("+") ? "add" : l.startsWith("-") ? "del" : "ctx", text: l + "\n" }))),
      ),
    ),
    c.cut ? el("p", { class: "hint", text: "The diff is cut short here; the branch has the rest." }) : null,
  ];
}

// Calls the fix agent is waiting for someone to approve, and questions it's asked.
function renderAsks(s) {
  const box = $("asks");
  const waiting = (s.desk && s.desk.waiting) || [];
  box.hidden = !waiting.length;
  // A refresh mustn't wipe an answer being typed, or take the focus from it.
  const stamp = waiting.map((a) => a.id).join(",");
  if (stamp === box.dataset.stamp && box.contains(document.activeElement) && document.activeElement.tagName === "TEXTAREA") return;
  box.dataset.stamp = stamp;
  const typed = {};
  box.querySelectorAll("textarea[data-ask]").forEach((t) => (typed[t.dataset.ask] = t.value));
  fill(box,
    ...waiting.map((a) => {
      const title = (s.incidents.find((i) => i.key === a.key) || {}).title;
      const answer = (approve, text) => async () => {
        try {
          await api("/api/approve", { id: a.id, approve, text: text ? text() : "" });
        } catch (e) {
          notice(e.message);
        }
        refresh();
      };
      const fixFor = el("button", { class: "link-btn", type: "button", text: title ? cut(title, 70) : a.key, title: a.key, onclick: () => select(a.key) });
      if (a.question) {
        const reply = el("textarea", { class: "fix-note", rows: 3, placeholder: "Your answer", "data-ask": String(a.id) });
        reply.value = typed[a.id] || "";
        return el(
          "div",
          { class: "panel ask" },
          el(
            "div",
            { class: "ask-head" },
            el("span", { class: "chip warning", text: "question" }),
            el("span", {}, "The fix agent for ", fixFor, " is stuck and asks"),
            el("span", { class: "hint", text: "it carries on without an answer " + inFuture(a.until - s.now) }),
          ),
          el("pre", { class: "out", text: a.subject }),
          reply,
          el(
            "div",
            { class: "actions" },
            el("button", { class: "pixel-btn small", type: "button", text: "Send", onclick: answer(true, () => reply.value) }),
            el("button", { class: "pixel-btn ghost small", type: "button", text: "Skip", onclick: answer(false) }),
          ),
        );
      }
      return el(
        "div",
        { class: "panel ask" },
        el(
          "div",
          { class: "ask-head" },
          el("span", { class: "chip warning", text: "approve?" }),
          el("span", {}, "The fix agent for ", fixFor, " wants to run ", el("code", { text: a.tool })),
          el("span", { class: "hint", text: "refused " + inFuture(a.until - s.now) + " unless you answer" }),
        ),
        el("pre", { class: "out", text: a.subject }),
        a.why ? el("p", { class: "hint", text: "It needs approval because it " + a.why + "." }) : null,
        el(
          "div",
          { class: "actions" },
          el("button", { class: "pixel-btn small", type: "button", text: "Approve", onclick: answer(true) }),
          el("button", { class: "pixel-btn ghost small", type: "button", text: "Deny", onclick: answer(false) }),
        ),
      );
    }),
  );
}

// Where an incident's fix stands, counting what the running hunt is doing with it.
function fixState(s, i) {
  const desk = s.desk || {};
  if ((desk.waiting || []).some((a) => a.key === i.key)) return "asking";
  if (i.fix === "working" || (desk.fixing || []).some((p) => p.key === i.key)) return "working";
  if ((desk.queued || []).includes(i.key)) return "queued";
  return i.fix || null;
}

const FIX_CHIP = {
  asking: ["needs you", "warning"],
  working: ["fixing", "accent blink"],
  queued: ["queued", "outline"],
  proposed: ["MR open", "ok"],
  existing: ["MR open", "ok"],
  prepared: ["fix ready", "outline"],
  declined: ["no fix", "outline"],
  failed: ["fix failed", "bad"],
};

const sourceFailing = (i) => i.key.endsWith(":source-failing");

// Narrowing the list beyond its status: what wants a person, what has a fix, what went wrong.
const SHOWS = [
  ["all", "All", () => true, "Nothing here."],
  ["needs", "Needs you", (i, f) => i.status === "open" && (["asking", "failed", "proposed", "prepared"].includes(f) || sourceFailing(i) || (i.severity === "critical" && !f)), "Nothing needs you. Approvals, merge requests to review, failed fixes and unfixed critical incidents show here."],
  ["fixes", "Fixes", (i, f) => !!f, "No fixes here yet."],
  ["failed", "Failed", (i, f) => f === "failed" || sourceFailing(i), "Nothing failed."],
];
let show = "all";

// One row per problem: each group's lead with the incidents that are the same problem, at the
// worst severity of its open ones.
function problems(s) {
  const members = new Map();
  for (const i of s.incidents) if (i.same_as) members.set(i.same_as, [...(members.get(i.same_as) || []), i]);
  return s.incidents
    .filter((i) => !i.same_as)
    .map((lead) => {
      const also = members.get(lead.key) || [];
      const all = [lead, ...also];
      const open = all.filter((i) => i.status === "open");
      const severity = (open.length ? open : [lead]).map((i) => i.severity).sort((a, b) => SEVERITY_RANK[a] - SEVERITY_RANK[b])[0];
      return {
        ...lead,
        severity,
        last_seen: Math.max(...all.map((i) => i.last_seen)),
        fix: lead.fix || (also.find((i) => i.fix) || {}).fix || null,
        also,
        sources: [...new Set(all.map((i) => i.source))],
      };
    });
}

function renderIncidents(s) {
  const list = $("incidents");
  const inStatus = problems(s).filter((i) => (filter === "all" || i.status === filter) && inRange(i) && fromSource(i));
  const test = (name) => SHOWS.find(([n]) => n === name)[2];
  fill($("shows"),
    ...SHOWS.map(([name, label]) => {
      const n = inStatus.filter((i) => test(name)(i, fixState(s, i))).length;
      return el(
        "button",
        {
          type: "button",
          class: name === "needs" && n ? "attn" : "",
          "aria-pressed": String(show === name),
          onclick: () => {
            show = name;
            renderIncidents(s);
          },
        },
        label,
        name === "all" ? null : el("span", { class: "n", text: String(n) }),
      );
    }),
    from
      ? el("button", { type: "button", class: "from", title: "Show the incidents from every source", onclick: () => pickSource(null) }, logo(from.server, 12), from.label, el("span", { class: "x", text: "×" }))
      : null,
  );
  const shown = inStatus
    .filter((i) => test(show)(i, fixState(s, i)))
    .sort((a, b) => STATUS_RANK[a.status] - STATUS_RANK[b.status] || SEVERITY_RANK[a.severity] - SEVERITY_RANK[b.severity] || b.last_seen - a.last_seen);
  if (!shown.length) {
    const quietText = range && !inStatus.length ? "No incidents were first seen in that time range." : show !== "all" ? SHOWS.find(([n]) => n === show)[3] : filter === "open" ? "Nothing open. All quiet." : "Nothing " + (filter === "all" ? "yet" : filter) + ".";
    fill(list, el("li", { class: "empty-row", text: quietText }));
    return;
  }
  fill(list,
    ...shown.map((i) => {
      const chip = FIX_CHIP[fixState(s, i)];
      const shortKey = i.key.startsWith(i.source + ":") ? i.key.slice(i.source.length + 1) : i.key;
      return el(
        "li",
        { class: i.key === selected || i.also.some((x) => x.key === selected) ? "selected" : "", onclick: () => select(i.key), title: i.key },
        el(
          "span",
          { class: "meta" },
          el("span", { class: "chip sev " + i.severity, text: i.severity }),
          el("span", { class: "from-logo", title: i.sources.join(", ") }, ...[...new Set(i.sources.map((n) => serverOf(s, n)))].map((srv) => logo(srv, 12))),
          el("span", { class: "mono", text: shortKey }),
          i.also.length ? el("span", { class: "also", title: "The same problem as " + i.also.map((x) => x.key).join(", "), text: " +" + i.also.length }) : null,
          " · " + ago(i.last_seen, s.now),
          i.seen > 1 ? " · " + i.seen + "×" : "",
          i.status !== "open" && filter === "all" ? " · " + i.status : "",
          i.feedback ? el("span", { class: "notes", title: plural(i.feedback, "correction"), text: " · ✎" + i.feedback }) : null,
          chip ? el("span", { class: "chip fix " + chip[1], text: chip[0] }) : null,
          i.reply && REPLY_CHIP[i.reply] ? el("span", { class: "chip " + REPLY_CHIP[i.reply][1], text: REPLY_CHIP[i.reply][0] }) : null,
        ),
        el("span", { class: "title", text: i.title }),
      );
    }),
  );
}

function renderIdleDetail(s) {
  if (selected) return;
  const open = s.incidents.filter((i) => i.status === "open").length;
  fill($("detail"),
    open
      ? quiet("Pick an incident", "See what triage read and concluded, and tell it what it got wrong. It takes that into account from then on.")
      : quiet("All quiet", "Lumo is watching " + plural(s.sources.length, "source") + ". You'll hear about anything at " + (s.notify || "warning") + " or above."),
    s.incidents.length
      ? el(
          "div",
          { class: "afresh" },
          el("button", { class: "ghost-btn small", type: "button", text: "Clear all incidents", onclick: () => clearAll(s.incidents.length) }),
          el("p", { class: "hint", text: "Start afresh: the next poll of each source finds what's still there, without alerting about it again." }),
        )
      : null,
  );
}

async function clearAll(n) {
  if (!(await ask("Clear " + plural(n, "incident") + "?", "Their history, feedback and fix records go too.", "Clear all"))) return;
  try {
    await api("/api/clear", {});
    selected = null;
    await refresh();
  } catch (e) {
    notice(e.message);
  }
}

// What the open incident's page depends on, to redraw it when that changes.
function detailStamp(s, key) {
  const i = s && s.incidents.find((x) => x.key === key);
  const desk = (s && s.desk) || {};
  const p = (desk.fixing || []).find((f) => f.key === key);
  return JSON.stringify([i && i.fix, i && i.seen, (desk.queued || []).includes(key), (desk.waiting || []).filter((a) => a.key === key).length, p && p.steps.length && p.steps[p.steps.length - 1]]);
}

// The stamp of the incident page as last drawn, and the incident it was drawn for.
let drawnStamp = null;
let drawnKey = null;

// Whether the reader has text selected in the incident page: redrawing would drop the selection.
function readingDetail() {
  const sel = window.getSelection();
  return !!sel && !sel.isCollapsed && $("detail").contains(sel.anchorNode);
}

// What the reader has done in the incident page, so that redrawing the same incident (a fix made
// progress, say) leaves it as it was: folds they opened, how far they scrolled, a feedback note
// they're typing.
function paneState() {
  const box = $("detail");
  const st = { folds: {}, outs: [], page: window.scrollY, box: box.scrollTop };
  for (const d of box.querySelectorAll("details")) {
    const title = d.querySelector(".fold-title") || d.querySelector("summary");
    if (title) st.folds[title.textContent] = d.open;
  }
  for (const pre of box.querySelectorAll("pre.out")) st.outs.push(pre.scrollTop);
  const form = box.querySelector("form.box");
  if (form) {
    st.verdict = form.querySelector("input[name=verdict]:checked")?.value;
    st.note = form.querySelector("textarea")?.value;
    st.severity = form.querySelector("select")?.value;
  }
  const a = document.activeElement;
  if (a && box.contains(a) && a.name) st.focus = a.name;
  return st;
}

function restorePane(st) {
  const box = $("detail");
  for (const d of box.querySelectorAll("details")) {
    const title = d.querySelector(".fold-title") || d.querySelector("summary");
    if (title && title.textContent in st.folds) d.open = st.folds[title.textContent];
  }
  box.querySelectorAll("pre.out").forEach((pre, n) => {
    if (st.outs[n]) pre.scrollTop = st.outs[n];
  });
  const form = box.querySelector("form.box");
  if (form) {
    if (st.verdict) {
      const radio = form.querySelector(`input[name=verdict][value="${st.verdict}"]`);
      if (radio) {
        radio.checked = true;
        radio.dispatchEvent(new Event("change"));
      }
    }
    if (st.severity) form.querySelector("select").value = st.severity;
    if (st.note) form.querySelector("textarea").value = st.note;
  }
  if (st.focus) {
    const f = box.querySelector(`[name="${st.focus}"]`);
    if (f) {
      f.focus();
      if (f.setSelectionRange && f.value) f.setSelectionRange(f.value.length, f.value.length);
    }
  }
  box.scrollTop = st.box;
  window.scrollTo(window.scrollX, st.page);
}

async function refresh() {
  try {
    last = await api("/api/state");
    renderHeader(last);
    renderHero(last);
    $("views").hidden = !(last.configured && last.discover);
    if (view === "discover" && !last.discover) setView("monitor");
    if (view === "discover") renderDiscover(last);
    if (last.configured) {
      renderAsks(last);
      renderFixing(last);
      if (selected && drawnStamp !== detailStamp(last, selected) && !readingDetail()) select(selected);
      renderStats(last);
      renderTimeline(last);
      renderActivity(last);
      renderSources(last);
      renderIncidents(last);
      renderIdleDetail(last);
    }
  } catch (e) {
    notice(e.message);
  }
}

// `fresh` draws it from scratch, after the reader did something that answers what they'd typed.
async function select(key, fresh = false) {
  selected = key;
  drawnStamp = detailStamp(last, key);
  if (last) renderIncidents(last);
  try {
    const d = await api("/api/incident?key=" + encodeURIComponent(key));
    const keep = !fresh && drawnKey === key ? paneState() : null;
    renderDetail(d);
    drawnKey = key;
    if (keep) restorePane(keep);
  } catch (e) {
    fill($("detail"), quiet("Couldn't load it", e.message));
  }
}

async function act(path, body) {
  try {
    await api(path, body);
    await refresh();
    await select(body.key, true);
  } catch (e) {
    notice(e.message);
  }
}

function feedbackForm(i) {
  const severity = el("select", { name: "severity", value: i.severity }, ...["info", "warning", "critical"].map((s) => el("option", { value: s, text: s })));
  const severityRow = el("div", { class: "field", hidden: true }, el("label", { text: "It should be" }), severity);
  const note = el("textarea", {
    name: "note",
    placeholder: "Why? Triage reads this next time, e.g. “the nightly job always times out once”.",
  });
  // The note and the button only once a verdict is picked: most visits don't leave one.
  const rest = el("div", { class: "box-rest", hidden: true }, severityRow, note, el("div", {}, el("button", { class: "pixel-btn small", type: "submit", text: "Send feedback" })));
  const radios = VERDICTS.map(([value, label]) =>
    el(
      "label",
      {},
      el("input", {
        type: "radio",
        name: "verdict",
        value,
        onchange: () => {
          severityRow.hidden = value !== "wrong_severity";
          rest.hidden = false;
        },
      }),
      el("span", { text: label }),
    ),
  );
  return el(
    "form",
    {
      class: "box",
      onsubmit: (e) => {
        e.preventDefault();
        const verdict = e.target.querySelector("input[name=verdict]:checked").value;
        act("/api/feedback", { key: i.key, verdict, severity: verdict === "wrong_severity" ? severity.value : null, note: note.value });
      },
    },
    el("div", { class: "verdicts" }, radios),
    rest,
  );
}

function fixSection(i, notFixing, check) {
  const f = i.fix;
  const hint = i.fix_hint;
  if (!f && !hint) return null;
  const mr = f && f.mr && /^https:\/\//.test(f.mr) ? f.mr : null;
  return [
    el("h3", { text: "Fix" }),
    f
      ? el(
          "div",
          { class: "badges" },
          el("span", { class: "chip " + ({ failed: "bad", proposed: "ok", existing: "ok", working: "accent" }[f.status] || "outline"), text: FIX_LABEL[f.status] || f.status }),
          el("span", { class: "mono", text: f.repo + (f.branch ? " · " + f.branch : "") }),
          el("span", { text: when(f.at) }),
          mr ? el("a", { href: mr, target: "_blank", rel: "noopener", text: "Open the merge request ↗" }) : null,
        )
      : null,
    f && f.note ? fixNote(f.note) : null,
    f && f.branch && ["proposed", "prepared", "failed"].includes(f.status) ? el("h4", { class: "sub-h", text: "What it changed" }) : null,
    f && f.branch && ["proposed", "prepared", "failed"].includes(f.status) ? changesBox(i) : null,
    check ? checkBox(i, check) : null,
    // Once it's been tried, what triage guessed beforehand and why the hunt won't retry are noise.
    hint && !f ? el("p", { class: "hint", text: (hint.likely ? "Triage thinks it can be fixed in code" : "Triage doesn't think a code change fixes it") + (hint.repo ? " (" + hint.repo + ")" : "") + (hint.why ? ": " + hint.why : "") }) : null,
    notFixing && !f ? el("p", { class: "hint", text: "Not fixing it on its own: " + notFixing + "." }) : null,
    fixAction(i),
  ];
}

// The hunt's own check before pushing failed. It's the `test` in hunt.json, run in a plain `sh`
// that reads no shell startup files, so notes to the fix agent can't change it; this can.
function checkBox(i, check) {
  const input = el("input", { type: "text", class: "mono", value: check.test || "", spellcheck: "false", "aria-label": "Test command for " + check.repo });
  const prefix = ". ~/.profile && ";
  const env = /not found|ERR_PNPM_SHIM|No such file|nvm|node: /i.test((i.fix && i.fix.note) || "");
  const save = async (e) => {
    const b = e.currentTarget;
    b.disabled = true;
    b.textContent = "Saving…";
    try {
      await api("/api/test", { repo: check.repo, test: input.value });
      if (last && last.desk && last.desk.can_fix) {
        await api("/api/fix", { key: i.key, note: "" });
        flash("Saved the test command; the fix agent is trying again.");
      } else {
        flash("Saved the test command in hunt.json.");
      }
      await refresh();
      await select(i.key);
    } catch (err) {
      b.disabled = false;
      b.textContent = "Save and try again";
      notice(err.message);
    }
  };
  return el(
    "div",
    { class: "box check" },
    el("p", { class: "hint" }, "This is the hunt's own check before it pushes: ", el("code", { text: "fix.repos[" + check.repo + "].test" }), " in hunt.json. It runs in a plain shell that doesn't read your shell's startup files, and notes to the fix agent don't change it. Change it here:"),
    input,
    el(
      "div",
      { class: "actions" },
      el("button", { class: "pixel-btn small", type: "button", text: last && last.desk && last.desk.can_fix ? "Save and try again" : "Save", onclick: save }),
      env && !input.value.startsWith(prefix)
        ? el("button", {
            class: "link-btn",
            type: "button",
            text: "put “" + prefix.trim() + "” in front",
            title: "Load what ~/.profile sets up (nvm, PATH) before the command",
            onclick: (e) => {
              input.value = prefix + input.value;
              e.currentTarget.hidden = true;
              input.focus();
            },
          })
        : null,
    ),
  );
}

// A fix's note: short ones as they are, a long error as its first line with the rest folded.
function fixNote(note) {
  const first = note.split("\n")[0];
  if (note.length <= 220 && first === note) return el("p", { class: "summary pre", text: note });
  return el(
    "details",
    { class: "note" },
    el("summary", {}, el("span", { class: "summary", text: cut(first, 160) }), el("span", { class: "more", text: " full message" })),
    el("pre", { class: "out", text: note }),
  );
}

// Fixing it now, or again: from the page while the hunt runs, or with the command.
function fixAction(i) {
  const f = i.fix;
  const desk = last && last.desk;
  const again = f && ["failed", "declined"].includes(f.status);
  if (f && !again) {
    if (f.status !== "working") return null;
    const asks = ((desk && desk.waiting) || []).filter((a) => a.key === i.key).length;
    const p = ((desk && desk.fixing) || []).find((x) => x.key === i.key);
    const last = p && p.steps.length ? p.steps[p.steps.length - 1] : null;
    return [
      el("p", { class: "hint", text: asks ? "It's waiting for you to answer (above)." : last ? "Now: " + cut(tidyStep(last.text, p.tree), 140) : "The fix agent is on it." }),
      el("h4", { class: "sub-h", text: "What changed so far" }),
      changesBox(i),
      p ? fold("What it did", plural(p.steps.length, "step"), progressBox(p, Infinity)) : null,
    ];
  }
  if (!f && !(i.fix_hint && i.fix_hint.likely) && !(desk && desk.can_fix)) return null;
  const label = again ? "Try fixing again" : "Fix it now";
  if (desk && desk.can_fix) {
    if ((desk.queued || []).includes(i.key)) return el("p", { class: "hint queued-note", text: queueState(i.key, last) });
    const note = el("textarea", { class: "fix-note", rows: 2, hidden: true, placeholder: again ? "What should it do differently? E.g. “run source ~/.profile before yarn”." : "Anything the fix agent should know?" });
    const addNote = el("button", {
      class: "link-btn",
      type: "button",
      text: again ? "tell it what to do differently" : "add a note",
      onclick: () => {
        note.hidden = false;
        addNote.hidden = true;
        note.focus();
      },
    });
    return el(
      "div",
      { class: "retry" },
      note,
      el(
        "div",
        { class: "actions" },
        el("button", {
          class: "pixel-btn small",
          type: "button",
          text: label,
          title: again ? "Carries on from the last attempt's checkout, with your note, even past the daily limit." : "Your note is kept on the incident, and the fix agent reads it.",
          onclick: async (e) => {
            const b = e.currentTarget;
            b.disabled = true;
            b.textContent = "Queuing…";
            try {
              await api("/api/fix", { key: i.key, note: note.value });
              await refresh();
              flash(queueState(i.key, last).replace("Starting…", "Queued: the fix agent is starting on it."));
              await select(i.key);
            } catch (err) {
              b.disabled = false;
              b.textContent = label;
              notice(err.message);
            }
          },
        }),
        addNote,
      ),
    );
  }
  return el("p", { class: "hint" }, label + " with ", el("code", { text: "lumo hunt fix " + i.key }), desk ? "; this hunt.json can't fix (it needs a trusted fix section)." : ", or start the hunt to do it from here.");
}

function renderDetail(d) {
  const i = d.incident;
  const statusButtons = [i.status !== "resolved" && ["resolved", "Resolve"], i.status !== "muted" && ["muted", "Mute"], i.status !== "open" && ["open", "Reopen"]].filter(Boolean);
  const history = (i.history || []).slice().reverse();
  const feedback = (i.feedback || []).slice().reverse();
  const steps = d.triage ? d.triage.steps : [];

  fill($("detail"),
    el("h1", { text: i.title }),
    el(
      "div",
      { class: "badges" },
      el("span", { class: "chip " + i.severity, text: i.severity + (i.pinned ? " · pinned" : "") }),
      i.status !== "open" ? el("span", { class: "chip outline", text: i.status }) : null,
      el("span", { class: "src-badge", title: "Found by the " + i.source + " source" }, logo(last ? serverOf(last, i.source) : "", 14), i.source),
      el("span", { class: "mono", text: i.key.startsWith(i.source + ":") ? i.key.slice(i.source.length + 1) : i.key }),
      el("span", { title: "first seen " + when(i.first_seen) + ", last " + when(i.last_seen), text: (i.seen > 1 ? "seen " + i.seen + "× · " : "") + "last " + ago(i.last_seen, last && last.now) }),
      el(
        "span",
        { class: "status-btns" },
        statusButtons.map(([status, label]) => el("button", { class: "ghost-btn small", type: "button", text: label, onclick: () => act("/api/status", { key: i.key, status }) })),
      ),
    ),

    groupNote(i),
    el("h3", { text: "What triage concluded" }),
    el("p", { class: "summary", text: i.summary || "No summary." }),
    groupList(i),
    i.files && i.files.length ? el("ul", { class: "files" }, i.files.map((f) => el("li", {}, el("code", { text: f })))) : null,
    fixSection(i, d.not_fixing, d.check),
    replySection(i, d.can_reply),

    el("h3", { text: "Was it right?" }),
    feedbackForm(i),
    feedback.length
      ? el(
          "ul",
          { class: "timeline" },
          feedback.map((f) =>
            el("li", {}, el("span", { class: "when", text: when(f.at) }), el("span", { text: VERDICT_LABEL[f.verdict] + (f.severity ? " → " + f.severity : "") + (f.note ? ": " + f.note : "") })),
          ),
        )
      : null,

    el(
      "div",
      { class: "folds" },
      fold(
        "History",
        plural(history.length, "event"),
        history.length ? el("ul", { class: "timeline" }, history.map((h) => el("li", {}, el("span", { class: "when", text: when(h.at) }), el("span", { text: h.what })))) : null,
      ),
      fold("What the source reported", d.report ? d.report.length.toLocaleString() + " characters" : "not kept", d.report ? el("pre", { class: "out", text: d.report }) : null),
      fold(
        "How triage got there",
        steps.length ? plural(steps.length, "step") : "no transcript",
        steps.length ? el("ul", { class: "steps" }, steps.map((s) => el("li", {}, el("span", { class: "chip kind", text: s.kind }), el("span", { class: s.kind, text: s.text })))) : null,
        d.triage ? el("p", { class: "hint" }, "Transcript: ", el("code", { text: d.triage.path })) : null,
      ),
    ),
  );
}

// Replies: a draft in the thread the problem came from, written only when the reply agent was
// sure. By default a person posts it from here.
const REPLY_CHIP = {
  asked: ["reply asked", "outline"],
  drafted: ["reply waiting", "accent blink"],
  posted: ["replied", "ok"],
  skipped: ["no reply: not sure", "outline"],
  discarded: ["reply discarded", "outline"],
  failed: ["reply failed", "critical"],
};

function replySection(i, canReply) {
  if (!canReply) return null;
  const r = i.reply;
  const ask = (label) => el("button", { class: "ghost-btn small", type: "button", text: label, onclick: () => act("/api/reply", { key: i.key, action: "ask" }) });
  const head = el("h3", { text: "Reply in the thread" });
  if (!i.thread) {
    return el("div", { class: "reply" }, head, el("p", { class: "hint", text: "Triage didn't find a thread to reply in, so there's no reply." }));
  }
  if (!r) {
    return el("div", { class: "reply" }, head, el("p", { class: "hint", text: "No reply yet. Replies are written for problems found after replies were turned on." }), el("div", { class: "status-btns" }, ask("Write a reply")));
  }
  const sources = (r.sources || []).length
    ? el("ul", { class: "files" }, r.sources.map((s) => el("li", {}, /^https:\/\//.test(s) ? el("a", { href: s, target: "_blank", rel: "noopener noreferrer", text: s }) : el("code", { text: s }))))
    : null;
  const chip = REPLY_CHIP[r.status] || [r.status, "outline"];
  const top = el("div", { class: "badges" }, el("span", { class: "chip " + chip[1], text: chip[0] }), el("span", { text: when(r.at) }), el("span", { class: "mono", text: "thread " + i.thread }));
  if (r.status === "drafted" || (r.status === "failed" && r.text)) {
    const text = el("textarea", { id: "reply-text", class: "reply-text", value: r.text });
    return el(
      "div",
      { class: "reply" },
      head,
      top,
      r.status === "failed" ? el("p", { class: "notice inline", text: r.why }) : el("p", { class: "hint", text: r.why }),
      el("div", { class: "box" },
        text,
        el("div", { class: "status-btns" },
          el("button", { class: "pixel-btn small", type: "button", text: "Post in the thread", onclick: () => act("/api/reply", { key: i.key, action: "post", text: text.value }) }),
          el("button", { class: "ghost-btn small", type: "button", text: "Discard", onclick: () => act("/api/reply", { key: i.key, action: "discard" }) }),
          ask("Write it again"),
        ),
      ),
      sources ? el("div", {}, el("p", { class: "hint", text: "Where it came from:" }), sources) : null,
    );
  }
  return el(
    "div",
    { class: "reply" },
    head,
    top,
    r.why ? el("p", { class: "hint", text: r.why }) : null,
    r.text ? el("pre", { class: "out", text: r.text }) : null,
    sources,
    r.status === "asked" ? null : el("div", { class: "status-btns" }, ask(r.status === "posted" ? "Write another" : "Write a reply")),
  );
}

// A section folded to one line, which opens if there's anything in it.
// Group `key` with `sameAs`, or split it off with null, then show `then`.
async function regroup(key, sameAs, then) {
  try {
    await api("/api/group", { key, same_as: sameAs });
    await refresh();
    await select(then, true);
  } catch (e) {
    notice(e.message);
  }
}

const keyLink = (x) => el("button", { class: "link-btn", type: "button", text: cut(x.title, 70), title: x.key, onclick: () => select(x.key) });

// For a group's member: which incident it's the same problem as.
function groupNote(i) {
  const lead = i.same_as && last && last.incidents.find((x) => x.key === i.same_as);
  if (!lead) return null;
  return el(
    "p",
    { class: "group-note" },
    "The same problem as ",
    keyLink(lead),
    ". It alerts and is fixed with it. ",
    el("button", { class: "link-btn", type: "button", text: "Split it off", title: "Treat it as a problem of its own; triage won't group it again", onclick: () => regroup(i.key, null, i.key) }),
  );
}

// For a group's lead: the incidents that are the same problem, and a way to add one.
function groupList(i) {
  if (!last || i.same_as) return null;
  const also = last.incidents.filter((x) => x.same_as === i.key);
  const others = problems(last).filter((x) => x.key !== i.key && x.status === "open");
  const pick = el("select", { "aria-label": "Incident to group with this one" }, el("option", { value: "", text: "Group another incident with this one…" }), ...others.map((x) => el("option", { value: x.key, text: x.title + " (" + x.key + ")" })));
  pick.addEventListener("change", () => pick.value && regroup(pick.value, i.key, i.key));
  return el(
    "div",
    { class: "group" },
    also.length ? el("h3", { text: "Also seen as" }) : null,
    also.length
      ? el(
          "ul",
          { class: "group-list" },
          ...also.map((x) =>
            el(
              "li",
              {},
              logo(serverOf(last, x.source), 14),
              el("span", { class: "group-what" }, keyLink(x), el("span", { class: "hint", text: x.source + " · " + x.severity + " · " + ago(x.last_seen, last.now) })),
              el("button", { class: "link-btn", type: "button", text: "split off", title: "Treat it as a problem of its own; triage won't group it again", onclick: () => regroup(x.key, null, i.key) }),
            ),
          ),
        )
      : null,
    others.length ? pick : null,
  );
}

function fold(title, sub, ...body) {
  const empty = !body.some(Boolean);
  return el(
    "details",
    { class: "fold" + (empty ? " empty" : "") },
    el("summary", {}, el("span", { class: "fold-title", text: title }), el("span", { class: "fold-sub", text: sub })),
    ...body,
  );
}

for (const b of document.querySelectorAll("#filters button")) {
  b.addEventListener("click", () => {
    filter = b.dataset.filter;
    for (const o of document.querySelectorAll("#filters button")) o.setAttribute("aria-selected", String(o === b));
    if (last) renderIncidents(last);
  });
}

// ------------------------------------------------------------------------------ discover

// Themes: what signals sources (feature requests, feedback, competitors' news) were grouped
// into. A theme collects evidence, gets a brief once it clears the bar, and waits for a person
// to bet on it or drop it. Nothing here is ever fixed or alerted about one item at a time.
let themeFilter = "live";
let themeSelected = null;
let themeDrawn = null;
const THEME_FILTERS = {
  live: ["collecting", "briefed", "bet"],
  briefed: ["briefed"],
  bet: ["bet", "shipped"],
  done: ["shipped", "planned", "dropped"],
  all: null,
};
const THEME_CHIP = { collecting: "outline", briefed: "accent", bet: "ok", shipped: "ok", planned: "outline", dropped: "outline" };
const THEME_EMPTY = {
  live: "Nothing collecting yet. Themes appear after a signals source's first poll.",
  briefed: "No briefs waiting. A theme gets one when it clears the bar.",
  bet: "No bets yet.",
  done: "Nothing shipped, planned or dropped yet.",
  all: "No themes yet.",
};

for (const b of document.querySelectorAll("#d-filters button")) {
  b.addEventListener("click", () => {
    themeFilter = b.dataset.filter;
    for (const o of document.querySelectorAll("#d-filters button")) o.setAttribute("aria-selected", String(o === b));
    if (last) renderThemes(last);
  });
}

function renderDiscover(s) {
  const themes = s.themes || [];
  const live = themes.filter((t) => THEME_FILTERS.live.includes(t.status));
  const ready = themes.filter((t) => t.status === "collecting" && t.clears);
  const briefed = themes.filter((t) => t.status === "briefed");
  const bets = themes.filter((t) => t.status === "bet" || t.status === "shipped");
  const signalSources = (s.sources || []).filter((x) => x.kind === "signals");
  fill($("d-stats"),
    stat("Themes", String(live.length), plural(signalSources.length, "signals source") + " watched"),
    stat("Clear the bar", String(ready.length), ready.length ? "briefs on the way" : "none yet", ""),
    stat("Briefs", String(briefed.length), briefed.length ? "waiting on a person" : "none waiting"),
    stat("Bets", String(bets.length), plural(themes.filter((t) => t.status === "shipped").length, "shipped", "shipped")),
  );
  renderThemes(s);
  if (!themeSelected) {
    fill($("d-detail"),
      quiet(
        live.length ? "Pick a theme" : "Listening",
        live.length
          ? "See the evidence behind it, read its brief, and decide: bet on it, drop it, or merge it with another."
          : "The hunt reads " + plural(signalSources.length, "signals source") + " and groups what people ask for into themes. They show up here after the next poll.",
      ),
    );
  } else if (themeDrawn !== themeStamp(s, themeSelected) && !typingIn($("d-detail"))) {
    selectTheme(themeSelected);
  }
}

function themeStamp(s, key) {
  const t = (s.themes || []).find((x) => x.key === key);
  return t ? [t.status, t.signals, t.brief, t.brief_asked, t.feedback, t.competitors].join("|") : null;
}

function typingIn(node) {
  const a = document.activeElement;
  return a && node.contains(a) && (a.tagName === "TEXTAREA" || a.tagName === "INPUT" || a.tagName === "SELECT");
}

function renderThemes(s) {
  const want = THEME_FILTERS[themeFilter];
  const shown = (s.themes || [])
    .filter((t) => !want || want.includes(t.status))
    .sort((a, b) => Number(b.clears) - Number(a.clears) || b.signals - a.signals || b.last_seen - a.last_seen);
  const anyBar = (s.themes || []).find((t) => t.status === "collecting");
  $("d-bar").textContent = anyBar ? "Bold numbers clear the bar for a brief." : "";
  if (!shown.length) {
    fill($("themes"), el("li", { class: "empty-row", text: THEME_EMPTY[themeFilter] }));
    return;
  }
  fill($("themes"),
    ...shown.map((t) =>
      el(
        "li",
        { class: t.key === themeSelected ? "selected" : "", onclick: () => selectTheme(t.key), title: t.key },
        el(
          "span",
          { class: "meta" },
          el("span", { class: "chip " + (THEME_CHIP[t.status] || "outline"), text: t.status }),
          el("span", { class: "signals" + (t.clears ? " clears" : ""), text: plural(t.signals, "signal") }),
          " · " + plural(t.sources.length, "source"),
          t.competitors ? el("span", { class: "rival", title: "A competitor announced something like it", text: " · ⚑ " + t.competitors }) : null,
          " · " + ago(t.last_seen, s.now),
          t.brief_asked ? el("span", { class: "chip blink", text: "brief asked" }) : null,
        ),
        el("span", { class: "title", text: t.title }),
        t.need ? el("span", { class: "need", text: t.need }) : null,
      ),
    ),
  );
}

async function selectTheme(key) {
  themeSelected = key;
  themeDrawn = themeStamp(last, key);
  if (last) renderThemes(last);
  try {
    renderTheme(await api("/api/theme?key=" + encodeURIComponent(key)));
  } catch (e) {
    fill($("d-detail"), quiet("Couldn't load it", e.message));
  }
}

async function themeAct(body, after) {
  try {
    const r = await api("/api/theme", body);
    flash(body.verdict === "worth_a_brief" ? "Brief asked for" : "Saved");
    await refresh();
    await selectTheme(after || r.key);
  } catch (e) {
    notice(e.message);
  }
}

function renderTheme(d) {
  const t = d.theme;
  const live = ["collecting", "briefed", "bet"].includes(t.status);
  const note = el("textarea", { id: "theme-note", placeholder: "Why, in your words. The hunt reads this when it groups similar items next time." });
  const link = el("input", { id: "theme-link", type: "text", placeholder: "Link, for planned, bet or shipped: a ticket or epic" });
  const send = (verdict, extra) => themeAct(Object.assign({ key: t.key, verdict, note: note.value, link: link.value || null }, extra || {}), extra && extra.after);
  const actions = [
    live && [t.brief ? "Rewrite the brief" : "Write a brief", "worth_a_brief", "pixel-btn small"],
    (t.status === "collecting" || t.status === "briefed") && ["Bet on it", "bet", "pixel-btn small"],
    t.status === "bet" && ["Shipped", "shipped", "pixel-btn small"],
    live && ["Already planned", "already_planned", "ghost-btn small"],
    live && ["Drop", "drop", "ghost-btn small"],
    !live && ["Reopen", "reopen", "ghost-btn small"],
    ["Add note", "note", "ghost-btn small"],
  ].filter(Boolean);
  const others = d.others || [];
  const mergeWith = el("select", { id: "theme-merge" }, el("option", { value: "", text: "the same need as…" }), others.map((o) => el("option", { value: o.key, text: o.title })));
  const picked = new Set();
  const splitTitle = el("input", { id: "theme-split", type: "text", placeholder: "New theme's title" });
  const splitBtn = el("button", {
    class: "ghost-btn small",
    type: "button",
    disabled: true,
    text: "Split off",
    onclick: () => send("split", { items: [...picked], title: splitTitle.value || null }),
  });
  const groups = {};
  for (const e of t.evidence || []) (groups[e.source] = groups[e.source] || []).push(e);
  const evidenceLine = (e, pick) =>
    el(
      "li",
      {},
      pick
        ? el("input", {
            type: "checkbox",
            title: "Pick to split off",
            onchange: (ev) => {
              ev.target.checked ? picked.add(e.item) : picked.delete(e.item);
              splitBtn.disabled = !picked.size;
            },
          })
        : null,
      el("span", { class: "quote", text: e.quote ? "“" + e.quote + "”" : "(no quote: the one given wasn't in the item)" }),
      e.link ? el("a", { href: e.link, target: "_blank", rel: "noopener noreferrer", text: "open" }) : null,
      el("span", { class: "when", text: ago(e.at, last && last.now) }),
    );
  const history = (t.history || []).slice().reverse();
  const said = (t.feedback || []).slice().reverse();

  fill($("d-detail"),
    el("h1", { text: t.title }),
    el(
      "div",
      { class: "badges" },
      el("span", { class: "chip " + (THEME_CHIP[t.status] || "outline"), text: t.status }),
      el("span", { class: d.clears ? "signals clears" : "signals", title: "The bar: " + d.bar.min_signals + " signals from " + plural(d.bar.min_sources, "source") }, plural(d.signals, "signal") + " from " + plural(d.sources.length, "source")),
      t.competitors.length ? el("span", { class: "rival", text: "⚑ " + plural(t.competitors.length, "competitor") }) : null,
      el("span", { class: "mono", text: t.key }),
      el("span", { text: "first seen " + ago(t.first_seen, last && last.now) }),
      t.link ? el("a", { href: t.link, target: "_blank", rel: "noopener noreferrer", text: "link" }) : null,
    ),
    t.status === "merged" ? el("p", { class: "notice inline", text: "Merged into " + t.merged_into + "." }) : null,
    d.clears && !t.brief && t.status === "collecting"
      ? el("p", { class: "notice inline ok", text: "Clears the bar. " + (d.running ? "The hunt writes its brief shortly." : "The hunt writes its brief when it next runs, or `lumo hunt brief " + t.key + "` writes it now.") })
      : null,
    t.brief_asked ? el("p", { class: "notice inline", text: d.running ? "Brief asked for: the hunt is writing it." : "Brief asked for: the hunt writes it when it next runs." }) : null,

    el("h3", { text: "The need" }),
    el("p", { class: "summary", text: t.need || "Not said yet." }),

    el("h3", { text: "Decide" }),
    el(
      "div",
      { class: "box decide" },
      el("div", { class: "status-btns" }, actions.map(([label, verdict, cls]) => el("button", { class: cls, type: "button", text: label, onclick: () => send(verdict) }))),
      note,
      link,
      others.length
        ? el("div", { class: "merge-row" }, mergeWith, el("button", { class: "ghost-btn small", type: "button", text: "Merge", onclick: () => mergeWith.value && send("merge_with", { with: mergeWith.value, after: mergeWith.value }) }))
        : null,
    ),

    el("h3", { text: "Evidence" }),
    Object.keys(groups).length
      ? el(
          "div",
          { class: "evidence" },
          Object.entries(groups).map(([source, list]) =>
            el("section", {}, el("h4", {}, logo(last ? serverOf(last, source) : "", 14), source + " · " + list.length), el("ul", {}, list.map((e) => evidenceLine(e, live)))),
          ),
          live && (t.evidence || []).length > 1 ? el("div", { class: "split-row" }, el("span", { class: "hint", text: "Some of these a different need?" }), splitTitle, splitBtn) : null,
        )
      : el("p", { class: "hint", text: "No evidence left: it was merged or split away." }),
    t.competitors.length
      ? el("div", { class: "evidence" }, el("h3", { text: "Competitors" }), el("ul", {}, t.competitors.map((e) => evidenceLine(e, false))))
      : null,
    t.files && t.files.length ? el("div", {}, el("h3", { text: "Where it would land" }), el("ul", { class: "files" }, t.files.map((f) => el("li", {}, el("code", { text: f }))))) : null,

    d.brief_text
      ? el(
          "div",
          { class: "brief" },
          el("h3", { text: "Brief" }),
          el("p", { class: "hint" }, el("code", { text: t.brief }), " · plan it in a session: ", el("code", { text: "lumo hunt brief " + t.key + " --session" })),
          el("pre", { class: "out", text: d.brief_text }),
        )
      : null,

    el(
      "div",
      { class: "folds" },
      fold("What people said", plural(said.length, "note"), said.length ? el("ul", { class: "timeline" }, said.map((f) => el("li", {}, el("span", { class: "when", text: when(f.at) }), el("span", { text: f.verdict.replace(/_/g, " ") + (f.with ? " " + f.with : "") + (f.note ? ": " + f.note : "") })))) : null),
      fold("History", plural(history.length, "event"), history.length ? el("ul", { class: "timeline" }, history.map((h) => el("li", {}, el("span", { class: "when", text: when(h.at) }), el("span", { text: h.what })))) : null),
    ),
  );
}

// ------------------------------------------------------------------------------ setup wizard

const STEPS = ["What to watch", "Alerts", "Save"];
// `advanced` shows the servers and their tools instead of the guided questions (guide.js).
const wiz = { step: 0, data: null, draft: null, original: null, server: null, editing: null, tries: {}, saved: null, env: {}, busy: false, error: null, flash: null, advanced: false, guide: null };

// Whether the draft differs from what's in hunt.json.
function dirty() {
  return !!wiz.draft && JSON.stringify(finalConfig()) !== JSON.stringify(wiz.original);
}

// Whether there's a hunt.json already, so changes are saved as they're made.
function configured() {
  return !!(wiz.original && wiz.original.sources && wiz.original.sources.length);
}

async function saveDraft() {
  const d = finalConfig();
  wiz.busy = true;
  wiz.flash = null;
  renderWizard();
  try {
    wiz.saved = await api("/api/config", d);
    wiz.original = clone(d);
    wiz.error = null;
    wiz.flash = wiz.saved.running ? "Saved and trusted. The running hunt picked it up." : "Saved and trusted.";
  } catch (e) {
    wiz.error = "Couldn't save: " + e.message;
  }
  wiz.busy = false;
  renderWizard();
}

// Changes to the sources save straight away once there's a hunt.json.
function changed() {
  if (configured() && wiz.draft.sources.length) saveDraft();
  else renderWizard();
}

function discard() {
  wiz.draft = normalize(wiz.original);
  wiz.editing = null;
  wiz.error = null;
  renderWizard();
}

async function leaveOk() {
  return !dirty() || ask("Leave without saving?", "Your changes to hunt.json will be lost.", "Leave", "Keep editing");
}

window.addEventListener("beforeunload", (e) => {
  if (view === "setup" && dirty()) e.preventDefault();
});

function saveBar() {
  if (wiz.busy && !wiz.editing) return el("div", { class: "savebar" }, el("span", { text: "Saving…" }));
  if (wiz.error) return el("div", { class: "savebar err" }, el("span", { text: wiz.error }), dirty() ? el("button", { class: "pixel-btn small", type: "button", text: "Try again", onclick: saveDraft }) : null);
  if (dirty()) {
    const none = !wiz.draft.sources.length;
    return el(
      "div",
      { class: "savebar" },
      el("span", { text: none ? "Add a source to save." : "Unsaved changes to hunt.json." }),
      el(
        "span",
        { class: "row-actions" },
        wiz.original ? el("button", { class: "link-btn", type: "button", text: "Discard", onclick: discard }) : null,
        el("button", { class: "pixel-btn small", type: "button", text: "Save and trust", disabled: none, onclick: saveDraft }),
      ),
    );
  }
  if (wiz.flash) return el("div", { class: "savebar ok" }, el("span", { text: wiz.flash }));
  return null;
}

function clone(v) {
  return v === undefined ? undefined : JSON.parse(JSON.stringify(v));
}

function normalize(config) {
  const d = clone(config) || {};
  if (!d.interval) d.interval = "15m";
  if (!d.notify) d.notify = "warning";
  if (!Array.isArray(d.sources)) d.sources = [];
  if (!d.alerts || typeof d.alerts !== "object") d.alerts = { desktop: true };
  return d;
}

function server(name) {
  return (wiz.data.servers || []).find((s) => s.name === name);
}

function toolOf(src) {
  const s = server(src.server);
  return s && s.tools.find((t) => t.name === src.tool);
}

function propType(p) {
  if (!p) return "string";
  let t = p.type;
  if (Array.isArray(t)) t = t.find((x) => x !== "null");
  if (!t && (p.anyOf || p.oneOf)) {
    const alt = (p.anyOf || p.oneOf).find((x) => x.type && x.type !== "null");
    if (alt) return propType(alt);
  }
  return t || "string";
}

function coerce(v, p) {
  const type = propType(p);
  const items = p.items || {};
  if (p.enum) {
    const m = p.enum.find((e) => String(e).toLowerCase() === String(v).toLowerCase());
    return m === undefined ? undefined : m;
  }
  if (type === "array") {
    let list = Array.isArray(v) ? v : String(v).split(",").map((s) => s.trim()).filter(Boolean);
    if (items.enum) list = list.map((x) => items.enum.find((e) => String(e).toLowerCase() === String(x).toLowerCase())).filter((x) => x !== undefined);
    return list.length ? list : undefined;
  }
  if (type === "string" && Array.isArray(v)) return v.join(",");
  if (type === "integer" || type === "number") {
    const n = Number(v);
    return typeof v === "boolean" || isNaN(n) ? undefined : n;
  }
  if (type === "boolean") return typeof v === "boolean" ? v : undefined;
  return v;
}

/** A preset's arguments, keeping only (and in the form of) what the tool's schema takes. */
function fitArgs(args, schema) {
  const props = schema && schema.properties;
  if (!props || !Object.keys(props).length) return args;
  const out = {};
  for (const [k, v] of Object.entries(args)) {
    if (!props[k]) continue;
    const c = v === "" ? "" : coerce(v, props[k]);
    if (c !== undefined) out[k] = c;
  }
  return out;
}

function presetsFor(srv) {
  const out = [];
  for (const p of window.HUNT_PRESETS || []) {
    for (const name of p.tools) {
      const tool = srv.tools.find((t) => t.name === name);
      if (tool && (!p.when || p.when(tool.schema))) out.push({ preset: p, tool });
    }
  }
  return out;
}

function presetOf(src) {
  const tool = toolOf(src);
  if (!tool) return null;
  const all = (window.HUNT_PRESETS || []).filter((p) => p.tools.includes(tool.name) && (!p.when || p.when(tool.schema)) && !!p.signals === (src.kind === "signals"));
  return all[0] || null;
}

function slug(s) {
  return String(s || "").toLowerCase().replace(/[^a-z0-9_-]+/g, "-").replace(/^-+|-+$/g, "") || "source";
}

function uniqueName(base, except) {
  base = slug(base);
  let name = base;
  for (let i = 2; wiz.draft.sources.some((s, j) => s.name === name && j !== except); i++) name = base + "-" + i;
  return name;
}

async function openSetup() {
  setView("setup");
  notice(null);
  fill($("setup"), quiet("Asking your MCP servers…", "Setting up reads what each of them offers."));
  try {
    wiz.data = await api("/api/setup");
  } catch (e) {
    fill($("setup"), quiet("Can't set up from here", e.message));
    return;
  }
  wiz.draft = normalize(wiz.data.config);
  wiz.original = wiz.data.config ? clone(finalConfig()) : null;
  wiz.step = 0;
  wiz.editing = null;
  wiz.saved = null;
  wiz.error = null;
  wiz.flash = null;
  wiz.tries = {};
  wiz.advanced = configured();
  wiz.guide = newGuide();
  const servers = wiz.data.servers || [];
  const promising = servers.find((s) => presetsFor(s).length) || servers.find((s) => s.kind) || servers[0];
  wiz.server = promising ? promising.name : null;
  renderWizard();
}

function renderWizard() {
  // Once there's a hunt.json this is a settings page: a short title, and tabs for the steps.
  const settings = configured();
  const labels = settings ? ["Sources", "Alerts", "Review"] : STEPS;
  const intro = settings
    ? el("div", {}, el("p", { class: "kicker", text: "Settings" }), el("h1", {}, "What the ", el("em", { text: "hunt" }), " watches"))
    : el(
        "div",
        {},
        el("p", { class: "kicker", text: "Setup" }),
        el("h1", {}, "Set up the ", el("em", { text: "hunt" })),
        el("p", {
          class: "lede",
          text: "Say what you want watched, connect what it needs, try it, choose where alerts go, and save. Nothing is sent anywhere until you start the hunt.",
        }),
        el("p", { class: "hint" }, "Rather describe it? In ", el("code", { text: "lumo" }), ", type ", el("code", { text: "/hunt Sentry errors for checkout, and failing CI" }), " and the agent sets it up."),
      );
  const head = el(
    "div",
    { class: "wiz-head" + (settings ? " compact" : "") },
    intro,
    el(
      "div",
      { class: "stepper" + (settings ? " tabs-mode" : ""), role: settings ? "tablist" : false },
      STEPS.map((name, n) =>
        el(
          "button",
          {
            type: "button",
            class: n < wiz.step ? "done" : "",
            "aria-current": n === wiz.step ? "step" : false,
            onclick: () => {
              wiz.step = n;
              wiz.editing = null;
              wiz.flash = null;
              renderWizard();
            },
          },
          el("span", { class: "n", text: String(n + 1) }),
          labels[n],
        ),
      ),
    ),
  );
  const body = [wiz.advanced ? stepSources : stepGuide, stepAlerts, stepSave][wiz.step]();
  const foot = el(
    "div",
    { class: "wiz-foot" },
    wiz.step > 0 && !settings
      ? el("button", { class: "pixel-btn ghost", type: "button", text: "← Back", onclick: () => go(wiz.step - 1) })
      : el("button", { class: "pixel-btn ghost", type: "button", text: "Back to the hunt", onclick: leaveSetup }),
    wiz.step < STEPS.length - 1 && !settings
      ? el("button", {
          class: "pixel-btn",
          type: "button",
          text: "Next: " + STEPS[wiz.step + 1] + " →",
          disabled: wiz.step === 0 && !wiz.draft.sources.length,
          onclick: () => go(wiz.step + 1),
        })
      : null,
  );
  fill($("setup"), head, saveBar(), body, wiz.editing ? null : foot);
}

function go(step) {
  wiz.step = step;
  wiz.editing = null;
  renderWizard();
  window.scrollTo(0, 0);
}

async function leaveSetup() {
  if (!(await leaveOk())) return;
  setView("monitor");
  refresh();
}

// --- step 1: sources

function stepSources() {
  const servers = wiz.data.servers || [];
  const warnings = (wiz.data.warnings || [])
    .filter((w) => !servers.some((s) => w.includes("`" + s.name + "`")))
    .map((w) => el("div", { class: "notice inline", text: w }));
  const row = (s) => {
          const n = presetsFor(s).length;
          return el(
            "li",
            {
              class: s.name === wiz.server && !wiz.editing ? "selected" : "",
              onclick: () => {
                wiz.server = s.name;
                wiz.editing = null;
                renderWizard();
              },
            },
            el("span", { class: "led " + (s.connected ? "ok" : s.error ? "err" : "idle") }),
            el("span", { class: "name", text: s.name }),
            s.kind ? el("span", { class: "chip kind", text: s.kind }) : el("span"),
            el("span", {
              class: "meta",
              text: s.error ? cut(s.error, 120) : plural(s.tools.length, "tool") + (n ? " · " + plural(n, "ready-made source") : ""),
            }),
          );
  };
  const rank = (s) => (presetsFor(s).length ? 0 : s.kind ? 1 : 2);
  const working = servers.filter((s) => !s.error).sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
  const failing = servers.filter((s) => s.error);
  const list = servers.length
    ? el(
        "div",
        { class: "server-list" },
        el("ul", { class: "servers" }, working.map(row)),
        failing.length
          ? el(
              "details",
              { class: "servers-off", open: failing.some((s) => s.name === wiz.server) },
              el("summary", { text: plural(failing.length, "server") + " not working" }),
              el("ul", { class: "servers" }, failing.map(row)),
            )
          : null,
      )
    : el(
        "div",
        {},
        el("p", { class: "hint", text: "No MCP servers yet. A hunt watches what they return; add your error tracker's to .lumo/mcp.json, e.g." }),
        el("pre", { class: "out", text: '{ "mcpServers": {\n  "sentry": { "url": "https://mcp.sentry.dev/mcp" }\n} }' }),
        el("p", { class: "hint", text: "then run `lumo trust` and open setup again." }),
      );

  const left = el("section", { class: "panel" }, el("h2", {}, el("span", { class: "h-num", text: configured() ? "02" : "01" }), "Your MCP servers"), warnings, list);
  const right = wiz.editing ? editor() : suggestions();
  const grid = el("div", { class: "wiz-grid" }, left, right);
  const toGuide = el(
    "div",
    { class: "mode-switch" },
    el("button", {
      class: configured() ? "pixel-btn small" : "link-btn",
      type: "button",
      text: configured() ? "+ Add something to watch" : "← Back to the guided setup",
      onclick: () => {
        wiz.advanced = false;
        wiz.editing = null;
        renderWizard();
      },
    }),
    el("span", { class: "hint", text: configured() ? "Answer a few questions, or pick a server's tool below." : "Every server and tool, with all their arguments." }),
  );
  return el("div", { class: "stack" }, toGuide, configured() ? [watching(), grid] : [grid, watching()]);
}

function suggestions() {
  const srv = wiz.server && server(wiz.server);
  if (!srv) return el("section", { class: "panel" }, quiet("Pick a server", "Its ready-made sources show up here."));
  const presets = presetsFor(srv);
  const presetTools = new Set(presets.map((p) => p.tool.name));
  const others = srv.tools
    .filter((t) => !presetTools.has(t.name))
    .sort((a, b) => Number(window.HUNT_INTERESTING.test(b.name)) - Number(window.HUNT_INTERESTING.test(a.name)) || Number(b.tryable) - Number(a.tryable) || a.name.localeCompare(b.name));
  const cards = presets.map(({ preset, tool }) =>
    el(
      "div",
      { class: "preset" },
      el("div", { class: "top" }, el("h4", { text: preset.title }), el("span", { class: "chip kind", text: preset.signals ? "what to build" : preset.kind })),
      el("p", { text: preset.blurb }),
      el("span", { class: "tool", text: tool.name + " · " + preset.interval }),
      el("button", { class: "pixel-btn small", type: "button", text: "Add", onclick: () => startNew(srv, tool, preset) }),
    ),
  );
  return el(
    "section",
    { class: "panel" },
    el("h2", {}, el("span", { class: "h-num", text: configured() ? "03" : "02" }), "Watch something from " + srv.name),
    srv.error ? el("div", { class: "notice inline", text: "Couldn't reach it: " + srv.error }) : null,
    cards.length
      ? el("div", { class: "presets" }, cards)
      : el("p", { class: "hint", text: "No ready-made sources for this server's tools. Pick one of its tools below and fill in its arguments." }),
    others.length
      ? el(
          "details",
          { open: !cards.length },
          el("summary", { text: (cards.length ? "Or use another of its tools" : "Its tools") + " (" + others.length + ")" }),
          el(
            "ul",
            { class: "others" },
            others.map((t) =>
              el(
                "li",
                {},
                el("span", { class: "tname", text: t.name }),
                el("button", { class: "link-btn", type: "button", text: "Use", onclick: () => startNew(srv, t, null) }),
                el("span", { class: "desc", text: (t.tryable ? "" : "May change things, so it can't be tried here. ") + cut(t.description, 140) }),
              ),
            ),
          ),
        )
      : null,
  );
}

// A preset names a source after what it watches (the Sentry project, the repository), so
// until the name is typed over it follows the arguments.
function presetName(preset, args) {
  return preset.name(args, { repo: wiz.data.repo, project: $("project").textContent });
}

function autoName(ed) {
  if (!ed.autoName || !ed.preset) return;
  ed.source.name = uniqueName(presetName(ed.preset, ed.source.args), ed.index);
  const input = document.getElementById("f-name");
  if (input) input.value = ed.source.name;
}

function startNew(srv, tool, preset) {
  const ctx = { repo: wiz.data.repo };
  const args = preset ? fitArgs(preset.args(ctx), tool.schema) : {};
  const interval = preset && preset.interval !== wiz.draft.interval ? preset.interval : undefined;
  const source = { name: uniqueName(preset ? presetName(preset, args) : srv.name + "-" + tool.name), server: srv.name, tool: tool.name, args };
  if (preset && preset.signals) source.kind = "signals";
  if (interval) source.interval = interval;
  wiz.editing = { index: -1, source, tool, preset, autoName: !!preset, json: false, lookups: {}, result: null, error: null };
  renderWizard();
  loadLookups(wiz.editing);
}

function startEdit(index) {
  const source = clone(wiz.draft.sources[index]);
  if (source.feed || source.url) {
    wiz.editing = { index, source, web: true, result: wiz.tries[source.name] || null, error: null };
    renderWizard();
    return;
  }
  if (!source.args || typeof source.args !== "object") source.args = {};
  wiz.editing = { index, source, tool: toolOf(source), preset: presetOf(source), json: false, lookups: {}, result: wiz.tries[source.name] || null, error: null };
  renderWizard();
  loadLookups(wiz.editing);
}

function optionsFrom(text, spec) {
  let data;
  try {
    data = JSON.parse(text);
  } catch {
    const i = text.search(/[[{]/);
    if (i < 0) return [];
    try {
      data = JSON.parse(text.slice(i));
    } catch {
      return [];
    }
  }
  const list = Array.isArray(data) ? data : Object.values(data || {}).find(Array.isArray) || [];
  return list
    .filter((x) => x && typeof x === "object" && x[spec.value] !== undefined)
    .slice(0, 50)
    .map((x) => ({ value: String(x[spec.value]), label: String(x[spec.label] ?? x[spec.value]) }));
}

async function loadLookups(ed) {
  const lookups = ed.preset && ed.preset.lookup;
  const srv = server(ed.source.server);
  if (!lookups || !srv) return;
  for (const [key, spec] of Object.entries(lookups)) {
    if (!srv.tools.some((t) => t.name === spec.tool && t.tryable)) continue;
    try {
      const r = await api("/api/try", { server: srv.name, tool: spec.tool, args: spec.args });
      if (r.is_error) continue;
      const options = optionsFrom(r.output, spec);
      ed.lookups[key] = options;
      if (wiz.editing !== ed) return;
      const list = $("dl-" + key);
      if (list) fill(list, ...options.map((o) => el("option", { value: o.value, text: o.label })));
      if (options.length === 1 && !ed.source.args[key]) {
        ed.source.args[key] = options[0].value;
        const input = $("f-arg-" + key);
        if (input) input.value = options[0].value;
      }
    } catch {
      // Suggestions are a nicety; the field still takes typing.
    }
  }
}

function argField(ed, key, prop, required) {
  const args = ed.source.args;
  const type = propType(prop);
  const id = "f-arg-" + key;
  const cur = args[key];
  const set = (v) => {
    if (v === undefined || v === "") delete args[key];
    else args[key] = v;
    autoName(ed);
  };
  const hasLookup = ed.preset && ed.preset.lookup && ed.preset.lookup[key];
  let input;
  if (prop.enum) {
    input = el(
      "select",
      {
        id,
        value: cur === undefined ? "" : String(cur),
        onchange: (e) => set(e.target.value === "" ? undefined : prop.enum.find((x) => String(x) === e.target.value)),
      },
      el("option", { value: "", text: "—" }),
      prop.enum.map((v) => el("option", { value: String(v), text: String(v) })),
    );
  } else if (type === "boolean") {
    input = el(
      "select",
      { id, value: cur === undefined ? "" : String(cur), onchange: (e) => set(e.target.value === "" ? undefined : e.target.value === "true") },
      el("option", { value: "", text: "—" }),
      el("option", { value: "true", text: "true" }),
      el("option", { value: "false", text: "false" }),
    );
  } else if (type === "integer" || type === "number") {
    input = el("input", { type: "number", id, value: cur ?? "", oninput: (e) => set(e.target.value === "" ? undefined : Number(e.target.value)) });
  } else if (type === "array") {
    const itemType = propType(prop.items);
    const options = prop.items && prop.items.enum;
    input = el("input", {
      type: "text",
      id,
      value: Array.isArray(cur) ? cur.join(", ") : cur ?? "",
      placeholder: options ? options.join(", ") : "comma, separated",
      oninput: (e) => {
        const items = e.target.value.split(",").map((s) => s.trim()).filter(Boolean);
        set(items.length ? items.map((x) => (itemType === "integer" || itemType === "number" ? Number(x) : x)) : undefined);
      },
    });
  } else if (type === "object") {
    input = el("textarea", {
      class: "code",
      id,
      value: cur === undefined ? "" : JSON.stringify(cur, null, 2),
      oninput: (e) => {
        try {
          set(e.target.value.trim() ? JSON.parse(e.target.value) : undefined);
          e.target.setCustomValidity("");
        } catch {
          e.target.setCustomValidity("Not JSON");
        }
      },
    });
  } else {
    const long = !hasLookup && (/query|logql|expr|filter|jql|sql|search/i.test(key) || String(cur ?? "").length > 50);
    const attrs = { id, value: cur ?? "", oninput: (e) => set(e.target.value === "" ? undefined : e.target.value) };
    if (hasLookup) attrs.list = "dl-" + key;
    input = long ? el("textarea", { ...attrs, class: "code" }) : el("input", { ...attrs, type: "text", autocomplete: "off" });
  }
  const wide = input.tagName === "TEXTAREA";
  return el(
    "div",
    { class: "field" + (wide ? " wide" : "") },
    el("label", { for: id }, key, required ? el("span", { class: "req", text: "*" }) : null),
    input,
    hasLookup ? el("datalist", { id: "dl-" + key }, (ed.lookups[key] || []).map((o) => el("option", { value: o.value, text: o.label }))) : null,
    prop.description ? el("span", { class: "hint", text: cut(prop.description, 180) }) : null,
  );
}

function argFields(ed) {
  const schema = (ed.tool && ed.tool.schema) || {};
  const props = schema.properties || {};
  const keys = Object.keys(props);
  if (!keys.length || ed.json) {
    return el(
      "div",
      { class: "field wide" },
      el("label", { for: "f-args", text: "Arguments (JSON)" }),
      el("textarea", {
        id: "f-args",
        class: "code",
        rows: 10,
        value: JSON.stringify(ed.source.args, null, 2),
        oninput: (e) => {
          try {
            const v = JSON.parse(e.target.value || "{}");
            if (!v || typeof v !== "object" || Array.isArray(v)) throw new Error();
            ed.source.args = v;
            e.target.setCustomValidity("");
            ed.error = null;
          } catch {
            e.target.setCustomValidity("Not a JSON object");
            ed.error = "The arguments aren't a JSON object.";
          }
        },
      }),
    );
  }
  const required = new Set(schema.required || []);
  const focus = new Set([...((ed.preset && ed.preset.focus) || []), ...required, ...Object.keys(ed.source.args)]);
  const main = keys.filter((k) => focus.has(k));
  const more = keys.filter((k) => !focus.has(k));
  return el(
    "div",
    {},
    el("div", { class: "fields" }, main.map((k) => argField(ed, k, props[k], required.has(k)))),
    more.length
      ? el("details", {}, el("summary", { text: "More options (" + more.length + ")" }), el("div", { class: "fields" }, more.map((k) => argField(ed, k, props[k], required.has(k)))))
      : null,
  );
}

async function tryIt(src) {
  const body = src.feed || src.url ? { feed: src.feed, url: src.url } : { server: src.server, tool: src.tool, args: src.args || {} };
  const r = await api("/api/try", body).catch((e) => ({ is_error: true, output: e.message, chars: 0 }));
  wiz.tries[src.name] = r;
  return r;
}

function tryResult(r) {
  if (!r) return null;
  return el(
    "div",
    { class: "tried" },
    el(
      "div",
      { class: "try-line " + (r.is_error ? "err" : "ok") },
      el("span", { class: "led " + (r.is_error ? "err" : "ok") }),
      r.is_error ? "It failed. Check the arguments; the error is below." : "It answered with " + r.chars.toLocaleString() + " characters. This is what triage will read:",
    ),
    el("pre", { class: "out", text: r.output || "(empty)" }),
  );
}

function editor() {
  const ed = wiz.editing;
  if (ed.web) return webEditor(ed);
  const src = ed.source;
  const tool = ed.tool;
  const intervalSelect = el(
    "select",
    { id: "f-every", value: src.interval || "", onchange: (e) => (e.target.value ? (src.interval = e.target.value) : delete src.interval) },
    el("option", { value: "", text: "The hunt's default (" + wiz.draft.interval + ")" }),
    INTERVALS.map((i) => el("option", { value: i, text: "every " + i })),
  );
  if (src.interval && !INTERVALS.includes(src.interval)) intervalSelect.append(el("option", { value: src.interval, text: "every " + src.interval, selected: true }));
  const save = () => {
    const name = slug(src.name);
    if (wiz.draft.sources.some((s, j) => s.name === name && j !== ed.index)) {
      ed.error = "Another source is called " + name + ".";
      renderWizard();
      return;
    }
    if (ed.error && !ed.error.startsWith("Another")) {
      renderWizard();
      return;
    }
    src.name = name;
    if (ed.index < 0) wiz.draft.sources.push(src);
    else wiz.draft.sources[ed.index] = src;
    if (ed.result) wiz.tries[name] = ed.result;
    wiz.editing = null;
    changed();
  };
  return el(
    "section",
    { class: "panel" },
    el(
      "div",
      { class: "editor-head" },
      el(
        "div",
        {},
        el("h2", {}, el("span", { class: "h-num", text: configured() ? "03" : "02" }), ed.index < 0 ? "Add " + (ed.preset ? ed.preset.title.toLowerCase() : "a source") : "Edit " + src.name),
        el("div", { class: "hint desc", title: tool ? tool.description : false }, el("code", { text: src.server + " · " + src.tool }), " ", tool ? cut(firstSentence(tool.description), 160) : "This tool isn't on the server now."),
      ),
      el("button", { class: "link-btn", type: "button", text: "Cancel", onclick: () => ((wiz.editing = null), renderWizard()) }),
    ),
    ed.error ? el("div", { class: "notice inline", text: ed.error }) : null,
    el(
      "div",
      { class: "fields" },
      el("div", { class: "field" }, el("label", { for: "f-name", text: "Name" }), el("input", { type: "text", id: "f-name", value: src.name, oninput: (e) => ((src.name = e.target.value), (ed.autoName = false)) }), el("span", { class: "hint", text: "Say what it watches, e.g. shop-web or shop-api-logs. It's part of each incident's key." })),
      el("div", { class: "field" }, el("label", { for: "f-every", text: "Poll" }), intervalSelect),
    ),
    el(
      "h3",
      {},
      "Arguments ",
      tool && tool.schema && tool.schema.properties && Object.keys(tool.schema.properties).length
        ? el("button", {
            class: "link-btn",
            type: "button",
            text: ed.json ? "(edit as a form)" : "(edit as JSON)",
            onclick: () => {
              ed.json = !ed.json;
              renderWizard();
            },
          })
        : null,
    ),
    argFields(ed),
    el(
      "div",
      { class: "actions" },
      el("button", {
        class: "pixel-btn ghost",
        type: "button",
        text: wiz.busy ? "Trying…" : "Try it",
        disabled: !tool || !tool.tryable || wiz.busy,
        onclick: async () => {
          wiz.busy = true;
          renderWizard();
          ed.result = await tryIt({ ...src, name: slug(src.name) });
          wiz.busy = false;
          if (wiz.editing === ed) renderWizard();
        },
      }),
      el("button", { class: "pixel-btn", type: "button", text: ed.index < 0 ? "Add source" : configured() ? "Save source" : "Update source", onclick: save }),
    ),
    tool && !tool.tryable ? el("p", { class: "hint", text: "This tool may change things, so the page won't call it to try it. The hunt will, once you save." }) : null,
    tryResult(ed.result),
  );
}

// Arguments that are noise when skimming: ids and field lists.
const QUIET_ARGS = new Set(["cloudId", "fields", "format", "direction", "queryType", "stepSeconds", "endRfc3339"]);

// A source's arguments as a few "key value" pairs; the whole JSON is in the row's tooltip.
function argSummary(args) {
  const all = Object.entries(args || {}).filter(([, v]) => v !== "" && v !== null && v !== undefined);
  const shown = all.filter(([k, v]) => !QUIET_ARGS.has(k) && (typeof v !== "object" || (Array.isArray(v) && v.length <= 4)));
  const parts = shown.slice(0, 5).map(([k, v]) => el("span", {}, el("span", { class: "k", text: k }), el("span", { class: "v", text: cut(Array.isArray(v) ? v.join(", ") : String(v), 70) })));
  const more = all.length - Math.min(shown.length, 5);
  if (more > 0) parts.push(el("span", { text: "+" + more + " more" }));
  return parts.length ? parts : [el("span", { text: "no arguments" })];
}

function firstSentence(s) {
  const t = firstLine(s);
  const m = /^(.+?[.!?])(\s|$)/.exec(t);
  return m ? m[1] : t;
}

function firstLine(s) {
  return String(s || "").split("\n").find((l) => l.trim()) || "";
}

function watching() {
  const sources = wiz.draft.sources;
  return el(
    "section",
    { class: "panel" },
    el("h2", {}, wiz.advanced ? el("span", { class: "h-num", text: configured() ? "01" : "03" }) : null, "Watching (" + sources.length + ")"),
    sources.length
      ? el(
          "ul",
          { class: "watching" },
          sources.map((s, i) => {
            const tried = wiz.tries[s.name];
            const web = s.feed || s.url;
            const tool = web ? { tryable: true } : toolOf(s);
            const via = (web ? (s.feed ? "feed · " : "page · ") + web : s.server + " · " + s.tool) + " · every " + (s.interval || wiz.draft.interval);
            return el(
              "li",
              {},
              el("span", { class: "led " + (!tool ? "err" : tried ? (tried.is_error ? "err" : "ok") : "idle") }),
              el("span", { class: "name" }, s.name, s.kind === "signals" ? el("span", { class: "chip kind", text: "what to build" }) : null, el("span", { class: "via", text: via })),
              el(
                "span",
                { class: "row-actions" },
                el("button", {
                  class: "link-btn",
                  type: "button",
                  text: "Try",
                  disabled: !tool || !tool.tryable,
                  onclick: async () => {
                    wiz.tries[s.name] = { is_error: false, chars: 0, output: "Asking…" };
                    renderWizard();
                    await tryIt(s);
                    renderWizard();
                  },
                }),
                el("button", { class: "link-btn", type: "button", text: "Edit", onclick: () => startEdit(i) }),
                el("button", {
                  class: "link-btn danger",
                  type: "button",
                  text: "Remove",
                  onclick: async () => {
                    if (configured() && !(await ask("Stop watching " + s.name + "?", "It comes out of hunt.json. You can add it again later.", "Remove"))) return;
                    sources.splice(i, 1);
                    changed();
                  },
                }),
              ),
              web ? null : el("span", { class: "meta", title: JSON.stringify(s.args || {}, null, 2) }, argSummary(s.args)),
              !tool ? el("span", { class: "fail", text: "The tool isn't on " + s.server + " now." }) : null,
              tried && tried.is_error ? el("span", { class: "fail", text: "Last try failed: " + cut(firstLine(tried.output), 200) }) : null,
              tried ? el("details", { class: "tried" }, el("summary", { text: tried.is_error ? "What it returned" : "Last try: " + tried.chars.toLocaleString() + " characters" }), el("pre", { class: "out", text: tried.output })) : null,
            );
          }),
        )
      : el("p", { class: "hint", text: wiz.advanced ? "Nothing yet. Add a ready-made source above, or any of a server's tools." : "Nothing yet. Pick what you want watched above." }),
  );
}

// --- step 2: alerts

function envName(value) {
  const m = /^\$\{([A-Za-z_][A-Za-z0-9_]*)(:-[^}]*)?\}$/.exec(value || "");
  return m ? m[1] : null;
}

// Where a `${NAME}` comes from, and a place to paste it when it's nowhere: it's stored for this
// project (the keychain on macOS, else ~/.lumo), so there's nothing to export.
const replacing = new Set();

function envStatus(name, id) {
  const known = wiz.env[name];
  const redraw = () => $(id) && $(id).replaceWith(envStatus(name, id));
  if (known === undefined) return el("span", { class: "env", id });
  if (known === "env") return el("span", { class: "env set", id, text: "✓ " + name + " is set in this shell's environment" });
  if (known === "stored" && !replacing.has(name)) {
    return el(
      "span",
      { class: "env set", id },
      wiz.secretsIn === "file" ? "✓ Stored for this project in ~/.lumo/secrets.json, readable only by you" : "✓ Stored for this project, outside the repository",
      el("button", { class: "link-btn", type: "button", text: "Replace", onclick: () => (replacing.add(name), redraw()) }),
    );
  }
  const input = el("input", { type: "password", id: id + "-value", placeholder: "Paste it here", autocomplete: "off", spellcheck: "false" });
  const status = el("span", { class: "env unset", text: known === "stored" ? "Paste the new value." : "! Not set yet. Paste it and Lumo keeps it for this project (in your keychain on macOS), never in the repository." });
  const store = async () => {
    if (!input.value.trim()) return input.focus();
    try {
      const r = await api("/api/secret", { name, value: input.value });
      wiz.env[name] = "stored";
      wiz.secretsIn = r.stored;
      replacing.delete(name);
      redraw();
    } catch (e) {
      status.textContent = "! " + e.message;
    }
  };
  input.addEventListener("keydown", (e) => e.key === "Enter" && (e.preventDefault(), store()));
  return el("div", { class: "secret", id }, status, el("div", { class: "secret-row" }, input, el("button", { class: "pixel-btn small", type: "button", text: "Store", onclick: store })));
}

let envTimer;
function checkEnv(names) {
  clearTimeout(envTimer);
  envTimer = setTimeout(async () => {
    const wanted = names.filter(Boolean);
    if (!wanted.length) return;
    try {
      Object.assign(wiz.env, await api("/api/env?names=" + encodeURIComponent(wanted.join(","))));
      for (const [id, name] of [["env-slack", names[0]], ["env-smtp", names[1]]]) {
        const node = $(id);
        if (node && name) node.replaceWith(envStatus(name, id));
      }
    } catch {
      // Only a hint.
    }
  }, 250);
}

function toggle(label, on, change) {
  return el("label", { class: "switch" }, label, el("input", { type: "checkbox", checked: on, onchange: (e) => change(e.target.checked) }), el("span", { class: "track" }));
}

function seg(name, options, current, change) {
  return el(
    "div",
    { class: "seg", role: "radiogroup" },
    options.map((o) => el("label", {}, el("input", { type: "radio", name, value: o, checked: o === current, onchange: () => change(o) }), el("span", { text: o }))),
  );
}

// Tools that post a message: what alerts go through, so there's no webhook to make. Ranked by how
// much they look like "send this text to a channel".
function slackPosters(srv) {
  if (!srv || !srv.tools) return [];
  const score = (t) => {
    const n = t.name.toLowerCase();
    let s = 0;
    if (/send|post|publish/.test(n)) s += 4;
    if (/message/.test(n)) s += 3;
    if (/slack/.test(n)) s += 1;
    if (/read|search|list|history|channel_|conversation/.test(n)) s -= 6;
    const props = toolProps(t);
    if (["text", "message", "body", "content"].some((k) => props[k])) s += 3;
    if (["channel", "channel_id", "channelId"].some((k) => props[k])) s += 2;
    return s;
  };
  return srv.tools
    .map((t) => ({ t, s: score(t) }))
    .filter((x) => x.s >= 6)
    .sort((a, b) => b.s - a.s || a.t.name.localeCompare(b.t.name))
    .map((x) => x.t);
}

// The MCP servers that could post an alert, Slack's first.
function alertServers() {
  return (wiz.data.servers || [])
    .filter((s) => slackPosters(s).length)
    .sort((a, b) => (/slack/i.test(a.name) ? -1 : 0) - (/slack/i.test(b.name) ? -1 : 0));
}

// A tool's argument names, however its schema spells them.
function toolProps(t) {
  const s = (t && (t.schema || t.inputSchema || t.input_schema)) || {};
  return s.properties || s.parameters || {};
}

// A new alert config for `name`: its likeliest posting tool, with the message in its text-ish
// argument so the hunt knows where to put the alert. Tools that declare no arguments can't carry
// one, so they're skipped.
function slackViaTool(name) {
  const srv = server(name);
  const pool = slackPosters(srv).filter((t) => Object.keys(toolProps(t)).length);
  const tool = pool[0];
  if (!tool) return null;
  const props = toolProps(tool);
  const args = {};
  const textKey = ["text", "message", "body", "content"].find((k) => props[k]);
  if (textKey) args[textKey] = "{{text}}";
  return { server: name, tool: tool.name, args };
}

function stepAlerts() {
  const d = wiz.draft;
  const alerts = d.alerts;
  const slackVar = alerts.slack && !alerts.slack.server ? envName(alerts.slack.webhook) : null;
  const smtp = alerts.email ? alerts.email.smtp || (alerts.email.smtp = { host: "" }) : null;
  const smtpVar = smtp ? envName(smtp.password) : null;
  checkEnv([slackVar || "", smtpVar || ""]);

  const desktop = el(
    "section",
    { class: "panel channel" },
    el("div", { class: "top" }, el("h2", { text: "Desktop" }), toggle("", !!alerts.desktop, (on) => ((alerts.desktop = on), renderWizard()))),
    el("p", { class: "hint", text: "A notification on this machine (macOS and Linux). Handy while you try the hunt out." }),
  );

  const slackServers = alertServers();
  const slackTool = alerts.slack && alerts.slack.server ? toolOf(alerts.slack) : null;
  const slackKeys = Object.keys(toolProps(slackTool));
  // A tool that takes no arguments couldn't carry the alert, so there's nothing to pick.
  const slackUsable = (s) => slackPosters(s).some((t) => Object.keys(toolProps(t)).length);
  const slack = el(
    "section",
    { class: "panel channel" },
    el(
      "div",
      { class: "top" },
      el("h2", { text: "Slack" }),
      toggle("", !!alerts.slack, (on) => {
        if (on) {
          const picked = slackViaTool((slackServers.find(slackUsable) || {}).name);
          alerts.slack = picked || { webhook: "${SLACK_WEBHOOK_URL}" };
        } else delete alerts.slack;
        renderWizard();
      }),
    ),
    alerts.slack
      ? [
          slackServers.length
            ? el(
                "div",
                { class: "field" },
                el("label", { for: "f-slack-server", text: "Post with" }),
                el(
                  "select",
                  {
                    id: "f-slack-server",
                    onchange: (e) => {
                      const w =
                        e.target.value === "webhook"
                          ? { webhook: "${SLACK_WEBHOOK_URL}" }
                          : slackViaTool(e.target.value) || alerts.slack;
                      alerts.slack = w;
                      renderWizard();
                    },
                  },
                  slackServers.filter(slackUsable).map((s) => el("option", { value: s.name, selected: alerts.slack.server === s.name, text: s.display_name || s.name })),
                  el("option", { value: "webhook", selected: !alerts.slack.server, text: "an incoming webhook" }),
                ),
                el("span", { class: "hint", text: "An MCP server you've already connected: no webhook to make, and nothing secret in hunt.json." }),
              )
            : null,
          alerts.slack.server
            ? [
                el(
                  "div",
                  { class: "field" },
                  el("label", { for: "f-slack-tool", text: "Tool" }),
                  el(
                    "select",
                    {
                      id: "f-slack-tool",
                      onchange: (e) => {
                        alerts.slack.tool = e.target.value;
                        // Keep what's already filled in; only a different server resets the args.
                        renderWizard();
                      },
                    },
                    slackPosters(server(alerts.slack.server)).filter((t) => Object.keys(toolProps(t)).length || t.name === alerts.slack.tool).map((t) => el("option", { value: t.name, selected: t.name === alerts.slack.tool, text: t.name })),
                  ),
                  slackTool && !slackTool.tryable ? el("span", { class: "env unset", text: "! This tool may change things; the hunt posts with it once hunt.json is trusted." }) : null,
                ),
                slackKeys.length
                  ? el(
                      "div",
                      { class: "field wide" },
                      el("label", { for: "f-slack-args", text: "Its arguments (JSON)" }),
                      el("textarea", {
                        id: "f-slack-args",
                        class: "code",
                        rows: 4,
                        value: JSON.stringify(alerts.slack.args || {}, null, 2),
                        oninput: (e) => {
                          try {
                            const v = JSON.parse(e.target.value || "{}");
                            if (!v || typeof v !== "object" || Array.isArray(v)) throw new Error();
                            alerts.slack.args = v;
                            e.target.setCustomValidity("");
                          } catch {
                            e.target.setCustomValidity("Not JSON");
                          }
                        },
                      }),
                      el("span", { class: "hint" }, "One value must hold the alert as ", el("code", { text: "{{text}}" }), ", e.g. ", el("code", { text: '{"channel_id": "C0123", "text": "{{text}}"}' }), "."),
                    )
                  : null,
              ]
            : [
                el(
                  "div",
                  { class: "field" },
                  el("label", { for: "f-slack", text: "The webhook URL is kept as" }),
                  el("input", {
                    type: "text",
                    id: "f-slack",
                    value: slackVar || alerts.slack.webhook,
                    oninput: (e) => {
                      const v = e.target.value.trim();
                      alerts.slack.webhook = /^[A-Za-z_][A-Za-z0-9_]*$/.test(v) ? "${" + v + "}" : v;
                      checkEnv([envName(alerts.slack.webhook) || "", smtpVar || ""]);
                    },
                  }),
                  slackVar ? envStatus(slackVar, "env-slack") : el("span", { class: "env unset", id: "env-slack", text: "! A URL here ends up in the repository; an environment variable's name keeps it out." }),
                ),
                el("p", { class: "hint" }, "Make an ", el("a", { href: "https://api.slack.com/messaging/webhooks", target: "_blank", rel: "noreferrer", text: "incoming webhook" }), " for the channel, then paste its URL above."),
              ],
        ]
      : el(
          "p",
          { class: "hint", text: slackServers.some(slackUsable) ? "Post alerts through a server you've connected, so there's no webhook to set up." : "Post alerts to a channel through an incoming webhook." },
        ),
  );

  const email = el(
    "section",
    { class: "panel channel" },
    el(
      "div",
      { class: "top" },
      el("h2", { text: "Email" }),
      toggle("", !!alerts.email, (on) => {
        if (on) alerts.email = { to: [], from: "", smtp: { host: "", port: 587, username: "", password: "${SMTP_PASSWORD}", security: "starttls" } };
        else delete alerts.email;
        renderWizard();
      }),
    ),
    alerts.email
      ? el(
          "div",
          { class: "fields" },
          textField("To", "f-to", (alerts.email.to || []).join(", "), (v) => (alerts.email.to = v.split(",").map((s) => s.trim()).filter(Boolean)), "oncall@example.com"),
          textField("From", "f-from", alerts.email.from, (v) => (alerts.email.from = v), "lumo-hunt@example.com"),
          textField("SMTP server", "f-host", smtp.host, (v) => (smtp.host = v), "smtp.example.com"),
          textField("Port", "f-port", smtp.port ?? "", (v) => (v ? (smtp.port = Number(v)) : delete smtp.port), "587"),
          textField("Username", "f-user", smtp.username || "", (v) => (v ? (smtp.username = v) : delete smtp.username)),
          el(
            "div",
            { class: "field" },
            el("label", { for: "f-pass", text: "The password is kept as" }),
            el("input", {
              type: "text",
              id: "f-pass",
              value: smtpVar || "",
              placeholder: "SMTP_PASSWORD",
              oninput: (e) => {
                const v = e.target.value.trim();
                if (v) smtp.password = "${" + v.replace(/[^A-Za-z0-9_]/g, "") + "}";
                else delete smtp.password;
                checkEnv([slackVar || "", envName(smtp.password) || ""]);
              },
            }),
            smtpVar ? envStatus(smtpVar, "env-smtp") : el("span", { id: "env-smtp" }),
          ),
          el(
            "div",
            { class: "field" },
            el("label", { for: "f-sec", text: "Security" }),
            el(
              "select",
              { id: "f-sec", value: smtp.security || "starttls", onchange: (e) => (smtp.security = e.target.value) },
              el("option", { value: "starttls", text: "STARTTLS (usually port 587)" }),
              el("option", { value: "tls", text: "TLS (usually port 465)" }),
              el("option", { value: "none", text: "None (a relay on this machine)" }),
            ),
          ),
        )
      : el("p", { class: "hint", text: "Send alerts over SMTP." }),
  );

  return el(
    "div",
    { class: "stack" },
    el(
      "div",
      { class: "channels" },
      el(
        "section",
        { class: "panel channel" },
        el("h2", { text: "Alert from" }),
        seg("notify", ["info", "warning", "critical"], d.notify, (v) => ((d.notify = v), renderWizard())),
        el("p", { class: "hint", text: { info: "Everything triage finds.", warning: "Problems worth a look soon. The usual choice.", critical: "Only what needs someone now." }[d.notify] }),
      ),
      el(
        "section",
        { class: "panel channel" },
        el("h2", { text: "Poll every" }),
        seg("interval", INTERVALS.slice(0, 5), d.interval, (v) => ((d.interval = v), renderWizard())),
        el("p", { class: "hint", text: "Sources can poll more or less often; set that on each source." }),
      ),
      el("div"),
    ),
    el("div", { class: "channels" }, desktop, slack, email),
    el(
      "section",
      { class: "panel" },
      el("h2", {}, "What matters in this project"),
      el("p", { class: "hint", text: "Triage reads this every time: what hurts users most, what's expected noise, where problems usually start in the code." }),
      el("textarea", {
        rows: 5,
        value: d.instructions || "",
        placeholder: "Checkout and sign-in errors matter most. Ignore errors from staging. Timeouts from the nightly export are expected.",
        oninput: (e) => (e.target.value.trim() ? (d.instructions = e.target.value) : delete d.instructions),
      }),
    ),
    d.sources.some((s) => s.kind === "signals") ? discoverPanel() : null,
  );
}

function textField(label, id, value, change, placeholder) {
  return el("div", { class: "field" }, el("label", { for: id, text: label }), el("input", { type: "text", id, value: value ?? "", placeholder, oninput: (e) => change(e.target.value.trim()) }));
}

// --- step 3: save

function finalConfig() {
  const d = clone(wiz.draft);
  for (const s of d.sources) {
    if (!s.interval) delete s.interval;
    if (!s.args && !s.feed && !s.url) s.args = {};
  }
  if (d.alerts.slack) {
    if (d.alerts.slack.server) {
      delete d.alerts.slack.webhook;
      if (!d.alerts.slack.args) d.alerts.slack.args = {};
    } else {
      delete d.alerts.slack.server;
      delete d.alerts.slack.tool;
      delete d.alerts.slack.args;
    }
  }
  if (d.alerts.email) {
    const smtp = d.alerts.email.smtp;
    if (!smtp.username) delete smtp.username;
    if (!smtp.password) delete smtp.password;
  }
  if (!d.alerts.desktop) delete d.alerts.desktop;
  if (d.discover) {
    if (!d.discover.instructions) delete d.discover.instructions;
    if (!Object.keys(d.discover).length) delete d.discover;
  }
  return d;
}

// The order the page's server writes hunt.json in (KEY_ORDER in hunt_page.rs).
const KEY_ORDER = ["name", "kind", "server", "tool", "feed", "url", "interval", "notify", "model", "page", "instructions", "sources", "args", "alerts", "desktop", "slack", "email", "webhook", "to", "from", "smtp", "host", "port", "username", "password", "security", "discover", "evidence", "min_signals", "min_sources", "digest", "every"];

// The alert's own keys go first inside `alerts.slack`.
const SLACK_ORDER = ["server", "tool", "args", "webhook"];

function orderedJson(v, indent = 0, order) {
  const pad = (n) => "  ".repeat(n);
  if (Array.isArray(v) && v.length) {
    const line = JSON.stringify(v);
    if (v.every((x) => x === null || typeof x !== "object") && line.length <= 72) return line;
    return "[\n" + v.map((x) => pad(indent + 1) + orderedJson(x, indent + 1)).join(",\n") + "\n" + pad(indent) + "]";
  }
  if (v && typeof v === "object" && !Array.isArray(v) && Object.keys(v).length) {
    const rank = (k) => ((order || KEY_ORDER).includes(k) ? (order || KEY_ORDER).indexOf(k) : (order || KEY_ORDER).length);
    const keys = Object.keys(v).sort((a, b) => rank(a) - rank(b) || (a < b ? -1 : a > b ? 1 : 0));
    return "{\n" + keys.map((k) => pad(indent + 1) + JSON.stringify(k) + ": " + orderedJson(v[k], indent + 1, k === "slack" ? SLACK_ORDER : undefined)).join(",\n") + "\n" + pad(indent) + "}";
  }
  return JSON.stringify(v);
}

function stepSave() {
  const d = finalConfig();
  const channels = [d.alerts.desktop && "desktop", d.alerts.slack && "Slack", d.alerts.email && "email"].filter(Boolean);
  const untried = d.sources.filter((s) => !wiz.tries[s.name]).length;
  const failed = d.sources.filter((s) => wiz.tries[s.name] && wiz.tries[s.name].is_error).length;
  const running = wiz.saved ? wiz.saved.running : wiz.data.running;

  let actions;
  if (dirty() || !wiz.original) {
    actions = el(
      "div",
      { class: "actions" },
      el("button", {
        class: "pixel-btn",
        type: "button",
        text: wiz.busy ? "Saving…" : "Save and trust",
        disabled: wiz.busy,
        onclick: saveDraft,
      }),
    );
  } else if (running) {
    actions = el(
      "div",
      {},
      el("div", { class: "notice inline ok", text: "Saved. The running hunt picked it up." }),
      el("button", { class: "pixel-btn", type: "button", text: "Back to the hunt", onclick: leaveSetup }),
    );
  } else {
    actions = el(
      "div",
      {},
      el("div", { class: "notice inline ok", text: "Saved and trusted. Start the hunt to have it poll in the background." }),
      el(
        "div",
        { class: "actions" },
        el("button", {
          class: "pixel-btn",
          type: "button",
          text: wiz.busy ? "Starting…" : "Start hunting",
          disabled: wiz.busy,
          onclick: async () => {
            wiz.busy = true;
            renderWizard();
            try {
              const r = await api("/api/start", {});
              if (r.url) {
                location.href = r.url;
                return;
              }
              wiz.startNote = "Started. `lumo hunt page` opens its page.";
            } catch (e) {
              wiz.startNote = e.message;
            }
            wiz.busy = false;
            renderWizard();
          },
        }),
        el("button", { class: "pixel-btn ghost", type: "button", text: "Not now", onclick: leaveSetup }),
      ),
    );
  }

  return el(
    "div",
    { class: "review" },
    el(
      "section",
      { class: "panel" },
      el("h2", {}, el("span", { class: "h-num", text: "01" }), "What the hunt will do"),
      el(
        "ul",
        { class: "facts" },
        el("li", {}, el("span", { class: "k", text: "Watch" }), el("span", { text: d.sources.map((s) => s.name).join(", ") || "nothing yet" })),
        el("li", {}, el("span", { class: "k", text: "Poll" }), el("span", { text: "every " + d.interval + (d.sources.some((s) => s.interval) ? ", some sources on their own schedule" : "") })),
        el("li", {}, el("span", { class: "k", text: "Alert" }), el("span", { text: (channels.length ? channels.join(", ") : "nowhere, only the log") + ", from " + d.notify + " up" })),
        el("li", {}, el("span", { class: "k", text: "Triage" }), el("span", { text: d.instructions ? cut(d.instructions, 160) : "with no project notes" })),
        d.sources.some((s) => s.kind === "signals") ? el("li", {}, el("span", { class: "k", text: "Discover" }), el("span", { text: discoverSummary(d) })) : null,
      ),
      failed ? el("div", { class: "notice inline", text: plural(failed, "source") + " failed when tried. The hunt will say so if it keeps failing." }) : null,
      untried ? el("p", { class: "hint", text: plural(untried, "source") + " not tried yet." }) : null,
      el("p", { class: "hint" }, "Saving writes ", el("code", { text: ".lumo/hunt.json" }), " and trusts it, since you've just reviewed it. Editing it by hand later needs ", el("code", { text: "lumo trust" }), " again."),
      wiz.startNote ? el("div", { class: "notice inline", text: wiz.startNote }) : null,
      actions,
    ),
    previewPanel(d),
    el("section", { class: "panel wide" }, el("h2", {}, el("span", { class: "h-num", text: "03" }), ".lumo/hunt.json"), el("pre", { class: "out", text: orderedJson(d) })),
  );
}

// What triage makes of each source right now: the quickest way to tell whether the hunt is
// tuned before it starts alerting anyone.
let previewTimer;

async function runPreview(d) {
  try {
    wiz.preview = await api("/api/preview", d);
    wiz.previewError = null;
  } catch (e) {
    wiz.previewError = e.message;
  }
  renderWizard();
  pollPreview();
}

function pollPreview() {
  clearTimeout(previewTimer);
  if (!wiz.preview || !wiz.preview.running) return;
  previewTimer = setTimeout(async () => {
    try {
      wiz.preview = await api("/api/preview");
    } catch {
      // Try again on the next tick.
    }
    if (wiz.step === 2 && !wiz.editing) {
      const panel = $("preview-panel");
      if (panel) panel.replaceWith(previewPanel(finalConfig()));
    }
    pollPreview();
  }, 1500);
}

function previewPanel(d) {
  const p = wiz.preview;
  const running = p && p.running;
  const head = el(
    "div",
    { class: "top" },
    el("h2", {}, el("span", { class: "h-num", text: "02" }), "What it would find right now"),
    wiz.data.preview
      ? el("button", {
          class: "pixel-btn small" + (p ? " ghost" : ""),
          type: "button",
          text: running ? "Triaging…" : p ? "Run it again" : "Run it once",
          disabled: running,
          onclick: () => runPreview(d),
        })
      : null,
  );
  let body;
  if (!wiz.data.preview) {
    body = el("p", { class: "hint", text: "The preview needs a model to triage with. Sign in with `lumo login`, then run `lumo hunt setup` again." });
  } else if (wiz.previewError) {
    body = el("div", { class: "notice inline", text: wiz.previewError });
  } else if (!p) {
    body = el("p", { class: "hint", text: "Polls every source once and has triage read it, as the hunt would. Nothing is sent or saved, so you can tune the sources and instructions until it flags the right things." });
  } else {
    const rows = p.sources || [];
    const all = rows.flatMap((r) => r.findings || []);
    const alerting = all.filter((f) => f.alert).length;
    body = [
      !running && rows.length
        ? el("p", { class: "preview-sum", text: alerting ? plural(alerting, "alert") + " would go out now, from " + plural(all.length, "finding") + "." : all.length ? plural(all.length, "finding") + ", none at " + d.notify + " or above, so no alerts." : "Nothing wrong found. All quiet." })
        : null,
      el(
        "ul",
        { class: "preview" },
        rows.map((r) =>
          el(
            "li",
            {},
            el(
              "div",
              { class: "row" },
              el("span", { class: "led " + (r.status === "done" ? "ok" : r.status === "running" ? "busy" : r.status === "skipped" ? "idle" : "err") }),
              el("span", { class: "sname", text: r.source }),
              el("span", { class: "meta", text: r.status === "running" ? "polling and triaging…" : r.status === "done" ? (r.findings.length ? plural(r.findings.length, "finding") : "nothing wrong") + " · read " + (r.chars || 0).toLocaleString() + " characters" : r.error || r.status }),
            ),
            (r.findings || []).map((f) =>
              el(
                "div",
                { class: "finding" },
                el("span", { class: "chip " + f.severity, text: f.severity }),
                el("span", { class: "ftitle", text: f.title }),
                f.alert ? el("span", { class: "chip outline", text: "would alert (" + f.alert + ")" }) : f.muted ? el("span", { class: "chip outline", text: "muted" }) : null,
                f.summary ? el("p", { class: "fsum", text: f.summary }) : null,
              ),
            ),
          ),
        ),
      ),
    ];
  }
  return el("section", { class: "panel", id: "preview-panel" }, head, body);
}

// ------------------------------------------------------------------------------ start

setView(START_VIEW);
refresh().then(() => {
  if (START_VIEW === "setup") openSetup();
  else if (START_INCIDENT) select(START_INCIDENT);
});
// Every 10s, or every 3s while a fix runs.
let ticks = 0;
setInterval(() => {
  const fixing = last && last.desk && last.desk.fixing && last.desk.fixing.length;
  if ((view === "monitor" || view === "discover") && (fixing || ++ticks % 3 === 0)) refresh();
}, 3500);
