//! Whether a server that refuses the connection wants the user to sign in is decided from the
//! kind of error, never from text the server wrote.

use std::collections::BTreeMap;
use std::sync::Arc;

use lumo_core::mcp::{Auth, Origin, Server, Transport};
use lumo_mcp::{Mcp, MemorySecrets, Options, Problem};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// An HTTP server that answers every request with `response`, at the URL returned.
async fn answering(response: &'static str) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = vec![0; 16 * 1024];
                let _ = socket.read(&mut buf).await;
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    format!("http://{addr}/mcp")
}

fn http(name: &str, url: String) -> Server {
    Server {
        name: name.into(),
        display_name: name.into(),
        origin: Origin::User,
        source: "mcp.json".into(),
        transport: Transport::Http {
            url,
            headers: BTreeMap::new(),
            auth: Auth::Default,
        },
        desktop: None,
        tools: Default::default(),
    }
}

#[tokio::test]
async fn a_401_asks_for_sign_in_and_a_body_saying_401_does_not() {
    // As lumo does at startup: reqwest is built without a TLS provider of its own.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let challenged = answering(
        "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Bearer realm=\"mcp\"\r\n\
         Content-Length: 0\r\nConnection: close\r\n\r\n",
    )
    .await;
    let bare = answering(
        "HTTP/1.1 401 Unauthorized\r\nContent-Type: text/plain\r\nContent-Length: 4\r\n\
         Connection: close\r\n\r\nnope",
    )
    .await;
    // The old check looked for "401" anywhere in the error, body included.
    let broken = answering(
        "HTTP/1.1 500 Internal Server Error\r\nContent-Type: text/plain\r\n\
         Content-Length: 30\r\nConnection: close\r\n\r\nupstream said 401 Unauthorized",
    )
    .await;

    let d = tempfile::tempdir().unwrap();
    let mut opts = Options::new(
        d.path().into(),
        d.path().join("home"),
        Arc::new(MemorySecrets::default()),
    );
    opts.connect_timeout = std::time::Duration::from_secs(10);
    let mcp = Mcp::start(
        vec![
            http("challenged", challenged),
            http("bare", bare),
            http("broken", broken),
        ],
        opts,
    )
    .await;
    let unavailable: Vec<_> = (mcp.unavailable().into_iter())
        .map(|(s, p)| (s.name.as_str(), p))
        .collect();
    assert_eq!(
        unavailable,
        [
            ("challenged", Problem::NeedsLogin),
            ("bare", Problem::NeedsLogin),
            ("broken", Problem::Failed),
        ],
        "{:?}",
        mcp.warnings
    );
    mcp.shutdown().await;
}
