//! A tool under another name and argument shape, so a harness can present the tools a model was
//! trained with (e.g. Qwen Code's `run_shell_command`) while the built-in tool does the work.

use std::sync::Arc;

use futures::future::BoxFuture;
use lumo_llm::ToolSpec;
use serde_json::{Map, Value};

use crate::{Detail, Effect, Tool, ToolContext, ToolOutput};

pub struct Alias {
    pub inner: Arc<dyn Tool>,
    /// What the model sees.
    pub spec: ToolSpec,
    /// Argument renames, model name → built-in name. Unlisted arguments pass through.
    pub rename: Vec<(String, String)>,
    /// Arguments always passed to the built-in tool.
    pub fixed: Map<String, Value>,
}

impl Alias {
    fn map(&self, args: &Value) -> Value {
        let mut out = Map::new();
        if let Value::Object(m) = args {
            for (k, v) in m {
                let k = self
                    .rename
                    .iter()
                    .find(|(from, _)| from == k)
                    .map_or(k.clone(), |(_, to)| to.clone());
                out.insert(k, v.clone());
            }
        }
        out.extend(self.fixed.clone());
        Value::Object(out)
    }
}

impl Tool for Alias {
    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn canonical_name(&self) -> String {
        self.inner.canonical_name()
    }

    fn effect(&self) -> Effect {
        self.inner.effect()
    }

    fn title(&self, args: &Value) -> String {
        self.inner.title(&self.map(args))
    }

    fn place(&self, args: &Value, root: &std::path::Path) -> Option<String> {
        self.inner.place(&self.map(args), root)
    }

    fn preview(&self, args: &Value, ctx: &ToolContext) -> Option<Detail> {
        self.inner.preview(&self.map(args), ctx)
    }

    fn refuse(&self, args: &Value, ctx: &ToolContext) -> Option<String> {
        self.inner.refuse(&self.map(args), ctx)
    }

    fn hint(&self, args: &Value, ctx: &ToolContext) -> Option<String> {
        self.inner.hint(&self.map(args), ctx)
    }

    fn external(&self) -> bool {
        self.inner.external()
    }

    fn open_world(&self) -> bool {
        self.inner.open_world()
    }

    fn scratch(&self, args: &Value, ctx: &ToolContext) -> Vec<std::path::PathBuf> {
        self.inner.scratch(&self.map(args), ctx)
    }

    fn run<'a>(&'a self, args: Value, ctx: &'a ToolContext) -> BoxFuture<'a, ToolOutput> {
        self.inner.run(self.map(&args), ctx)
    }
}
