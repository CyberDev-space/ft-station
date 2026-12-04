// SPDX-License-Identifier: GPL-3.0-only
//! The web build: the engine's API behind a page and one WebSocket.
//!
//! Nothing is decided here. A command from a page goes to the engine as it came; an event of the
//! engine goes to every page as it came, the waterfall as binary frames (rule 8).
//! What the server keeps is [`View`], so that a page that opens late, or falls behind, is given
//! the state of things before the events that change it.

use std::net::IpAddr;
use std::sync::{Arc, LazyLock, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::ws::{Message, Utf8Bytes, WebSocket, WebSocketUpgrade};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use fts_engine::{EngineCommand, EngineEvent, View, highlight, palette};
use tokio::sync::broadcast::{self, error::RecvError};

/// The port the page is served on unless told otherwise.
pub const DEFAULT_PORT: u16 = 7074;
/// The first byte of a binary frame: a line of the waterfall, its bins after it.
pub const SPECTRUM_FRAME: u8 = 0x01;
/// Waterfall lines a page may fall behind by; it misses the older ones (rule 8).
const SPECTRUM_BUFFER: usize = 32;
/// Events a page may fall behind by before it is given the whole view again.
const EVENTS_BUFFER: usize = 1024;

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLE_CSS: &str = include_str!("../web/style.css");

/// WSJT-X's waterfall palettes, as the window paints with them (`fts_engine::palette`): pairs of
/// a name and its 256 colours, `rrggbb` each, in WSJT-X's order.
static PALETTES_JSON: LazyLock<String> = LazyLock::new(|| {
    let list: Vec<(&str, String)> = palette::names()
        .map(|name| {
            let hex = palette::colours(name)
                .iter()
                .map(|[r, g, b]| format!("{r:02x}{g:02x}{b:02x}"))
                .collect();
            (name, hex)
        })
        .collect();
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
});

/// The two lists WSJT-X's "Colors" tab resets to, "Default 1" and "Default 2", as the window has
/// them (`fts_engine::highlight`).
static HIGHLIGHTING_JSON: LazyLock<String> = LazyLock::new(|| {
    let lists = [highlight::default_1(), highlight::default_2()];
    serde_json::to_string(&lists).unwrap_or_else(|_| "[]".into())
});

/// What the page may load and connect to: itself, nothing else, and it is never put in a frame,
/// where another site could lay a button of its own over "Enable Tx".
const SECURITY_POLICY: &str = "default-src 'self'; img-src 'self' data:; connect-src 'self'; \
     base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Between the engine and the pages.
pub struct Hub {
    view: Mutex<View>,
    events: broadcast::Sender<Utf8Bytes>,
    spectrum: broadcast::Sender<Bytes>,
    commands: Box<dyn Fn(EngineCommand) + Send + Sync>,
}

impl Hub {
    /// `commands` takes what the pages ask of the engine.
    pub fn new(commands: impl Fn(EngineCommand) + Send + Sync + 'static) -> Arc<Hub> {
        Arc::new(Hub {
            view: Mutex::new(View::default()),
            events: broadcast::channel(EVENTS_BUFFER).0,
            spectrum: broadcast::channel(SPECTRUM_BUFFER).0,
            commands: Box::new(commands),
        })
    }

    /// An event of the engine, to every page.
    pub fn publish(&self, event: EngineEvent) {
        if let EngineEvent::Spectrum(row) = &event {
            let mut frame = Vec::with_capacity(row.bins.len() + 1);
            frame.push(SPECTRUM_FRAME);
            frame.extend_from_slice(&row.bins);
            let _ = self.spectrum.send(Bytes::from(frame));
            return;
        }
        let text = match serde_json::to_string(&event) {
            Ok(t) => Utf8Bytes::from(t),
            Err(_) => return,
        };
        // Under the lock, so that a page joining now gets this event either in its view or
        // after it, never in both and never in neither.
        let mut view = self.view.lock().unwrap_or_else(|e| e.into_inner());
        view.apply(&event);
        let _ = self.events.send(text);
    }

    /// A page joins: the view as it is, and the events from here on.
    fn join(&self) -> (Utf8Bytes, broadcast::Receiver<Utf8Bytes>) {
        let view = self.view.lock().unwrap_or_else(|e| e.into_inner());
        // Straight to text, as the events go: through `serde_json::Value` an `f32` would come
        // out in all the digits of an `f64`, 1.0199999809265137 where the event said 1.02.
        let text = format!(
            r#"{{"view":{}}}"#,
            serde_json::to_string(&*view).unwrap_or_else(|_| "null".into())
        );
        (Utf8Bytes::from(text), self.events.subscribe())
    }

    /// A page's command, as JSON. The program is not ended from a page: it is ended where it was
    /// started, and so it never goes on without a page to stop it.
    fn command(&self, text: &str) -> Result<(), String> {
        match serde_json::from_str::<EngineCommand>(text) {
            Ok(EngineCommand::Shutdown) => Err("the program is not ended from a page".into()),
            Ok(c) => {
                (self.commands)(c);
                Ok(())
            }
            Err(e) => Err(format!("not a command: {e}")),
        }
    }
}

/// Who may open the page. A request must name the server by an IP address, `localhost` or one of
/// `names`; a page that opens the WebSocket must have come from the server itself. Without the
/// first, a site could point a name of its own at this machine (DNS rebinding); without the
/// second, any page open in the browser could connect and transmit.
#[derive(Clone, Debug, Default)]
pub struct Access {
    /// Host names allowed besides IP addresses and `localhost`: a station reached by name.
    pub names: Vec<String>,
}

impl Access {
    fn host_allowed(&self, host: &str) -> bool {
        let name = match host.strip_prefix('[') {
            Some(v6) => match v6.split_once(']') {
                Some((addr, _)) => addr,
                None => return false,
            },
            None => match host.rsplit_once(':') {
                Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
                _ => host,
            },
        };
        !name.is_empty()
            && (name.parse::<IpAddr>().is_ok()
                || name.eq_ignore_ascii_case("localhost")
                || self.names.iter().any(|n| n.eq_ignore_ascii_case(name)))
    }

    /// `None` when the request may go on, else why not.
    fn refuse(&self, headers: &HeaderMap) -> Option<&'static str> {
        let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
        let Some(host) = host.filter(|h| self.host_allowed(h)) else {
            return Some(
                "ft-station: the page is not served under this name; \
                 start the program with --allow-host NAME to allow it",
            );
        };
        match headers.get(header::ORIGIN).map(|o| o.to_str()) {
            None => None,
            Some(Ok(origin)) if origin.eq_ignore_ascii_case(&format!("http://{host}")) => None,
            Some(_) => Some("ft-station: not from a page of this program"),
        }
    }
}

#[derive(Clone)]
struct App {
    hub: Arc<Hub>,
    access: Arc<Access>,
}

/// The page, its script and style, the waterfall's palettes, the default colours of decodes, and
/// the WebSocket at `/ws`.
pub fn router(hub: Arc<Hub>, access: Access) -> Router {
    let app = App {
        hub,
        access: Arc::new(access),
    };
    Router::new()
        .route(
            "/",
            get(|| async { page("text/html; charset=utf-8", INDEX_HTML) }),
        )
        .route(
            "/app.js",
            get(|| async { page("text/javascript; charset=utf-8", APP_JS) }),
        )
        .route(
            "/style.css",
            get(|| async { page("text/css; charset=utf-8", STYLE_CSS) }),
        )
        .route(
            "/palettes.json",
            get(|| async { page("application/json", PALETTES_JSON.as_str()) }),
        )
        .route(
            "/highlighting.json",
            get(|| async { page("application/json", HIGHLIGHTING_JSON.as_str()) }),
        )
        .route("/ws", get(websocket))
        .fallback(|| async { StatusCode::NOT_FOUND })
        .layer(middleware::from_fn_with_state(app.clone(), guard))
        .with_state(app)
}

fn page(kind: &'static str, body: &'static str) -> Response {
    let mut r = body.into_response();
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(SECURITY_POLICY),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    r
}

async fn guard(State(app): State<App>, request: Request, next: Next) -> Response {
    match app.access.refuse(request.headers()) {
        None => next.run(request).await,
        Some(why) => (StatusCode::FORBIDDEN, why).into_response(),
    }
}

async fn websocket(ws: WebSocketUpgrade, State(app): State<App>) -> Response {
    ws.on_upgrade(move |socket| session(socket, app.hub))
}

/// One page: the view first, then every event; its commands to the engine.
async fn session(mut socket: WebSocket, hub: Arc<Hub>) {
    let mut spectrum = hub.spectrum.subscribe();
    let (view, mut events) = hub.join();
    if socket.send(Message::Text(view)).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            event = events.recv() => match event {
                Ok(text) => {
                    if socket.send(Message::Text(text)).await.is_err() {
                        return;
                    }
                }
                // Fallen behind: the whole view again, and the events from there on.
                Err(RecvError::Lagged(_)) => {
                    let (view, fresh) = hub.join();
                    events = fresh;
                    if socket.send(Message::Text(view)).await.is_err() {
                        return;
                    }
                }
                Err(RecvError::Closed) => return,
            },
            row = spectrum.recv() => match row {
                Ok(frame) => {
                    if socket.send(Message::Binary(frame)).await.is_err() {
                        return;
                    }
                }
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return,
            },
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => {
                    if let Err(why) = hub.command(&text) {
                        let notice = serde_json::json!({
                            "notice": { "level": "error", "text": why }
                        });
                        let text = Utf8Bytes::from(notice.to_string());
                        if socket.send(Message::Text(text)).await.is_err() {
                            return;
                        }
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                Some(Ok(_)) => {}
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(host: &str, origin: Option<&str>) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, host.parse().unwrap());
        if let Some(o) = origin {
            h.insert(header::ORIGIN, o.parse().unwrap());
        }
        h
    }

    #[test]
    fn the_palettes_go_to_the_page_as_the_window_has_them() {
        let list: Vec<(String, String)> = serde_json::from_str(&PALETTES_JSON).unwrap();
        assert_eq!(list.len(), 30);
        let (name, colours) = &list[8];
        assert_eq!(name, palette::DEFAULT);
        assert_eq!(colours.len(), 256 * 6);
        // Default.pal's second colour, 32 points up.
        assert_eq!(&colours[32 * 6..33 * 6], "000688");
    }

    #[test]
    fn the_default_colours_go_to_the_page_as_the_window_has_them() {
        let lists: Vec<Vec<highlight::Item>> = serde_json::from_str(&HIGHLIGHTING_JSON).unwrap();
        assert_eq!(lists, [highlight::default_1(), highlight::default_2()]);
    }

    #[test]
    fn the_page_is_served_only_by_address_and_only_to_itself() {
        let a = Access {
            names: vec!["shack-pi".into()],
        };
        for host in [
            "127.0.0.1:7074",
            "localhost:7074",
            "[::1]:7074",
            "192.168.2.40:7074",
            "SHACK-PI:7074",
            "127.0.0.1",
        ] {
            assert_eq!(a.refuse(&headers(host, None)), None, "{host}");
        }
        for host in ["evil.example:7074", "evil.example", "[::1", ":7074", ""] {
            assert!(a.refuse(&headers(host, None)).is_some(), "{host}");
        }
        assert_eq!(
            a.refuse(&headers("127.0.0.1:7074", Some("http://127.0.0.1:7074"))),
            None
        );
        for origin in [
            "http://evil.example",
            "http://127.0.0.1:8080",
            "https://127.0.0.1:7074",
            "null",
        ] {
            assert!(
                a.refuse(&headers("127.0.0.1:7074", Some(origin))).is_some(),
                "{origin}"
            );
        }
    }
}
