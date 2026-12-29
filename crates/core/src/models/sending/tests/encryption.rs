//! Which servers are trusted.

use std::sync::Arc;

use rcgen::{generate_simple_self_signed, CertifiedKey};
use rustls::{
    pki_types::{CertificateDer, PrivateKeyDer},
    ServerConfig,
};
use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use tokio_rustls::TlsAcceptor;

use crate::models::{AuthHeaders, Http, Transport, WireFailure, WireRequest};

/// A server with a certificate of its own, as some companies have. Answers every request with `{}`.
async fn company() -> (String, CertificateDer<'static>) {
    let made = generate_simple_self_signed(["localhost".into()]);
    let CertifiedKey { cert, signing_key } = made.expect("a certificate");
    let key = PrivateKeyDer::try_from(signing_key.serialize_der()).expect("a key");
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("usual versions")
        .with_no_client_auth()
        .with_single_cert(vec![cert.der().clone()], key)
        .expect("they belong together");
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a free port");
    let port = listener.local_addr().expect("an address").port();
    let acceptor = TlsAcceptor::from(Arc::new(config));
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            // The one who asks may not trust us.
            if let Ok(mut stream) = acceptor.accept(stream).await {
                let read = stream.read(&mut [0; 4096]).await;
                read.expect("a request");
                let answer = b"HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: 2\r\n\r\n{}";
                stream.write_all(answer).await.expect("still open");
                stream.shutdown().await.expect("still open");
            }
        }
    });
    (format!("https://localhost:{port}/"), cert.der().clone())
}

async fn ask(http: Http, url: &str) -> Result<serde_json::Value, WireFailure> {
    let request = WireRequest {
        url: url.into(),
        headers: vec![],
        body: None,
        starts_slowly: false,
    };
    http.fetch(request, &AuthHeaders { headers: vec![] }).await
}

#[tokio::test]
async fn an_own_certificate_works_only_when_it_is_trusted() {
    let (url, certificate) = company().await;
    let refused = ask(Http::new().expect("encryption works"), &url).await;
    let Err(WireFailure::Connection(why)) = refused else {
        panic!("{refused:?}");
    };
    assert!(why.contains("certificate"), "{why}");
    let trusting = Http::trusting(Some(certificate)).expect("a certificate");
    assert_eq!(ask(trusting, &url).await, Ok(json!({})));
}

/// `cargo test -p rusty-core --lib real_certificate -- --ignored`. Asks for public lists, without a key.
#[tokio::test]
#[ignore = "asks real servers"]
async fn a_real_certificate_is_trusted() {
    let http = Http::new().expect("encryption works");
    let list = ask(http, "https://openrouter.ai/api/v1/models").await;
    assert!(list.expect("it is trusted")["data"].is_array());
}
