"use strict";

// Ready-made sources for tools the setup wizard knows. A preset is offered when a server has
// one of its `tools` and, if it has `when`, the tool's input schema passes it, so presets match
// the tool rather than what the server is called. `args(ctx)` gives the arguments, with `ctx.repo`
// the project's origin remote, and `name(args, ctx)` names the source after what it watches; arguments the tool's schema doesn't have are dropped. `focus`
// lists the arguments shown first, and `lookup` fills an argument's suggestions by calling
// another of the server's tools. `ask` is what the guided setup asks, as a question per
// argument; `signals` makes it a source of what to build rather than of problems.

(function () {
  const props = (schema) => Object.keys((schema && schema.properties) || {});
  const has = (...keys) => (schema) => keys.every((k) => props(schema).includes(k));
  const hasAny = (...keys) => (schema) => keys.some((k) => props(schema).includes(k));
  const not = (f) => (schema) => !f(schema);
  const all = (...fs) => (schema) => fs.every((f) => f(schema));
  const repo = (ctx) => ctx.repo || {};
  // Names say what's watched, not which tool watches it: the project, then what about it.
  const withProject = (ctx, what) => [ctx.project, what].filter(Boolean).join("-") || "source";
  const lastPart = (path, ctx) => String(path || "").split("/").filter(Boolean).pop() || withProject(ctx, "");
  const datasources = (type) => ({ tool: "list_datasources", args: { type }, value: "uid", label: "name" });

  const LOKI_ERRORS = '(?i)(error|panic|fatal|exception)';

  window.HUNT_PRESETS = [
    // Error trackers.
    {
      id: "sentry-search",
      tools: ["search_issues"],
      when: has("organizationSlug"),
      kind: "errors",
      title: "Unresolved errors",
      blurb: "Sentry issues seen in the last day, the ones hitting the most users first.",
      interval: "15m",
      name: (a, ctx) => a.projectSlugOrId || withProject(ctx, "errors"),
      args: () => ({
        organizationSlug: "",
        projectSlugOrId: "",
        naturalLanguageQuery: "unresolved issues seen in the last 24 hours, most users affected first",
        limit: 10,
      }),
      focus: ["organizationSlug", "projectSlugOrId", "naturalLanguageQuery"],
      ask: { organizationSlug: "Which organization?", projectSlugOrId: "Which project? Leave it empty for all of them." },
      lookup: { organizationSlug: { tool: "find_organizations", args: {}, value: "slug", label: "name" } },
    },
    {
      id: "sentry-list",
      tools: ["list_issues"],
      when: all(has("project"), not(hasAny("owner", "project_id", "team"))),
      kind: "errors",
      title: "Unresolved errors",
      blurb: "Error-tracker issues from the last day, most users affected first.",
      interval: "15m",
      name: (a, ctx) => a.project || withProject(ctx, "errors"),
      args: () => ({
        project: "",
        query: "is:unresolved",
        stats_period: "24h",
        statsPeriod: "24h",
        sort: "user",
        per_page: 8,
        limit: 8,
      }),
      focus: ["project", "query", "stats_period", "statsPeriod"],
      ask: { project: "Which project?" },
    },

    // Grafana: logs, metrics, alerts, incidents.
    {
      id: "loki-error-rate",
      tools: ["query_loki_logs"],
      when: has("logql"),
      kind: "logs",
      title: "Error rate in logs",
      blurb: "How many error, panic and fatal lines each service logged in the last 15 minutes.",
      interval: "10m",
      name: (a, ctx) => withProject(ctx, "log-error-rate"),
      args: () => ({
        datasourceUid: "",
        logql: 'sum by (service_name) (count_over_time({service_name=~".+"} |~ "' + LOKI_ERRORS + '" [15m])) > 0',
        queryType: "instant",
        startRfc3339: "now-15m",
        endRfc3339: "now",
        limit: 20,
      }),
      focus: ["datasourceUid", "logql"],
      ask: { datasourceUid: "Which Loki datasource?" },
      lookup: { datasourceUid: datasources("loki") },
    },
    {
      id: "loki-error-samples",
      tools: ["query_loki_logs"],
      when: has("logql"),
      kind: "logs",
      title: "Recent error lines",
      blurb: "The latest error lines themselves, so triage can see what failed and where.",
      interval: "30m",
      name: (a, ctx) => withProject(ctx, "log-errors"),
      args: () => ({
        datasourceUid: "",
        logql: '{service_name=~".+"} |~ "' + LOKI_ERRORS + '"',
        direction: "backward",
        startRfc3339: "now-30m",
        endRfc3339: "now",
        limit: 10,
      }),
      focus: ["datasourceUid", "logql"],
      ask: { datasourceUid: "Which Loki datasource?" },
      lookup: { datasourceUid: datasources("loki") },
    },
    {
      id: "prometheus-query",
      tools: ["query_prometheus"],
      when: has("expr"),
      kind: "metrics",
      title: "A metric crossing a line",
      blurb: "A PromQL query that returns something only when there's a problem, e.g. 5xx rates.",
      interval: "10m",
      name: (a, ctx) => withProject(ctx, "5xx-rate"),
      args: () => ({
        datasourceUid: "",
        expr: 'sum by (job) (rate(http_requests_total{code=~"5.."}[5m])) > 0.1',
        queryType: "instant",
        startTime: "now",
        endTime: "now",
      }),
      focus: ["datasourceUid", "expr"],
      ask: { datasourceUid: "Which Prometheus datasource?", expr: "The query: it should return something only when there's a problem." },
      lookup: { datasourceUid: datasources("prometheus") },
    },
    {
      id: "grafana-alert-rules",
      tools: ["list_alert_rules"],
      kind: "alerts",
      title: "Firing alert rules",
      blurb: "Grafana's alert rules and their state; triage looks at the ones firing.",
      interval: "5m",
      name: (a, ctx) => withProject(ctx, "alert-rules"),
      args: () => ({ limit: 50 }),
    },

    // Incidents and on-call.
    {
      id: "incidents",
      tools: ["list_incidents"],
      kind: "incidents",
      title: "Open incidents",
      blurb: "Incidents that are still active or triggered.",
      interval: "5m",
      name: (a, ctx) => withProject(ctx, "incidents"),
      args: () => ({ status: "active", statuses: ["triggered", "acknowledged"], limit: 10 }),
    },
    {
      id: "opsgenie-alerts",
      tools: ["list_alerts"],
      kind: "alerts",
      title: "Open alerts",
      blurb: "Alerts that are open and not acknowledged.",
      interval: "5m",
      name: (a, ctx) => withProject(ctx, "alerts"),
      args: () => ({ query: "status:open", status: "open", limit: 20 }),
    },
    {
      id: "monitors",
      tools: ["get_monitors", "list_monitors", "search_monitors"],
      kind: "monitoring",
      title: "Monitors in alert",
      blurb: "Monitors that are alerting or warning.",
      interval: "5m",
      name: (a, ctx) => withProject(ctx, "monitors"),
      args: () => ({ group_states: "alert,warn", groupStates: ["alert", "warn"], query: "status:alert" }),
    },

    // GitHub.
    {
      id: "github-bugs",
      tools: ["list_issues"],
      when: has("owner", "repo"),
      kind: "tickets",
      title: "Open bugs",
      blurb: "Open issues labelled bug in this repository.",
      interval: "30m",
      name: (a, ctx) => (a.repo || withProject(ctx, "")) + "-bugs",
      args: (ctx) => ({ owner: repo(ctx).owner || "", repo: repo(ctx).name || "", state: "open", labels: ["bug"], perPage: 20, per_page: 20 }),
      focus: ["owner", "repo", "labels"],
      ask: { owner: "Whose repository? (the user or organization)", repo: "Which repository?", labels: "Which label marks a bug?" },
    },
    {
      id: "github-ci",
      tools: ["list_workflow_runs"],
      when: has("owner", "repo"),
      kind: "ci",
      title: "Failing CI",
      blurb: "Workflow runs that failed recently.",
      interval: "15m",
      name: (a, ctx) => (a.repo || withProject(ctx, "")) + "-ci",
      args: (ctx) => ({ owner: repo(ctx).owner || "", repo: repo(ctx).name || "", status: "failure", branch: "main", per_page: 10, perPage: 10 }),
      focus: ["owner", "repo", "branch"],
      ask: { owner: "Whose repository? (the user or organization)", repo: "Which repository?", branch: "Which branch?" },
    },
    {
      id: "github-dependabot",
      tools: ["list_dependabot_alerts"],
      when: has("owner", "repo"),
      kind: "security",
      title: "Vulnerable dependencies",
      blurb: "Open Dependabot alerts, critical and high first.",
      interval: "6h",
      name: (a, ctx) => (a.repo || withProject(ctx, "")) + "-dependabot",
      args: (ctx) => ({ owner: repo(ctx).owner || "", repo: repo(ctx).name || "", state: "open", severity: "critical,high" }),
      focus: ["owner", "repo"],
      ask: { owner: "Whose repository? (the user or organization)", repo: "Which repository?" },
    },
    {
      id: "github-code-scanning",
      tools: ["list_code_scanning_alerts"],
      when: has("owner", "repo"),
      kind: "security",
      title: "Code scanning alerts",
      blurb: "Open code scanning alerts in this repository.",
      interval: "6h",
      name: (a, ctx) => (a.repo || withProject(ctx, "")) + "-code-scanning",
      args: (ctx) => ({ owner: repo(ctx).owner || "", repo: repo(ctx).name || "", state: "open" }),
      focus: ["owner", "repo"],
      ask: { owner: "Whose repository? (the user or organization)", repo: "Which repository?" },
    },

    // GitLab.
    {
      id: "gitlab-bugs",
      tools: ["list_issues"],
      when: has("project_id"),
      kind: "tickets",
      title: "Open bugs",
      blurb: "Open issues labelled bug in this project.",
      interval: "30m",
      name: (a, ctx) => lastPart(a.project_id, ctx) + "-bugs",
      args: (ctx) => ({ project_id: repo(ctx).path || "", state: "opened", labels: "bug", per_page: 20 }),
      focus: ["project_id", "labels"],
      ask: { project_id: "Which project? (its path, like group/project)", labels: "Which label marks a bug?" },
    },
    {
      id: "gitlab-ci",
      tools: ["list_pipelines"],
      when: has("project_id"),
      kind: "ci",
      title: "Failing pipelines",
      blurb: "Pipelines that failed recently.",
      interval: "15m",
      name: (a, ctx) => lastPart(a.project_id, ctx) + "-ci",
      args: (ctx) => ({ project_id: repo(ctx).path || "", status: "failed", ref: "main", per_page: 10 }),
      focus: ["project_id", "ref"],
      ask: { project_id: "Which project? (its path, like group/project)", ref: "Which branch?" },
    },

    // Linear and other trackers.
    {
      id: "linear-bugs",
      tools: ["list_issues"],
      when: all(hasAny("team", "teamId", "label"), not(hasAny("owner", "project_id", "project"))),
      kind: "tickets",
      title: "Open bugs",
      blurb: "Issues labelled Bug that aren't done.",
      interval: "30m",
      name: (a, ctx) => (a.team || withProject(ctx, "")) + "-bugs",
      args: () => ({ team: "", label: "Bug", state: "", limit: 20, orderBy: "updatedAt" }),
      focus: ["team", "label", "state"],
      ask: { team: "Which team?", label: "Which label marks a bug?" },
    },
    {
      id: "jira-new",
      tools: ["searchJiraIssuesUsingJql"],
      when: has("jql"),
      kind: "tickets",
      title: "New issues",
      blurb: "Jira issues still to do, created in the last week, newest first.",
      interval: "15m",
      name: (a, ctx) => ((String(a.jql || "").match(/project\s*=\s*"?([A-Za-z0-9_]+)/) || [])[1] || withProject(ctx, "")).toLowerCase() + "-jira",
      args: () => ({
        cloudId: "",
        jql: 'project = "" AND statusCategory = "To Do" AND created >= -7d ORDER BY created DESC',
        maxResults: 20,
        fields: ["summary", "description", "status", "priority", "issuetype", "labels", "components", "created"],
      }),
      focus: ["cloudId", "jql"],
      ask: { cloudId: "Which Atlassian site?", jql: "Which issues? Put the Jira project's key between the quotes." },
      lookup: { cloudId: { tool: "getAccessibleAtlassianResources", args: {}, value: "id", label: "name" } },
    },

    // Support channels.
    {
      id: "slack-channel",
      tools: ["slack_read_channel"],
      when: hasAny("channel_id", "channel"),
      kind: "support",
      title: "A support channel",
      blurb: "The latest messages in a channel where people report problems.",
      interval: "15m",
      name: (a, ctx) => withProject(ctx, "support"),
      args: () => ({ channel_id: "", channel: "", limit: 30 }),
      focus: ["channel_id", "channel"],
      ask: { channel_id: "Which channel? (its id, like C0123456)", channel: "Which channel?" },
      lookup: { channel_id: { tool: "slack_list_channels", args: {}, value: "id", label: "name" } },
    },

    // What to build: feature requests and feedback, grouped into themes rather than incidents.
    {
      id: "jira-requests",
      tools: ["searchJiraIssuesUsingJql"],
      when: has("jql"),
      signals: true,
      kind: "requests",
      title: "Feature requests",
      blurb: "Jira issues asking for something new, from the last day.",
      interval: "1d",
      name: (a, ctx) => ((String(a.jql || "").match(/project\s*=\s*"?([A-Za-z0-9_]+)/) || [])[1] || withProject(ctx, "")).toLowerCase() + "-requests",
      args: () => ({
        cloudId: "",
        jql: 'project = "" AND issuetype = "Feature request" AND created >= -1d ORDER BY created DESC',
        maxResults: 50,
        fields: ["summary", "description", "status", "issuetype", "labels", "created"],
      }),
      focus: ["cloudId", "jql"],
      ask: { cloudId: "Which Atlassian site?", jql: "Which issues? Put the Jira project's key between the quotes, and the issue type you use for requests." },
      lookup: { cloudId: { tool: "getAccessibleAtlassianResources", args: {}, value: "id", label: "name" } },
    },
    {
      id: "github-requests",
      tools: ["list_issues"],
      when: has("owner", "repo"),
      signals: true,
      kind: "requests",
      title: "Feature requests",
      blurb: "Open issues labelled enhancement in this repository.",
      interval: "1d",
      name: (a, ctx) => (a.repo || withProject(ctx, "")) + "-requests",
      args: (ctx) => ({ owner: repo(ctx).owner || "", repo: repo(ctx).name || "", state: "open", labels: ["enhancement"], perPage: 50, per_page: 50 }),
      focus: ["owner", "repo", "labels"],
      ask: { owner: "Whose repository? (the user or organization)", repo: "Which repository?", labels: "Which label marks a request?" },
    },
    {
      id: "linear-requests",
      tools: ["list_issues"],
      when: all(hasAny("team", "teamId", "label"), not(hasAny("owner", "project_id", "project"))),
      signals: true,
      kind: "requests",
      title: "Feature requests",
      blurb: "Issues labelled Feature, most recently updated first.",
      interval: "1d",
      name: (a, ctx) => (a.team || withProject(ctx, "")) + "-requests",
      args: () => ({ team: "", label: "Feature", state: "", limit: 50, orderBy: "updatedAt" }),
      focus: ["team", "label"],
      ask: { team: "Which team?", label: "Which label marks a request?" },
    },
    {
      id: "slack-feedback",
      tools: ["slack_read_channel"],
      when: hasAny("channel_id", "channel"),
      signals: true,
      kind: "feedback",
      title: "A feedback channel",
      blurb: "What people say in a feedback or community channel.",
      interval: "1d",
      name: (a, ctx) => withProject(ctx, "feedback"),
      args: () => ({ channel_id: "", channel: "", limit: 100 }),
      focus: ["channel_id", "channel"],
      ask: { channel_id: "Which channel? (its id, like C0123456)", channel: "Which channel?" },
      lookup: { channel_id: { tool: "slack_list_channels", args: {}, value: "id", label: "name" } },
    },
  ];

  // Words in the names of tools worth offering even without a preset.
  window.HUNT_INTERESTING = /(issue|error|alert|incident|event|log|pipeline|workflow|run|monitor|problem|crash|exception|failure|ticket|bug)/i;
})();
