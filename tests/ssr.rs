//! Rendering through an SSR server over HTTP.

#![cfg(feature = "ssr")]

use axum::Json;
use axum::routing::post;
use http::{HeaderMap, HeaderValue, Method};
use inertia::ssr::{Gateway, HttpGateway, Rendered};
use inertia::{Page, Request};
use serde_json::json;
use tokio::sync::mpsc;

/// An SSR server that renders every page the same way and reports the headers it received.
async fn ssr_server() -> (String, mpsc::UnboundedReceiver<HeaderMap>) {
    let (sent, received) = mpsc::unbounded_channel();
    let app = axum::Router::new().route(
        "/render",
        post(move |headers: HeaderMap| async move {
            sent.send(headers).unwrap();
            Json(json!({ "head": ["<title>Home</title>"], "body": "<div id=\"app\"></div>" }))
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    (url, received)
}

fn page() -> Page {
    serde_json::from_value::<Page>(json!({ "component": "Home", "props": {}, "url": "/", "version": "1" })).unwrap()
}

fn request() -> Request {
    Request::new(Method::GET, &"/".parse().unwrap(), HeaderMap::new())
}

#[tokio::test]
async fn render_requests_carry_the_added_headers() {
    let (url, mut received) = ssr_server().await;
    let gateway = HttpGateway::new().url(url).headers_with(|headers| {
        headers.insert(
            "traceparent",
            HeaderValue::from_static("00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01"),
        );
    });

    let rendered = gateway.dispatch(&page(), &request()).await;

    assert_eq!(
        rendered,
        Some(Rendered {
            head: vec!["<title>Home</title>".to_owned()],
            body: "<div id=\"app\"></div>".to_owned(),
        })
    );
    let headers = received.recv().await.unwrap();
    assert_eq!(
        headers.get("traceparent").and_then(|value| value.to_str().ok()),
        Some("00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01")
    );
}

#[tokio::test]
async fn render_requests_carry_no_extra_headers_by_default() {
    let (url, mut received) = ssr_server().await;
    let gateway = HttpGateway::new().url(url);

    assert!(gateway.dispatch(&page(), &request()).await.is_some());

    let headers = received.recv().await.unwrap();
    assert_eq!(headers.get("traceparent"), None::<&HeaderValue>);
}
