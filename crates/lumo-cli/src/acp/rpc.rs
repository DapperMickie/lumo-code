//! JSON-RPC 2.0 as ACP uses it: one JSON object per line, both ways. The client sends requests
//! and notifications; the agent answers them, and sends requests of its own (permission
//! prompts) whose answers come back on the same stream.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};

#[derive(Debug, Clone, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl RpcError {
    pub const PARSE_ERROR: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const INTERNAL: i64 = -32603;
    /// ACP's `auth_required`.
    pub const AUTH_REQUIRED: i64 = -32000;
    /// ACP's "resource not found", e.g. an unknown session.
    pub const NOT_FOUND: i64 = -32002;

    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    pub fn invalid_params(message: impl Into<String>) -> Self {
        Self::new(Self::INVALID_PARAMS, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(Self::INTERNAL, message)
    }

    pub fn no_session(id: &str) -> Self {
        Self {
            data: Some(json!({ "sessionId": id })),
            ..Self::new(Self::NOT_FOUND, format!("no session `{id}`"))
        }
    }

    fn to_json(&self) -> Value {
        let mut e = json!({ "code": self.code, "message": self.message });
        if let Some(d) = &self.data {
            e["data"] = d.clone();
        }
        e
    }

    fn from_json(v: &Value) -> Self {
        Self {
            code: v["code"].as_i64().unwrap_or(Self::INTERNAL),
            message: v["message"].as_str().unwrap_or("").to_string(),
            data: v.get("data").cloned(),
        }
    }
}

impl From<anyhow::Error> for RpcError {
    fn from(e: anyhow::Error) -> Self {
        Self::internal(format!("{e:#}"))
    }
}

#[derive(Debug, PartialEq)]
pub enum Incoming {
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    Notification {
        method: String,
        params: Value,
    },
    Response {
        id: Value,
        result: Result<Value, RpcError>,
    },
}

/// One line from the client. A line that isn't a message is an error to answer, with the
/// request's id if one could be read (`null` otherwise).
pub fn parse(line: &str) -> Result<Incoming, (Value, RpcError)> {
    let v: Value = serde_json::from_str(line).map_err(|e| {
        (
            Value::Null,
            RpcError::new(RpcError::PARSE_ERROR, e.to_string()),
        )
    })?;
    let id = v.get("id").cloned().filter(|id| !id.is_null());
    let params = v.get("params").cloned().unwrap_or(Value::Null);
    match (v.get("method").and_then(Value::as_str), id) {
        (Some(method), Some(id)) => Ok(Incoming::Request {
            id,
            method: method.to_string(),
            params,
        }),
        (Some(method), None) => Ok(Incoming::Notification {
            method: method.to_string(),
            params,
        }),
        (None, Some(id)) => {
            let result = match v.get("error") {
                Some(e) => Err(RpcError::from_json(e)),
                None => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
            };
            Ok(Incoming::Response { id, result })
        }
        (None, None) => Err((
            Value::Null,
            RpcError::new(
                RpcError::INVALID_REQUEST,
                "neither a request nor a response",
            ),
        )),
    }
}

type Waiting = HashMap<u64, oneshot::Sender<Result<Value, RpcError>>>;

/// The agent's end of the connection: everything written goes through here, in order.
pub struct Peer {
    /// `None` once [`Peer::finish`]ed.
    out: Mutex<Option<mpsc::UnboundedSender<String>>>,
    next: AtomicU64,
    waiting: Mutex<Waiting>,
}

impl Peer {
    pub fn new(out: mpsc::UnboundedSender<String>) -> Self {
        Self {
            out: Mutex::new(Some(out)),
            next: AtomicU64::new(0),
            waiting: Mutex::default(),
        }
    }

    fn send(&self, v: Value) {
        if let Some(out) = &*self.out.lock().unwrap() {
            let _ = out.send(v.to_string());
        }
    }

    pub fn notify(&self, method: &str, params: Value) {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    pub fn respond(&self, id: Value, result: Result<Value, RpcError>) {
        self.send(match result {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e.to_json() }),
        });
    }

    /// Ask the client something and wait for its answer.
    pub async fn request(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.waiting.lock().unwrap().insert(id, tx);
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        rx.await
            .unwrap_or_else(|_| Err(RpcError::internal("the client went away")))
    }

    /// Hand the client's answer to whoever asked.
    pub fn resolve(&self, id: &Value, result: Result<Value, RpcError>) {
        let waiter = id
            .as_u64()
            .and_then(|id| self.waiting.lock().unwrap().remove(&id));
        if let Some(tx) = waiter {
            let _ = tx.send(result);
        }
    }

    /// The client is gone: nothing still waiting will get an answer.
    pub fn close(&self) {
        self.waiting.lock().unwrap().clear();
    }

    /// Nothing more will be written: the writer ends once it has written what's queued.
    pub fn finish(&self) {
        self.out.lock().unwrap().take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_requests_notifications_and_responses_apart() {
        assert_eq!(
            parse(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"a":1}}"#).unwrap(),
            Incoming::Request {
                id: json!(1),
                method: "initialize".into(),
                params: json!({"a":1})
            }
        );
        assert_eq!(
            parse(r#"{"jsonrpc":"2.0","method":"session/cancel","params":{}}"#).unwrap(),
            Incoming::Notification {
                method: "session/cancel".into(),
                params: json!({})
            }
        );
        assert_eq!(
            parse(r#"{"jsonrpc":"2.0","id":"x","result":{"ok":true}}"#).unwrap(),
            Incoming::Response {
                id: json!("x"),
                result: Ok(json!({"ok":true}))
            }
        );
        let Incoming::Response { result, .. } =
            parse(r#"{"jsonrpc":"2.0","id":2,"error":{"code":-32601,"message":"no"}}"#).unwrap()
        else {
            panic!()
        };
        assert_eq!(result.unwrap_err().code, RpcError::METHOD_NOT_FOUND);
        assert_eq!(
            parse("{not json").unwrap_err().1.code,
            RpcError::PARSE_ERROR
        );
        assert_eq!(parse("{}").unwrap_err().1.code, RpcError::INVALID_REQUEST);
    }

    #[tokio::test]
    async fn a_request_gets_the_answer_with_its_id() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let peer = std::sync::Arc::new(Peer::new(tx));
        let asking = {
            let peer = peer.clone();
            tokio::spawn(async move { peer.request("ask", json!({})).await })
        };
        let sent: Value = serde_json::from_str(&rx.recv().await.unwrap()).unwrap();
        assert_eq!(sent["method"], "ask");
        peer.resolve(&sent["id"], Ok(json!("yes")));
        assert_eq!(asking.await.unwrap().unwrap(), json!("yes"));
    }

    #[tokio::test]
    async fn closing_fails_what_is_still_waiting() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let peer = std::sync::Arc::new(Peer::new(tx));
        let asking = {
            let peer = peer.clone();
            tokio::spawn(async move { peer.request("ask", json!({})).await })
        };
        tokio::task::yield_now().await;
        while peer.waiting.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
        peer.close();
        assert!(asking.await.unwrap().is_err());
    }
}
