//! Streams from a local fake `/chat/completions` server over real HTTP.

use lumo_llm::{ChatCompletions, ChatMessage, ChatRequest, FinishReason, Provider, StreamEvent};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn serve_once(listener: TcpListener, chunks: Vec<Value>) -> Value {
    let (mut sock, _) = listener.accept().await.unwrap();
    let mut buf = Vec::new();
    let body = loop {
        let mut tmp = [0u8; 4096];
        let n = sock.read(&mut tmp).await.unwrap();
        buf.extend_from_slice(&tmp[..n]);
        let text = String::from_utf8_lossy(&buf).to_string();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let len: usize = head
                .lines()
                .find_map(|l| {
                    l.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(|v| v.trim().parse().unwrap())
                })
                .unwrap_or(0);
            if body.len() >= len {
                assert!(head.starts_with("POST /v1/chat/completions"), "{head}");
                assert!(
                    head.to_ascii_lowercase()
                        .contains("authorization: bearer k")
                );
                break serde_json::from_str::<Value>(&body[..len]).unwrap();
            }
        }
    };
    let mut sse = String::new();
    for c in chunks {
        sse.push_str(&format!("data: {c}\n\n"));
    }
    sse.push_str("data: [DONE]\n\n");
    let resp = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{sse}",
        sse.len()
    );
    sock.write_all(resp.as_bytes()).await.unwrap();
    sock.shutdown().await.unwrap();
    body
}

#[tokio::test]
async fn streams_text_and_tool_calls() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let chunks = vec![
        json!({"model": "local", "choices": [{"delta": {"content": "Hel"}}]}),
        json!({"choices": [{"delta": {"content": "lo"}}]}),
        json!({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "c1", "function": {"name": "bash__run", "arguments": "{\"comm"}}]}}]}),
        json!({"choices": [{"delta": {"tool_calls": [{"index": 0, "function": {"arguments": "and\":\"ls\"}"}}]}, "finish_reason": "tool_calls"}]}),
        json!({"choices": [], "usage": {"prompt_tokens": 10, "completion_tokens": 3}}),
    ];
    let server = tokio::spawn(serve_once(listener, chunks));

    let p = ChatCompletions::new("test", &format!("http://{addr}/v1"), Some("k".into()));
    let mut rx = p.stream(ChatRequest {
        model: "local".into(),
        messages: vec![ChatMessage::user("hi")],
        tools: vec![],
        server_tools: vec![],
        reasoning: false,
        no_tool_calls: false,
    });
    let mut text = String::new();
    let mut finish = None;
    while let Some(ev) = rx.recv().await {
        match ev.unwrap() {
            StreamEvent::Text(t) => text.push_str(&t),
            StreamEvent::Finish { reason, tool_calls } => finish = Some((reason, tool_calls)),
            _ => {}
        }
    }
    assert_eq!(text, "Hello");
    let (reason, calls) = finish.unwrap();
    assert_eq!(reason, FinishReason::ToolCalls);
    assert_eq!(calls[0].arguments, r#"{"command":"ls"}"#);
    let body = server.await.unwrap();
    assert_eq!(body["stream"], true);
    assert_eq!(body["messages"][0]["content"], "hi");
}

#[tokio::test]
async fn http_errors_surface_message() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut tmp = [0u8; 8192];
        let _ = sock.read(&mut tmp).await;
        let body = r#"{"error":{"message":"quota exhausted"}}"#;
        let resp = format!(
            "HTTP/1.1 429 Too Many Requests\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        sock.write_all(resp.as_bytes()).await.unwrap();
    });
    let p = ChatCompletions::new("test", &format!("http://{addr}/v1"), Some("k".into()));
    let mut rx = p.stream(ChatRequest {
        model: "m".into(),
        messages: vec![],
        tools: vec![],
        server_tools: vec![],
        reasoning: false,
        no_tool_calls: false,
    });
    let err = rx.recv().await.unwrap().unwrap_err();
    assert_eq!(err.to_string(), "rate limited: quota exhausted");
}

#[tokio::test]
async fn a_reply_the_connection_drops_mid_way_is_a_passing_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut tmp = [0u8; 8192];
        let _ = sock.read(&mut tmp).await;
        // Some text, then the connection closes: no finish reason, no `[DONE]`.
        let sse = format!(
            "data: {}\n\n",
            json!({"choices": [{"delta": {"content": "Hel"}}]})
        );
        let resp = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n{sse}"
        );
        sock.write_all(resp.as_bytes()).await.unwrap();
        sock.shutdown().await.unwrap();
    });
    let p = ChatCompletions::new("test", &format!("http://{addr}/v1"), Some("k".into()));
    let mut rx = p.stream(ChatRequest {
        model: "m".into(),
        messages: vec![],
        tools: vec![],
        server_tools: vec![],
        reasoning: false,
        no_tool_calls: false,
    });
    let mut text = String::new();
    let err = loop {
        match rx.recv().await.unwrap() {
            Ok(StreamEvent::Text(t)) => text.push_str(&t),
            Ok(StreamEvent::Finish { .. }) => panic!("a cut-off reply isn't finished"),
            Ok(_) => {}
            Err(e) => break e,
        }
    };
    assert_eq!(text, "Hel");
    assert!(err.is_transient(), "{err}");
}
