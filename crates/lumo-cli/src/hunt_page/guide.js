"use strict";

// The guided setup: what the hunt is for, what to watch (the goals in lumo-core's hunt/goals.rs),
// connecting what a goal needs, and a question or two for each, in place of picking servers and
// filling in tool arguments. The advanced view in app.js still does that; this builds on its
// helpers (el, api, presetsFor, fitArgs, tryResult, editor, watching…) and its `wiz` state.

const INTENTS = [
  { id: "problems", title: "Catch problems", text: "Errors, failing CI, bug reports and alerts, triaged against the code." },
  { id: "signals", title: "Find what to build", text: "Feature requests, feedback, reviews and competitors' news, grouped into needs." },
  { id: "both", title: "Both", text: "Watch for problems and collect what people ask for." },
];

const EVIDENCE = [
  [3, "A few (3)"],
  [5, "Some (5)"],
  [10, "Lots (10)"],
];

const DIGESTS = [
  ["1d", "Daily"],
  ["7d", "Weekly"],
  ["never", "Never"],
];

function newGuide() {
  return { intent: null, picked: [], choice: {}, args: {}, lookups: {}, tried: {}, added: {}, more: {}, web: {}, connect: null };
}

function goals() {
  return wiz.data.goals || [];
}

function goalById(id) {
  return goals().find((g) => g.id === id);
}

function fitsIntent(goal) {
  const i = wiz.guide.intent;
  return i === "both" || goal.kind === i;
}

// The ready-made sources that watch `goal`, on servers that work.
function matchesFor(goal) {
  const out = [];
  for (const id of goal.presets) {
    const preset = (window.HUNT_PRESETS || []).find((p) => p.id === id);
    if (!preset) continue;
    for (const srv of wiz.data.servers || []) {
      if (srv.error) continue;
      for (const m of presetsFor(srv)) if (m.preset === preset) out.push({ srv, preset, tool: m.tool });
    }
  }
  return out;
}

function connectorsFor(goal) {
  return goal.connectors.map((id) => (wiz.data.connectors || []).find((c) => c.id === id)).filter(Boolean);
}

// Sources in the draft that came from this goal's presets, or, for a feed or page goal, from the web.
function watchingFor(goal) {
  return wiz.draft.sources.filter((s) => {
    if (goal.web) return (s.feed || s.url) && (wiz.guide.added[goal.id] || []).includes(s.name);
    const p = presetOf(s);
    return p && goal.presets.includes(p.id);
  });
}

function goalStatus(goal) {
  const watched = watchingFor(goal);
  if (watched.length) return { led: "ok", text: "Watching " + watched.map((s) => s.name).join(", ") };
  const matches = matchesFor(goal);
  if (matches.length) {
    const names = [...new Set(matches.map((m) => m.srv.display_name || m.srv.name))];
    return { led: "ok", text: "Ready, from your " + names.join(" or ") };
  }
  if (goal.web === "app_store") return { led: "idle", text: "Nothing to connect: Apple publishes reviews as a feed" };
  if (goal.web) return { led: "idle", text: "Nothing to connect: give its address" };
  const names = connectorsFor(goal).map((c) => c.name);
  return { led: "idle", text: names.length ? "Connect " + orList(names) : "Needs an MCP server that has it" };
}

function orList(names) {
  return names.length > 1 ? names.slice(0, -1).join(", ") + " or " + names[names.length - 1] : names[0] || "";
}

function num(n) {
  return String(n).padStart(2, "0");
}

// ------------------------------------------------------------------------------ the step

function stepGuide() {
  if (wiz.editing) return el("div", { class: "stack" }, editor(), watching());
  const g = wiz.guide;
  let n = 1;
  const parts = [intentPanel(n++)];
  if (g.intent) parts.push(goalsPanel(n++));
  for (const id of g.picked) {
    const goal = goalById(id);
    if (goal && fitsIntent(goal)) parts.push(goalSetup(goal, n++));
  }
  const signals = wiz.draft.sources.some((s) => s.kind === "signals") || g.picked.some((id) => (goalById(id) || {}).kind === "signals" && fitsIntent(goalById(id)));
  if (g.intent && signals) parts.push(discoverPanel(n++));
  parts.push(watching());
  parts.push(
    el(
      "div",
      { class: "mode-switch" },
      el("button", {
        class: "link-btn",
        type: "button",
        text: "Advanced: pick from every server and tool →",
        onclick: () => {
          wiz.advanced = true;
          renderWizard();
        },
      }),
      el("span", { class: "hint", text: "For a tool there's no question for here, or arguments the questions don't cover." }),
    ),
  );
  return el("div", { class: "stack" }, parts);
}

function intentPanel(n) {
  const g = wiz.guide;
  return el(
    "section",
    { class: "panel" },
    el("h2", {}, el("span", { class: "h-num", text: num(n) }), "What should the hunt do?"),
    el(
      "div",
      { class: "intents", role: "radiogroup" },
      INTENTS.map((i) =>
        el(
          "button",
          {
            type: "button",
            class: "intent" + (g.intent === i.id ? " on" : ""),
            role: "radio",
            "aria-checked": g.intent === i.id ? "true" : "false",
            onclick: () => {
              g.intent = i.id;
              renderWizard();
            },
          },
          el("strong", { text: i.title }),
          el("span", { text: i.text }),
        ),
      ),
    ),
  );
}

function goalsPanel(n) {
  const g = wiz.guide;
  const shown = goals().filter(fitsIntent);
  const group = (kind, heading) => {
    const list = shown.filter((x) => x.kind === kind);
    if (!list.length) return null;
    return el(
      "div",
      {},
      g.intent === "both" ? el("h3", { text: heading }) : null,
      el(
        "div",
        { class: "goals" },
        list.map((goal) => {
          const on = g.picked.includes(goal.id);
          const st = goalStatus(goal);
          return el(
            "button",
            {
              type: "button",
              class: "goal" + (on ? " on" : ""),
              "aria-pressed": on ? "true" : "false",
              onclick: () => {
                g.picked = on ? g.picked.filter((x) => x !== goal.id) : [...g.picked, goal.id];
                renderWizard();
              },
            },
            el("span", { class: "tick", text: on ? "✓" : "" }),
            el("strong", { text: goal.title }),
            el("span", { class: "blurb", text: goal.blurb }),
            el("span", { class: "status" }, el("span", { class: "led " + st.led }), st.text),
          );
        }),
      ),
    );
  };
  return el(
    "section",
    { class: "panel" },
    el("h2", {}, el("span", { class: "h-num", text: num(n) }), "What do you want to watch?"),
    el("p", { class: "hint", text: "Pick as many as you like. Each one gets a question or two below." }),
    group("problems", "Problems"),
    group("signals", "What to build"),
  );
}

// ------------------------------------------------------------------------------ one goal

function goalSetup(goal, n) {
  const added = (wiz.guide.added[goal.id] || []).filter((name) => wiz.draft.sources.some((s) => s.name === name));
  const head = el(
    "div",
    { class: "top" },
    el("h2", {}, el("span", { class: "h-num", text: num(n) }), goal.title),
    el("span", { class: "chip kind", text: goal.kind === "signals" ? "what to build" : "problems" }),
  );
  const g = wiz.guide;
  if (added.length && !g.more[goal.id]) {
    return el(
      "section",
      { class: "panel goal-setup" },
      head,
      el("div", { class: "notice inline ok", text: "Added " + added.join(", ") + "." }),
      el("button", { class: "link-btn", type: "button", text: "+ Add another", onclick: () => ((g.more[goal.id] = true), renderWizard()) }),
    );
  }
  const note = added.length ? el("div", { class: "notice inline ok", text: "Added " + added.join(", ") + "." }) : null;
  let body;
  if (goal.web) body = webSetup(goal);
  else {
    const matches = matchesFor(goal);
    body = matches.length ? presetSetup(goal, matches) : connectSetup(goal);
  }
  return el("section", { class: "panel goal-setup" }, head, note, body);
}

function presetSetup(goal, matches) {
  const g = wiz.guide;
  const at = Math.min(g.choice[goal.id] || 0, matches.length - 1);
  const m = matches[at];
  if (!g.args[goal.id]) {
    g.args[goal.id] = fitArgs(m.preset.args({ repo: wiz.data.repo }), m.tool.schema);
    loadGuideLookups(goal, m);
  }
  const args = g.args[goal.id];
  const props = (m.tool.schema && m.tool.schema.properties) || {};
  const pick =
    matches.length > 1
      ? el(
          "div",
          { class: "field wide" },
          el("label", { for: "g-with-" + goal.id, text: "Watch it with" }),
          el(
            "select",
            {
              id: "g-with-" + goal.id,
              value: String(at),
              onchange: (e) => {
                g.choice[goal.id] = Number(e.target.value);
                delete g.args[goal.id];
                delete g.tried[goal.id];
                renderWizard();
              },
            },
            matches.map((x, i) => el("option", { value: String(i), text: x.preset.title + " · " + (x.srv.display_name || x.srv.name) })),
          ),
        )
      : el("p", { class: "hint" }, m.preset.blurb + " From ", el("code", { text: m.srv.name + " · " + m.tool.name }), ".");
  const questions = questionKeys(m, args).map((k) => question(goal, m, k, props[k] || {}, args));
  const tried = g.tried[goal.id];
  return el(
    "div",
    {},
    pick,
    matches.length > 1 ? el("p", { class: "hint", text: m.preset.blurb }) : null,
    questions.length ? el("div", { class: "fields questions" }, questions) : el("p", { class: "hint", text: "Nothing to ask: it's ready to add." }),
    el(
      "div",
      { class: "actions" },
      el("button", {
        class: "pixel-btn ghost",
        type: "button",
        text: wiz.busy ? "Trying…" : "Try it",
        disabled: !m.tool.tryable || wiz.busy,
        onclick: async () => {
          wiz.busy = true;
          renderWizard();
          g.tried[goal.id] = await api("/api/try", { server: m.srv.name, tool: m.tool.name, args: cleanArgs(args) }).catch((e) => ({ is_error: true, output: e.message, chars: 0 }));
          wiz.busy = false;
          renderWizard();
        },
      }),
      el("button", { class: "pixel-btn", type: "button", text: "Add to the hunt", onclick: () => addPreset(goal, m) }),
      el("button", {
        class: "link-btn",
        type: "button",
        text: "Customise…",
        onclick: () => {
          const source = newSource(m, args);
          wiz.editing = { index: -1, source, tool: m.tool, preset: m.preset, autoName: true, json: false, lookups: {}, result: tried || null, error: null };
          renderWizard();
          loadLookups(wiz.editing);
        },
      }),
    ),
    tryResult(tried),
  );
}

// What to ask about a ready-made source: its own questions, else the arguments it shows first
// that are still empty.
function questionKeys(m, args) {
  const ask = Object.keys(m.preset.ask || {}).filter((k) => k in args);
  if (ask.length) return ask;
  return (m.preset.focus || []).filter((k) => k in args && (args[k] === "" || args[k] === undefined));
}

function question(goal, m, key, prop, args) {
  const id = "g-" + goal.id + "-" + key;
  const label = (m.preset.ask && m.preset.ask[key]) || key;
  const type = propType(prop);
  const cur = args[key];
  const set = (v) => (args[key] = v);
  const options = wiz.guide.lookups[m.srv.name + ":" + m.preset.id + ":" + key];
  let input;
  if (options && options.length) {
    const known = options.some((o) => o.value === String(cur ?? ""));
    input = el(
      "select",
      { id, value: cur === undefined ? "" : String(cur), onchange: (e) => set(e.target.value) },
      el("option", { value: "", text: "Pick one…" }),
      !known && cur ? el("option", { value: String(cur), text: String(cur) }) : null,
      options.map((o) => el("option", { value: o.value, text: o.label === o.value ? o.value : o.label + " (" + o.value + ")" })),
    );
  } else if (prop.enum) {
    input = el("select", { id, value: cur === undefined ? "" : String(cur), onchange: (e) => set(prop.enum.find((x) => String(x) === e.target.value) ?? "") }, el("option", { value: "", text: "—" }), prop.enum.map((v) => el("option", { value: String(v), text: String(v) })));
  } else if (type === "array" || Array.isArray(cur)) {
    input = el("input", {
      type: "text",
      id,
      value: Array.isArray(cur) ? cur.join(", ") : cur ?? "",
      placeholder: "comma, separated",
      oninput: (e) => set(e.target.value.split(",").map((s) => s.trim()).filter(Boolean)),
    });
  } else if (type === "integer" || type === "number") {
    input = el("input", { type: "number", id, value: cur ?? "", oninput: (e) => set(e.target.value === "" ? "" : Number(e.target.value)) });
  } else if (/jql|logql|expr|query/i.test(key)) {
    input = el("textarea", { id, class: "code", rows: 3, value: cur ?? "", oninput: (e) => set(e.target.value) });
  } else {
    input = el("input", { type: "text", id, value: cur ?? "", autocomplete: "off", oninput: (e) => set(e.target.value) });
  }
  return el("div", { class: "field" + (input.tagName === "TEXTAREA" ? " wide" : "") }, el("label", { for: id, text: label }), input);
}

// Keys that would reach an object's prototype if assigned to.
const UNSAFE_KEYS = new Set(["__proto__", "constructor", "prototype"]);

async function loadGuideLookups(goal, m) {
  const lookups = m.preset.lookup || {};
  for (const [key, spec] of Object.entries(lookups)) {
    if (UNSAFE_KEYS.has(key)) continue;
    if (!m.srv.tools.some((t) => t.name === spec.tool && t.tryable)) continue;
    try {
      const r = await api("/api/try", { server: m.srv.name, tool: spec.tool, args: spec.args });
      if (r.is_error) continue;
      const options = optionsFrom(r.output, spec);
      wiz.guide.lookups[m.srv.name + ":" + m.preset.id + ":" + key] = options;
      const args = wiz.guide.args[goal.id];
      if (args && options.length === 1 && !args[key]) args[key] = options[0].value;
      if (view === "setup" && wiz.step === 0 && !wiz.editing) renderWizard();
    } catch {
      // The question still takes typing.
    }
  }
}

function cleanArgs(args) {
  return Object.fromEntries(Object.entries(args).filter(([, v]) => v !== "" && v !== undefined && !(Array.isArray(v) && !v.length)));
}

function newSource(m, args) {
  const clean = cleanArgs(args);
  const source = { name: uniqueName(presetName(m.preset, clean)), server: m.srv.name, tool: m.tool.name, args: clean };
  if (m.preset.signals) source.kind = "signals";
  if (m.preset.interval !== wiz.draft.interval) source.interval = m.preset.interval;
  return source;
}

function addPreset(goal, m) {
  const g = wiz.guide;
  const args = g.args[goal.id];
  const required = ((m.tool.schema && m.tool.schema.required) || []).filter((k) => args[k] === "" || args[k] === undefined || (Array.isArray(args[k]) && !args[k].length));
  if (required.length) {
    wiz.flash = null;
    wiz.error = null;
    g.tried[goal.id] = { is_error: true, chars: 0, output: "Still needed: " + required.map((k) => (m.preset.ask && m.preset.ask[k]) || k).join(" ") };
    renderWizard();
    return;
  }
  addSource(goal, newSource(m, args), g.tried[goal.id]);
  delete g.args[goal.id];
}

function addSource(goal, source, tried) {
  const g = wiz.guide;
  wiz.draft.sources.push(source);
  if (tried && !tried.is_error) wiz.tries[source.name] = tried;
  g.added[goal.id] = [...(g.added[goal.id] || []), source.name];
  g.more[goal.id] = false;
  delete g.tried[goal.id];
  changed();
}

// ------------------------------------------------------------------------------ connecting

function connectSetup(goal) {
  const g = wiz.guide;
  const list = connectorsFor(goal);
  const mine = (wiz.data.servers || []).filter((s) => list.some((c) => c.server === s.name));
  const broken = mine.filter((s) => s.error);
  const working = mine.filter((s) => !s.error);
  if (g.connect && g.connect.goal === goal.id) return connectForm(goal);
  return el(
    "div",
    {},
    working.length
      ? el(
          "div",
          { class: "notice inline" },
          orList(working.map((s) => s.display_name || s.name)) + " is connected, but there's no question here for its tools yet. ",
          el("button", { class: "link-btn", type: "button", text: "Pick one of its tools in Advanced", onclick: () => ((wiz.advanced = true), (wiz.server = working[0].name), renderWizard()) }),
        )
      : null,
    el("p", { class: "hint", text: list.length ? "None of your MCP servers can watch this yet. Connect one, and sign in if it asks:" : "None of your MCP servers can watch this. Add one that can with `lumo mcp add`, then open setup again." }),
    broken.map((s) => el("div", { class: "notice inline", text: (s.display_name || s.name) + " is set up but isn't working: " + cut(s.error, 200) })),
    el(
      "div",
      { class: "connectors" },
      list.map((c) =>
        el(
          "div",
          { class: "preset" },
          el("div", { class: "top" }, el("h4", { text: c.name }), c.added ? el("span", { class: "chip outline", text: "set up" }) : null),
          el("p", { text: c.description }),
          c.requires ? el("span", { class: "tool", text: "Needs " + c.requires }) : null,
          el("button", {
            class: "pixel-btn small",
            type: "button",
            text: c.added ? "Connect again" : "Connect " + c.name,
            onclick: () => {
              const values = {};
              for (const f of c.fields) values[f.key] = f.default || (f.choices[0] && f.choices[0].value) || "";
              g.connect = { goal: goal.id, id: c.id, values, job: null, error: null };
              renderWizard();
            },
          }),
        ),
      ),
    ),
  );
}

function connectForm(goal) {
  const g = wiz.guide;
  const cn = g.connect;
  const c = (wiz.data.connectors || []).find((x) => x.id === cn.id);
  const job = cn.job;
  const running = job && job.running;
  const fields = c.fields.map((f) => {
    const id = "c-" + c.id + "-" + f.key;
    const input = f.choices.length
      ? el("select", { id, value: cn.values[f.key], onchange: (e) => (cn.values[f.key] = e.target.value) }, f.choices.map((o) => el("option", { value: o.value, text: o.label })))
      : el("input", { id, type: f.secret ? "password" : "text", autocomplete: "off", value: cn.values[f.key] || "", oninput: (e) => (cn.values[f.key] = e.target.value) });
    return el("div", { class: "field" }, el("label", { for: id }, f.label, f.optional ? null : el("span", { class: "req", text: "*" })), input, f.hint ? el("span", { class: "hint", text: f.hint }) : null);
  });
  const done = job && !job.running;
  return el(
    "div",
    { class: "connect-form" },
    el("h3", { text: "Connect " + c.name }),
    c.requires ? el("p", { class: "hint", text: "Needs " + c.requires + "." }) : null,
    done ? null : el("div", { class: "fields" }, fields),
    cn.error ? el("div", { class: "notice inline", text: cn.error }) : null,
    job ? el("ul", { class: "connect-log" }, (job.messages || []).map((m) => el("li", {}, linkify(m)))) : null,
    done && job.result ? el("div", { class: "notice inline" + (job.connected ? " ok" : ""), text: job.result }) : null,
    done && job.error ? el("div", { class: "notice inline", text: job.error }) : null,
    done && job.connected && job.hunting ? el("p", { class: "hint", text: "The hunt that's running now started before " + c.name + " was connected: restart it (`lumo hunt stop`, then `lumo hunt start`) once you've saved, so it polls what you add." }) : null,
    el(
      "div",
      { class: "actions" },
      done
        ? el("button", { class: "pixel-btn", type: "button", text: job.connected ? "Carry on" : "Back", onclick: () => ((g.connect = null), renderWizard()) })
        : el("button", { class: "pixel-btn", type: "button", text: running ? "Connecting…" : "Connect", disabled: running, onclick: () => startConnect() }),
      running || done ? null : el("button", { class: "link-btn", type: "button", text: "Cancel", onclick: () => ((g.connect = null), renderWizard()) }),
    ),
    el("p", { class: "hint", text: "Like `lumo mcp add`: it's saved to your MCP settings, tokens in your keychain, and you sign in in the browser if the server asks." }),
  );
}

async function startConnect() {
  const cn = wiz.guide.connect;
  cn.error = null;
  try {
    cn.job = await api("/api/connect", { id: cn.id, values: cn.values });
  } catch (e) {
    cn.error = e.message;
  }
  renderWizard();
  if (cn.job && cn.job.running) followConnect(cn);
}

function followConnect(cn) {
  setTimeout(async () => {
    if (wiz.guide.connect !== cn) return;
    try {
      cn.job = await api("/api/connect");
    } catch {
      // Ask again next time.
    }
    if (cn.job && !cn.job.running) {
      try {
        const data = await api("/api/setup");
        wiz.data = data;
      } catch (e) {
        cn.error = e.message;
      }
    }
    if (view === "setup" && wiz.step === 0) renderWizard();
    if (cn.job && cn.job.running) followConnect(cn);
  }, 1000);
}

function linkify(text) {
  return String(text)
    .split(/(https?:\/\/\S+)/)
    .map((part, i) => (i % 2 ? el("a", { href: part, target: "_blank", rel: "noopener noreferrer", text: part }) : part));
}

// ------------------------------------------------------------------------------ feeds and pages

function webSetup(goal) {
  const g = wiz.guide;
  const w = g.web[goal.id] || (g.web[goal.id] = { address: "", country: "", as: "" });
  const id = "w-" + goal.id;
  const field = (label, input, hint) => el("div", { class: "field wide" }, el("label", { for: input.id, text: label }), input, hint ? el("span", { class: "hint", text: hint }) : null);
  const address = el("input", { id, type: "text", autocomplete: "off", value: w.address, oninput: (e) => ((w.address = e.target.value.trim()), delete g.tried[goal.id]) });
  let fields;
  if (goal.web === "app_store") {
    address.placeholder = "https://apps.apple.com/us/app/your-app/id123456789";
    fields = [field("The app's App Store link, or its id", address, "Reviews come from Apple's public feed for that app, newest first.")];
  } else if (goal.web === "feed") {
    address.placeholder = "https://github.com/owner/repo/releases.atom";
    fields = [field("The feed's address", address, "An RSS or Atom feed: a GitHub repository's releases.atom, a blog's or a changelog's feed.")];
  } else {
    address.placeholder = "https://example.com/roadmap";
    fields = [
      field("Its address", address, "A public page: one item per heading. A feed (RSS or Atom) works too: one item per entry."),
      el("div", { class: "field" }, el("label", { text: "It's" }), choice("as-" + goal.id, [["", "Work it out"], ["feed", "A feed"], ["page", "A web page"]], w.as, (v) => ((w.as = v), renderWizard()))),
    ];
  }
  const source = webSource(goal, w);
  const tried = g.tried[goal.id];
  return el(
    "div",
    {},
    el("div", { class: "fields questions" }, fields),
    el(
      "div",
      { class: "actions" },
      el("button", {
        class: "pixel-btn ghost",
        type: "button",
        text: wiz.busy ? "Reading…" : "Try it",
        disabled: wiz.busy,
        onclick: async () => {
          const s = webSource(goal, w);
          if (!s) return renderWizard();
          wiz.busy = true;
          renderWizard();
          g.tried[goal.id] = await api("/api/try", { feed: s.feed, url: s.url }).catch((e) => ({ is_error: true, output: e.message, chars: 0 }));
          wiz.busy = false;
          renderWizard();
        },
      }),
      el("button", {
        class: "pixel-btn",
        type: "button",
        text: "Add to the hunt",
        onclick: () => {
          const s = webSource(goal, w);
          if (!s) {
            g.tried[goal.id] = { is_error: true, chars: 0, output: goal.web === "app_store" ? "That isn't an App Store link or an app's id." : "Give its address, starting with https://." };
            return renderWizard();
          }
          addSource(goal, s, tried);
          g.web[goal.id] = { address: "", country: "", as: "" };
        },
      }),
    ),
    source && source.feed !== w.address && source.url !== w.address ? el("p", { class: "hint" }, "Reads ", el("code", { text: source.feed || source.url })) : null,
    tryResult(tried),
  );
}

// The source a feed or page goal's answers make, or null while they don't make one.
function webSource(goal, w) {
  const a = w.address;
  if (!a) return null;
  let s;
  if (goal.web === "app_store") {
    const id = (/id(\d{5,})/.exec(a) || /^(\d{5,})$/.exec(a) || [])[1];
    if (!id) return null;
    const country = (/apple\.com\/([a-z]{2})\//i.exec(a) || [])[1] || "us";
    s = { name: "app-reviews", feed: "https://itunes.apple.com/" + country.toLowerCase() + "/rss/customerreviews/id=" + id + "/sortBy=mostRecent/xml" };
  } else {
    if (!/^https?:\/\/[^\s/]+/i.test(a)) return null;
    const feed = goal.web === "feed" || w.as === "feed" || (w.as !== "page" && /(\.atom|\.rss|\.xml|\/feed\/?|\/rss\/?)$/i.test(a));
    s = { name: webName(a, goal), [feed ? "feed" : "url"]: a };
  }
  s.name = uniqueName(s.name);
  s.kind = "signals";
  s.interval = "1d";
  return s;
}

function webName(address, goal) {
  let u;
  try {
    u = new URL(address);
  } catch {
    return goal.id;
  }
  const parts = u.pathname.split("/").filter(Boolean);
  if (/github\.com$/i.test(u.hostname) && parts.length >= 2) return parts[1] + "-releases";
  const host = u.hostname.replace(/^www\./, "").split(".")[0];
  return host + (goal.web === "feed" ? "-news" : "-" + (parts[0] || "page"));
}

// Editing a feed or page source that's already in the draft.
function webEditor(ed) {
  const src = ed.source;
  const isFeed = !!src.feed;
  const save = () => {
    const name = slug(src.name);
    if (wiz.draft.sources.some((s, j) => s.name === name && j !== ed.index)) {
      ed.error = "Another source is called " + name + ".";
      return renderWizard();
    }
    if (!/^https?:\/\//i.test(src.feed || src.url || "")) {
      ed.error = "Give its address, starting with https://.";
      return renderWizard();
    }
    src.name = name;
    wiz.draft.sources[ed.index] = src;
    if (ed.result) wiz.tries[name] = ed.result;
    wiz.editing = null;
    changed();
  };
  const intervalSelect = el(
    "select",
    { id: "f-every", value: src.interval || "", onchange: (e) => (e.target.value ? (src.interval = e.target.value) : delete src.interval) },
    el("option", { value: "", text: "The hunt's default (" + wiz.draft.interval + ")" }),
    [...INTERVALS, "1d", "7d"].map((i) => el("option", { value: i, text: "every " + i })),
  );
  return el(
    "section",
    { class: "panel" },
    el(
      "div",
      { class: "editor-head" },
      el("h2", { text: "Edit " + src.name }),
      el("button", { class: "link-btn", type: "button", text: "Cancel", onclick: () => ((wiz.editing = null), renderWizard()) }),
    ),
    ed.error ? el("div", { class: "notice inline", text: ed.error }) : null,
    el(
      "div",
      { class: "fields" },
      el("div", { class: "field" }, el("label", { for: "f-name", text: "Name" }), el("input", { type: "text", id: "f-name", value: src.name, oninput: (e) => (src.name = e.target.value) })),
      el("div", { class: "field" }, el("label", { for: "f-every", text: "Poll" }), intervalSelect),
      el(
        "div",
        { class: "field wide" },
        el("label", { for: "f-address", text: isFeed ? "Feed address" : "Page address" }),
        el("input", { type: "text", id: "f-address", value: src.feed || src.url || "", oninput: (e) => (isFeed ? (src.feed = e.target.value.trim()) : (src.url = e.target.value.trim())) }),
      ),
    ),
    el(
      "div",
      { class: "actions" },
      el("button", {
        class: "pixel-btn ghost",
        type: "button",
        text: wiz.busy ? "Reading…" : "Try it",
        disabled: wiz.busy,
        onclick: async () => {
          wiz.busy = true;
          renderWizard();
          ed.result = await tryIt({ ...src, name: slug(src.name) });
          wiz.busy = false;
          if (wiz.editing === ed) renderWizard();
        },
      }),
      el("button", { class: "pixel-btn", type: "button", text: "Save source", onclick: save }),
    ),
    tryResult(ed.result),
  );
}

// ------------------------------------------------------------------------------ discover

function choice(name, options, current, change) {
  return el(
    "div",
    { class: "seg", role: "radiogroup" },
    options.map(([value, label]) => el("label", {}, el("input", { type: "radio", name, value: String(value), checked: String(value) === String(current), onchange: () => change(value) }), el("span", { text: label }))),
  );
}

function discoverPanel(n) {
  const d = wiz.draft;
  const disc = d.discover || {};
  const own = () => (d.discover = d.discover || {});
  const bar = (disc.evidence && disc.evidence.min_signals) || 5;
  const digest = disc.digest === null ? "never" : (disc.digest && disc.digest.every) || "7d";
  return el(
    "section",
    { class: "panel" },
    el("h2", {}, n ? el("span", { class: "h-num", text: num(n) }) : null, "What to discover"),
    el("p", { class: "hint", text: "The hunt groups what these sources say into needs, with the evidence for each, and writes a brief for a need with enough of it. Nothing is decided for you." }),
    el(
      "div",
      { class: "field wide" },
      el("label", { for: "d-instructions", text: "What does the product care about, and what should it ignore?" }),
      el("textarea", {
        id: "d-instructions",
        rows: 3,
        value: disc.instructions || "",
        placeholder: "Collaboration and sharing matter most. Ignore pricing complaints.",
        oninput: (e) => (e.target.value.trim() ? (own().instructions = e.target.value) : delete own().instructions),
      }),
    ),
    el(
      "div",
      { class: "fields" },
      el(
        "div",
        { class: "field" },
        el("label", { text: "Evidence before a brief" }),
        choice("evidence", EVIDENCE, bar, (v) => {
          const e = { ...(own().evidence || {}), min_signals: v };
          if (v === 5) delete e.min_signals;
          if (Object.keys(e).length) own().evidence = e;
          else delete own().evidence;
          renderWizard();
        }),
        el("span", { class: "hint", text: "How many people asking for a need before it gets a brief on its own. You can ask for one sooner." }),
      ),
      el(
        "div",
        { class: "field" },
        el("label", { text: "A digest of new and growing needs" }),
        choice("digest", DIGESTS, digest, (v) => {
          if (v === "7d") delete own().digest;
          else own().digest = v === "never" ? null : { every: v };
          renderWizard();
        }),
        el("span", { class: "hint", text: "Sent where alerts go." }),
      ),
    ),
  );
}

function discoverSummary(d) {
  const disc = d.discover || {};
  const bar = (disc.evidence && disc.evidence.min_signals) || 5;
  const digest = disc.digest === null ? "no digest" : "a digest " + ({ "1d": "daily", "7d": "weekly" }[(disc.digest && disc.digest.every) || "7d"] || "every " + disc.digest.every);
  return "needs from " + plural(d.sources.filter((s) => s.kind === "signals").length, "source") + ", a brief at " + plural(bar, "signal") + ", " + digest;
}
