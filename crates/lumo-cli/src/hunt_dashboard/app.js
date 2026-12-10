"use strict";

// The token arrives in the link's fragment, which is never sent to a server. Keep it for this
// tab and take it out of the address bar.
const TOKEN_KEY = "lumo-hunt-dashboard-token";
const fragment = new URLSearchParams(location.hash.slice(1));
if (fragment.get("token")) sessionStorage.setItem(TOKEN_KEY, fragment.get("token"));
if (location.hash) history.replaceState(null, "", location.pathname);
const token = sessionStorage.getItem(TOKEN_KEY) || "";
const REFRESH_MS = 5000;

const $ = (id) => document.getElementById(id);

function el(tag, props, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k === "class") node.className = v;
    else if (k === "text") node.textContent = v;
    else if (k === "disabled") node.disabled = true;
    else if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
    else node.setAttribute(k, v === true ? "" : String(v));
  }
  for (const c of children.flat(Infinity)) {
    if (c === null || c === undefined || c === false) continue;
    node.append(typeof c === "string" || typeof c === "number" ? document.createTextNode(String(c)) : c);
  }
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
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.round(s / 60)}m ago`;
  if (s < 86400) return `${Math.round(s / 3600)}h ago`;
  return `${Math.round(s / 86400)}d ago`;
}

function notice(text) {
  const n = $("notice");
  n.textContent = text || "";
  n.hidden = !text;
}

// The window is opened before the request, while the click still counts, then pointed at the page.
async function openPage(p, busy) {
  const win = window.open("about:blank", "_blank");
  busy.disabled = true;
  try {
    const { url } = await api("/api/page", { path: p.path });
    notice("");
    if (win) {
      win.opener = null;
      win.location = url;
    } else {
      notice(`${p.name}: your browser blocked the new window; allow pop-ups for this page.`);
    }
  } catch (e) {
    if (win) win.close();
    notice(`${p.name}: ${e.message}`);
  }
  busy.disabled = false;
}

async function act(path, p, busy) {
  busy.disabled = true;
  try {
    await api(path, { path: p.path });
    notice("");
  } catch (e) {
    notice(`${p.name}: ${e.message}`);
  }
  await refresh();
}

function card(p, now) {
  const failing = p.sources.filter((s) => s.failures > 0);
  const open = p.open.critical + p.open.warning + p.open.info;
  const button = (label, fn, cls = "ghost") =>
    el("button", { class: `pixel-btn small ${cls}`, type: "button", text: label, onclick: (e) => fn(e.currentTarget) });
  const actions = [];
  if (p.exists) actions.push(button("Details ▸", (b) => openPage(p, b), ""));
  if (p.exists && p.configured) {
    if (p.running) actions.push(button("Stop", (b) => act("/api/stop", p, b)));
    else actions.push(button("Start", (b) => act("/api/start", p, b)));
  }
  actions.push(button("Detach", (b) => { if (confirm(`Take ${p.name} off the dashboard? Its hunt keeps running if it is.`)) act("/api/detach", p, b); }));

  return el("article", { class: "panel proj" },
    el("div", { class: "head" },
      el("h2", { text: p.name }),
      el("span", { class: `badge ${p.running ? "on" : ""}`, text: p.running ? "hunting" : "not hunting" })),
    el("div", { class: "path", text: p.path }),
    !p.exists && el("p", { class: "line bad", text: "This folder is gone. Detach it, or put it back." }),
    p.exists && !p.configured && el("p", { class: "line", text: "Not set up yet: run `lumo hunt setup` in the project." }),
    p.exists && p.configured && el("div", { class: "counts" },
      el("span", { class: `chip ${open ? "accent" : "outline"}`, text: `${open} open` }),
      p.open.critical > 0 && el("span", { class: "chip critical", text: `${p.open.critical} critical` }),
      p.open.warning > 0 && el("span", { class: "chip warning", text: `${p.open.warning} warning` }),
      p.themes && p.themes.live > 0 && el("span", { class: "chip outline", title: "Discover: themes from what people ask for", text: `${p.themes.live} theme${p.themes.live === 1 ? "" : "s"}` }),
      p.themes && p.themes.briefed > 0 && el("span", { class: "chip accent", text: `${p.themes.briefed} brief${p.themes.briefed === 1 ? "" : "s"} waiting` }),
      el("span", { class: "hint", text: `${p.muted} muted · ${p.resolved} resolved` })),
    p.sources.length > 0 && el("p", { class: `line ${failing.length ? "bad" : ""}`,
      text: `${p.sources.length} source${p.sources.length === 1 ? "" : "s"}` +
        (failing.length ? ` · ${failing.map((s) => s.name).join(", ")} failing` : "") +
        ` · polled ${ago(Math.max(...p.sources.map((s) => s.at)), now)}` }),
    p.top.length > 0 && el("ul", {}, p.top.map((i) =>
      el("li", {},
        el("span", { class: `chip ${i.severity}`, text: i.severity }),
        el("span", { class: "title", text: i.title }),
        el("span", { class: "when", text: ago(i.last_seen, now) })))),
    el("div", { class: "actions" }, actions));
}

function render(data) {
  const box = $("projects");
  const list = data.projects;
  const running = list.filter((p) => p.running).length;
  const open = list.reduce((n, p) => n + p.open.critical + p.open.warning + p.open.info, 0);
  $("summary").textContent = list.length
    ? `${list.length} project${list.length === 1 ? "" : "s"} · ${running} hunting · ${open} open`
    : "";
  box.replaceChildren(...(list.length
    ? list.map((p) => card(p, data.now))
    : [el("div", { class: "panel empty" },
        el("h2", { text: "No projects yet" }),
        el("p", { class: "hint", text: "Attach a project from its folder:" }),
        el("code", { text: "lumo hunt attach" }),
        el("p", { class: "hint", text: "Then set it up with `lumo hunt setup` and start it from here or with `lumo hunt start`." }))]));
}

async function refresh() {
  try {
    render(await api("/api/projects"));
  } catch (e) {
    notice(token ? e.message : "Open the link `lumo hunt` prints: it carries the token this page needs.");
  }
}

refresh();
setInterval(refresh, REFRESH_MS);
