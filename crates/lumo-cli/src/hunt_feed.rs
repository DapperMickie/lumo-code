//! Hunt sources with no MCP server: an RSS or Atom `feed`, or a web page (`url`). Both are read
//! with the agent's own `web__fetch`, so they keep its limits: public addresses only, a size cap,
//! a timeout. A feed's entries come back as a JSON list, which the hunt splits into items like any
//! other source's output; a page is split by its headings.

use std::sync::Arc;

use lumo_core::hunt::{Source, discover};
use lumo_tools::{Effect, Tool, ToolContext, ToolOutput, WebFetch};
use serde_json::{Value, json};

/// How many parts of `web__fetch`'s size a feed or page is read in, at most.
const MAX_PARTS: usize = 20;

/// What `web__fetch` returned inside its `<web_content>` tags, or all of it.
fn inner(content: &str) -> &str {
    let Some(open) = content.find("<web_content") else {
        return content;
    };
    let start = content[open..]
        .find('\n')
        .map_or(content.len(), |i| open + i + 1);
    let end = content
        .rfind("\n</web_content>")
        .filter(|&e| e >= start)
        .unwrap_or(content.len());
    &content[start..end]
}

/// The offset `web__fetch` says to continue from, if there's more.
fn next_offset(content: &str) -> Option<usize> {
    let i = content.rfind("continue with offset=")? + "continue with offset=".len();
    content[i..]
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

pub struct WebSource {
    source: Source,
    fetch: WebFetch,
}

impl WebSource {
    /// The tool that reads `source`, when it's a feed or a page.
    pub fn for_source(source: &Source) -> Option<Arc<dyn Tool>> {
        (source.feed.is_some() || source.url.is_some()).then(|| {
            Arc::new(Self {
                source: source.clone(),
                fetch: WebFetch::default(),
            }) as Arc<dyn Tool>
        })
    }

    fn address(&self) -> &str {
        self.source
            .feed
            .as_deref()
            .or(self.source.url.as_deref())
            .unwrap_or_default()
    }
}

impl Tool for WebSource {
    fn spec(&self) -> lumo_llm::ToolSpec {
        lumo_llm::ToolSpec {
            name: format!("hunt__{}", self.source.name),
            description: format!("Read {}", self.address()),
            parameters: json!({ "type": "object" }),
        }
    }

    fn effect(&self) -> Effect {
        Effect::Read
    }

    fn external(&self) -> bool {
        true
    }

    fn title(&self, _args: &Value) -> String {
        self.address().to_string()
    }

    fn run<'a>(
        &'a self,
        _args: Value,
        ctx: &'a ToolContext,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ToolOutput> + Send + 'a>> {
        Box::pin(async move {
            // `web__fetch` hands a long document over in parts; read them all, up to a limit.
            let mut text = String::new();
            let mut offset = 0;
            for _ in 0..MAX_PARTS {
                let out = self
                    .fetch
                    .run(json!({ "url": self.address(), "offset": offset }), ctx)
                    .await;
                if out.is_error {
                    return out;
                }
                text.push_str(inner(&out.content));
                match next_offset(&out.content) {
                    Some(n) if n > offset => offset = n,
                    _ => break,
                }
            }
            if self.source.feed.is_none() {
                let n = text.chars().count();
                return ToolOutput::ok(text, format!("{n} chars"));
            }
            match discover::feed_items(&text) {
                Some(items) => ToolOutput::ok(items, "feed"),
                None => ToolOutput::error(format!(
                    "{} has no RSS or Atom entries: {}",
                    self.address(),
                    text.lines().take(2).collect::<Vec<_>>().join(" ")
                )),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_parts_web_fetch_returns() {
        let first = "URL: https://e.com/f\nStatus: 200 · xml\nSize: 70000 characters, about 3 parts of 30000.\n\
                     <web_content url=\"https://e.com/f\">\n<feed><entry>a</entry>\n</web_content>\n\
                     [40000 more characters; continue with offset=30000]\n";
        assert_eq!(inner(first), "<feed><entry>a</entry>");
        assert_eq!(next_offset(first), Some(30000));
        let last = "URL: x\nStatus: 200 · xml\n<web_content url=\"x\">\n</feed>\n</web_content>\n";
        assert_eq!((inner(last), next_offset(last)), ("</feed>", None));
        assert_eq!(inner("plain"), "plain");
    }
}
