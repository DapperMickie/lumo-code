//! What a hunt can watch, put the way people ask for it ("errors and crashes", "feature
//! requests") rather than by server and tool. Setting a hunt up starts from these, on the setup
//! page and in the agent's interview alike, so both ask the same questions.

use serde::Serialize;

use super::Kind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Web {
    /// An RSS or Atom feed.
    Feed,
    /// A web page, split into items by its headings.
    Page,
    /// An App Store app's customer reviews, which Apple publishes as a feed.
    AppStore,
}

#[derive(Debug, Clone, Serialize)]
pub struct Goal {
    pub id: &'static str,
    /// Problems become incidents; signals become themes.
    pub kind: Kind,
    pub title: &'static str,
    pub blurb: &'static str,
    /// The setup page's ready-made sources (`hunt_page/presets.js`) that watch it.
    pub presets: &'static [&'static str],
    /// Connectors in the catalog whose servers can watch it, for when none is set up.
    pub connectors: &'static [&'static str],
    /// Watched without any server, from a feed or a page.
    pub web: Option<Web>,
}

const fn goal(id: &'static str, kind: Kind, title: &'static str, blurb: &'static str) -> Goal {
    Goal {
        id,
        kind,
        title,
        blurb,
        presets: &[],
        connectors: &[],
        web: None,
    }
}

impl Goal {
    const fn from(
        self,
        presets: &'static [&'static str],
        connectors: &'static [&'static str],
    ) -> Self {
        Self {
            presets,
            connectors,
            ..self
        }
    }

    const fn web(self, web: Web) -> Self {
        Self {
            web: Some(web),
            ..self
        }
    }
}

pub const GOALS: &[Goal] = &[
    goal(
        "errors",
        Kind::Problems,
        "Errors and crashes",
        "New and growing errors from your error tracker.",
    )
    .from(&["sentry-search", "sentry-list"], &["sentry", "datadog"]),
    goal(
        "logs",
        Kind::Problems,
        "Errors in logs",
        "Error, panic and fatal lines, and how many each service logs.",
    )
    .from(
        &["loki-error-rate", "loki-error-samples"],
        &["grafana", "datadog"],
    ),
    goal(
        "alerts",
        Kind::Problems,
        "Alerts and metrics",
        "Alert rules and monitors that fire, and metrics that cross a line.",
    )
    .from(
        &[
            "grafana-alert-rules",
            "monitors",
            "opsgenie-alerts",
            "prometheus-query",
        ],
        &["grafana", "datadog"],
    ),
    goal(
        "incidents",
        Kind::Problems,
        "Incidents and on-call",
        "Incidents that are open, triggered or acknowledged.",
    )
    .from(&["incidents", "opsgenie-alerts"], &["pagerduty", "datadog"]),
    goal(
        "bugs",
        Kind::Problems,
        "Bug reports",
        "New and open bugs in your issue tracker.",
    )
    .from(
        &["github-bugs", "gitlab-bugs", "linear-bugs", "jira-new"],
        &["github", "linear", "atlassian"],
    ),
    goal(
        "ci",
        Kind::Problems,
        "Failing CI",
        "Pipelines and workflow runs that fail.",
    )
    .from(&["github-ci", "gitlab-ci"], &["github"]),
    goal(
        "security",
        Kind::Problems,
        "Security alerts",
        "Vulnerable dependencies and code scanning alerts.",
    )
    .from(&["github-dependabot", "github-code-scanning"], &["github"]),
    goal(
        "support",
        Kind::Problems,
        "Support questions",
        "Problems people report in a support channel.",
    )
    .from(&["slack-channel"], &["slack", "zendesk"]),
    goal(
        "requests",
        Kind::Signals,
        "Feature requests",
        "What people ask for in your tracker, grouped into needs.",
    )
    .from(
        &["jira-requests", "github-requests", "linear-requests"],
        &["atlassian", "github", "linear"],
    ),
    goal(
        "feedback",
        Kind::Signals,
        "Feedback and conversations",
        "What people say in a feedback or community channel.",
    )
    .from(&["slack-feedback"], &["slack", "zendesk"]),
    goal(
        "reviews",
        Kind::Signals,
        "App Store reviews",
        "What reviewers of your iPhone, iPad or Mac app say.",
    )
    .web(Web::AppStore),
    goal(
        "competitors",
        Kind::Signals,
        "Competitors' releases",
        "Changelogs and release feeds, for context on what others ship.",
    )
    .web(Web::Feed),
    goal(
        "page",
        Kind::Signals,
        "A feed or public page",
        "A forum, roadmap or feedback board, by its address.",
    )
    .web(Web::Page),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_each_goal_can_be_watched() {
        let mut seen = std::collections::HashSet::new();
        for g in GOALS {
            assert!(seen.insert(g.id), "{}", g.id);
            assert!(!g.presets.is_empty() || g.web.is_some(), "{}", g.id);
        }
    }
}
