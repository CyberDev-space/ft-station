// SPDX-License-Identifier: GPL-3.0-only
//! The web build: the engine's API behind a page and one WebSocket.
//!
//! Nothing is decided here. A command from a page goes to the engine as it came; an event of the
//! engine goes to every page as it came, the waterfall as binary frames.
//! What the server keeps is [`View`], so that a page that opens late, or falls behind, is given
//! the state of things before the events that change it.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]
#![forbid(unsafe_code)]

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::{Arc, LazyLock, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::ws::{Message, Utf8Bytes, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use fts_engine::api::Level;
use fts_engine::{EngineCommand, EngineEvent, View, flags, highlight, palette};
use tokio::net::TcpListener;
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::sync::watch;

/// The port the page is served on unless told otherwise.
pub const DEFAULT_PORT: u16 = 7074;
/// The first byte of a binary frame: a line of the waterfall, its bins after it.
pub const SPECTRUM_FRAME: u8 = 0x01;
/// The spectrum under the waterfall for the line just sent: 0x02, then a height 0–255 a bin.
pub const GRAPH_FRAME: u8 = 0x02;
/// The stamp of the line that comes next, the first of a period: 0x03, then its UTF-8 text.
pub const STAMP_FRAME: u8 = 0x03;
/// Waterfall lines a page may fall behind by; it misses the older ones.
const SPECTRUM_BUFFER: usize = 32;
/// Events a page may fall behind by before it is given the whole view again.
const EVENTS_BUFFER: usize = 1024;

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLE_CSS: &str = include_str!("../web/style.css");
/// The picture of the author's blog, in "About".
const AUTHOR_PNG: &[u8] = include_bytes!("../../../assets/author.png");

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

/// Where each flag is in `flags.png` ([`flags::cell`]): a rule for each flag an entity has, in
/// steps of the size the page's style shows a flag at.
static FLAGS_CSS: LazyLock<String> = LazyLock::new(|| {
    flags::names()
        .iter()
        .filter_map(|name| {
            let (column, row) = flags::cell(name)?;
            Some(format!(
                ".flag-{name} {{ background-position: calc(-{column} * var(--flag-width)) \
                 calc(-{row} * var(--flag-height)); }}\n"
            ))
        })
        .collect()
});

/// What the page may load and connect to: itself, nothing else, and it is never put in a frame,
/// where another site could lay a button of its own over "Enable Tx".
const SECURITY_POLICY: &str = "default-src 'self'; img-src 'self' data:; connect-src 'self'; \
     base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Where the page may be opened from, by the address the browser connects from. It goes with
/// the address the server listens on and holds on its own: a request from further than this is
/// refused whatever address it came to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    /// No one, this machine neither: the window's build while its page is not open to the
    /// network ([`serve_to_network_by_setting`]).
    Nobody,
    /// This machine.
    #[default]
    Machine,
    /// This machine and its local network: the private and the link-local addresses.
    LocalNetwork,
    /// Wherever the address the operator named with `--listen` is reached from.
    Anywhere,
}

impl Reach {
    /// Whether a browser at `peer` may have the page.
    pub fn allows(self, peer: IpAddr) -> bool {
        let peer = peer.to_canonical();
        match self {
            Reach::Nobody => false,
            Reach::Anywhere => true,
            _ if peer.is_loopback() => true,
            Reach::Machine => false,
            Reach::LocalNetwork => match peer {
                IpAddr::V4(a) => a.is_private() || a.is_link_local(),
                IpAddr::V6(a) => a.is_unique_local() || a.is_unicast_link_local(),
            },
        }
    }
}

/// Between the engine and the pages.
pub struct Hub {
    view: Mutex<View>,
    events: broadcast::Sender<Utf8Bytes>,
    spectrum: broadcast::Sender<Bytes>,
    commands: Box<dyn Fn(EngineCommand) + Send + Sync>,
    reach: watch::Sender<Reach>,
}

impl Hub {
    /// `commands` takes what the pages ask of the engine.
    pub fn new(commands: impl Fn(EngineCommand) + Send + Sync + 'static) -> Arc<Hub> {
        Arc::new(Hub {
            view: Mutex::new(View::default()),
            events: broadcast::channel(EVENTS_BUFFER).0,
            spectrum: broadcast::channel(SPECTRUM_BUFFER).0,
            commands: Box::new(commands),
            reach: watch::Sender::new(Reach::Machine),
        })
    }

    /// From where the page may be opened from here on: this machine, until told otherwise. A
    /// page open from further is closed.
    pub fn set_reach(&self, reach: Reach) {
        self.reach.send_replace(reach);
    }

    /// From where the page may be opened now.
    pub fn reach(&self) -> Reach {
        *self.reach.borrow()
    }

    /// An event of the engine, to every page.
    pub fn publish(&self, event: &EngineEvent) {
        if let EngineEvent::Spectrum(row) = event {
            let frame = |kind: u8, body: &[u8]| {
                let mut frame = Vec::with_capacity(body.len() + 1);
                frame.push(kind);
                frame.extend_from_slice(body);
                Bytes::from(frame)
            };
            if let Some(stamp) = &row.stamp {
                let _ = self.spectrum.send(frame(STAMP_FRAME, stamp.as_bytes()));
            }
            let _ = self.spectrum.send(frame(SPECTRUM_FRAME, &row.bins));
            if !row.graph.is_empty() {
                let _ = self.spectrum.send(frame(GRAPH_FRAME, &row.graph));
            }
            return;
        }
        let text = match serde_json::to_string(event) {
            Ok(t) => Utf8Bytes::from(t),
            Err(_) => return,
        };
        // Under the lock, so that a page joining now gets this event either in its view or
        // after it, never in both and never in neither.
        let mut view = self.view.lock().unwrap_or_else(|e| e.into_inner());
        view.apply(event);
        let _ = self.events.send(text);
    }

    /// The settings' "Names in the network", which the page is opened by as by an address.
    fn names(&self) -> Vec<String> {
        let view = self.view.lock().unwrap_or_else(|e| e.into_inner());
        view.settings.web.names.clone()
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
    fn host_allowed(&self, host: &str, names: &[String]) -> bool {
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
                || self
                    .names
                    .iter()
                    .chain(names)
                    .any(|n| n.eq_ignore_ascii_case(name)))
    }

    /// `None` when the request may go on, else why not. `names` are the settings' "Names in the
    /// network" ([`fts_engine::settings::Web::names`]), allowed as `--allow-host` ones are.
    fn refuse(&self, headers: &HeaderMap, names: &[String]) -> Option<&'static str> {
        let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
        let Some(host) = host.filter(|h| self.host_allowed(h, names)) else {
            return Some(
                "ft-station: the page is not served under this name; add it to the names in \
                 the network in the settings, or start the program with --allow-host NAME",
            );
        };
        // The page itself, by http, or by https through a proxy that serves it over TLS under
        // its name (`ft.lan` of the owner's network): a page of another site has another origin
        // either way.
        let ours = |origin: &str| {
            ["http", "https"]
                .iter()
                .any(|scheme| origin.eq_ignore_ascii_case(&format!("{scheme}://{host}")))
        };
        match headers.get(header::ORIGIN).map(|o| o.to_str()) {
            None => None,
            Some(Ok(origin)) if ours(origin) => None,
            Some(_) => Some("ft-station: not from a page of this program"),
        }
    }
}

#[derive(Clone)]
struct App {
    hub: Arc<Hub>,
    access: Arc<Access>,
}

/// The page, its script and style, the waterfall's palettes, the default colours of decodes, the
/// flags of the countries and where each of them is, the picture of the author's blog, and the
/// WebSocket at `/ws`. It asks who connects ([`Reach`]), so it is served with the addresses
/// of the connections, as [`serve`] does.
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
        .route(
            "/flags.png",
            get(|| async { page("image/png", flags::PICTURE) }),
        )
        .route(
            "/flags.css",
            get(|| async { page("text/css; charset=utf-8", FLAGS_CSS.as_str()) }),
        )
        .route(
            "/author.png",
            get(|| async { page("image/png", AUTHOR_PNG) }),
        )
        .route("/ws", get(websocket))
        .fallback(|| async { StatusCode::NOT_FOUND })
        .layer(middleware::from_fn_with_state(app.clone(), guard))
        .with_state(app)
}

/// Serve the page on `listener` until the listener fails.
pub async fn serve(listener: TcpListener, hub: Arc<Hub>, access: Access) -> io::Result<()> {
    let app = router(hub, access).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, app).await
}

/// Serve the page where the setting says ([`fts_engine::settings::Web::lan`], in `lan`): on
/// this machine's own address, which `listener` is on, and on every address of the machine
/// instead while the setting is on, the same port. The listener is closed and another opened
/// when the setting changes; the pages that are open stay, but for those from the network when
/// it is closed to them ([`Hub::set_reach`]). `say` is told each change, for the operator.
///
/// On every address the page is still served to the local network alone
/// ([`Reach::LocalNetwork`]): a machine that the internet reaches does not give the station to
/// it at a tick in the settings.
pub async fn serve_by_setting(
    listener: TcpListener,
    hub: Arc<Hub>,
    access: Access,
    mut lan: watch::Receiver<bool>,
    say: impl Fn(Level, String),
) -> io::Result<()> {
    let port = listener.local_addr()?.port();
    let address = |open: bool| {
        let ip = if open {
            Ipv4Addr::UNSPECIFIED
        } else {
            Ipv4Addr::LOCALHOST
        };
        SocketAddr::from((ip, port))
    };
    let mut listener = Some(listener);
    // Whether the listener is on every address, and how far the operator was last told the
    // page is open.
    let mut open = false;
    let mut told = Reach::Machine;
    loop {
        let wanted = *lan.borrow_and_update();
        // Closed to the network before its address is, and opened to it after: at no moment
        // is a page served further than the setting says.
        if !wanted {
            hub.set_reach(Reach::Machine);
        }
        let serving = match listener.take() {
            Some(l) if wanted == open => l,
            held => {
                drop(held);
                match TcpListener::bind(address(wanted)).await {
                    Ok(l) => {
                        open = wanted;
                        l
                    }
                    // The address the page was on, then. Closed to the network it stays
                    // closed: the reach keeps the network out of an address it still has. The
                    // operator is told once the page is back there, not while it is on none.
                    Err(e) => {
                        let back = TcpListener::bind(address(open)).await;
                        if wanted {
                            let at = address(wanted);
                            say(
                                Level::Error,
                                format!("The page is not open to the local network: {at}: {e}"),
                            );
                        }
                        back?
                    }
                }
            }
        };
        let reach = if wanted && open {
            Reach::LocalNetwork
        } else {
            Reach::Machine
        };
        hub.set_reach(reach);
        if reach != told {
            told = reach;
            say(
                Level::Info,
                match reach {
                    Reach::LocalNetwork => opened(port),
                    _ => "The page is served to this machine only".into(),
                },
            );
        }
        tokio::select! {
            r = serve(serving, hub.clone(), access.clone()) => return r,
            // The setting changed: the server and its listener end here, and the pages that
            // are open go on, each a task of its own.
            Ok(()) = lan.changed() => {}
        }
    }
}

/// Serve the page to the local network while the setting is on ([`fts_engine::settings::Web::lan`],
/// in `lan`), on every address of the machine at `port`, and to no one while it is off, this
/// machine neither: the window's build, whose own interface is the window. Turned off, the
/// listener is closed, and so are the pages that are open. `say` is told each change, for the
/// operator.
///
/// The local network alone, as with [`serve_by_setting`] ([`Reach::LocalNetwork`]).
pub async fn serve_to_network_by_setting(
    port: u16,
    hub: Arc<Hub>,
    access: Access,
    mut lan: watch::Receiver<bool>,
    say: impl Fn(Level, String),
) -> io::Result<()> {
    hub.set_reach(Reach::Nobody);
    // Whether the operator was last told the page is open.
    let mut told = false;
    loop {
        if *lan.borrow_and_update() {
            let at = SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
            match TcpListener::bind(at).await {
                Ok(listener) => {
                    hub.set_reach(Reach::LocalNetwork);
                    told = true;
                    say(Level::Info, opened(port));
                    tokio::select! {
                        r = serve(listener, hub.clone(), access.clone()) => return r,
                        // The setting changed: the server and its listener end here.
                        Ok(()) = lan.changed() => {}
                    }
                    continue;
                }
                Err(e) => say(
                    Level::Error,
                    format!("The page is not open to the local network: {at}: {e}"),
                ),
            }
        } else {
            // Closed before anything else, the pages that are open with it.
            hub.set_reach(Reach::Nobody);
            if std::mem::take(&mut told) {
                say(Level::Info, "The page is served to no one".into());
            }
        }
        if lan.changed().await.is_err() {
            return Ok(());
        }
    }
}

/// What the operator is told when the page is open to the local network: where, and what that
/// gives whoever opens it.
fn opened(port: u16) -> String {
    let warning = "Whoever opens it controls the station";
    match lan_address() {
        Some(a) => format!("The page is open to the local network: http://{a}:{port}/. {warning}"),
        None => format!("The page is open to the local network on port {port}. {warning}"),
    }
}

/// This machine's address on its local network: the one it would send from to the outside. It
/// is asked of the system's routes and nothing is sent. `None` when there is no such route or
/// the address is not a local network's.
pub fn lan_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // An address of nobody's (TEST-NET-1, RFC 5737). Connecting a UDP socket picks the route
    // and the address to send from, and sends no packet.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(a) if a.is_private() || a.is_link_local() => Some(a),
        _ => None,
    }
}

fn page(kind: &'static str, body: impl IntoResponse) -> Response {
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

async fn guard(
    State(app): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    if !app.hub.reach.borrow().allows(peer.ip()) {
        let why = "ft-station: the page is not served to this address";
        return (StatusCode::FORBIDDEN, why).into_response();
    }
    match app.access.refuse(request.headers(), &app.hub.names()) {
        None => next.run(request).await,
        Some(why) => (StatusCode::FORBIDDEN, why).into_response(),
    }
}

async fn websocket(
    ws: WebSocketUpgrade,
    State(app): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Response {
    ws.on_upgrade(move |socket| session(socket, app.hub, peer.ip()))
}

/// One page, open from `peer`: the view first, then every event; its commands to the engine.
async fn session(mut socket: WebSocket, hub: Arc<Hub>, peer: IpAddr) {
    let mut spectrum = hub.spectrum.subscribe();
    let mut reach = hub.reach.subscribe();
    if !reach.borrow_and_update().allows(peer) {
        return;
    }
    let (view, mut events) = hub.join();
    if socket.send(Message::Text(view)).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            // The page may no longer be open from where this one is: closed, and what it could
            // do to the station with it.
            Ok(()) = reach.changed() => {
                if !reach.borrow_and_update().allows(peer) {
                    return;
                }
            }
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
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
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
    fn the_page_is_open_as_far_as_the_reach_says() {
        let from = |reach: Reach, peer: &str| reach.allows(peer.parse().unwrap());
        for peer in ["127.0.0.1", "127.8.9.10", "::1", "::ffff:127.0.0.1"] {
            assert!(from(Reach::Machine, peer), "{peer}");
        }
        let local = [
            "10.0.0.7",
            "172.16.0.1",
            "172.31.255.254",
            "192.168.2.40",
            "169.254.10.20",
            "::ffff:192.168.2.40",
            "fd12:3456::1",
            "fe80::1",
        ];
        // A carrier's shared addresses (100.64/10) are not a local network: the neighbours
        // there are strangers.
        let far = [
            "8.8.8.8",
            "172.32.0.1",
            "192.169.0.1",
            "100.64.0.1",
            "203.0.113.5",
            "2001:db8::1",
            "::ffff:8.8.8.8",
        ];
        for peer in local {
            assert!(!from(Reach::Machine, peer), "{peer}");
            assert!(from(Reach::LocalNetwork, peer), "{peer}");
        }
        for peer in far {
            assert!(!from(Reach::Machine, peer), "{peer}");
            assert!(!from(Reach::LocalNetwork, peer), "{peer}");
            assert!(from(Reach::Anywhere, peer), "{peer}");
        }
        assert!(from(Reach::LocalNetwork, "127.0.0.1"));
        for peer in ["127.0.0.1", "::1"].into_iter().chain(local).chain(far) {
            assert!(!from(Reach::Nobody, peer), "{peer}");
        }
        assert_eq!(Reach::default(), Reach::Machine);
    }

    #[test]
    fn the_page_is_served_only_by_address_and_only_to_itself() {
        let a = Access {
            names: vec!["shack-pi".into()],
        };
        let none: &[String] = &[];
        for host in [
            "127.0.0.1:7074",
            "localhost:7074",
            "[::1]:7074",
            "192.168.2.40:7074",
            "SHACK-PI:7074",
            "127.0.0.1",
        ] {
            assert_eq!(a.refuse(&headers(host, None), none), None, "{host}");
        }
        for host in ["evil.example:7074", "evil.example", "[::1", ":7074", ""] {
            assert!(a.refuse(&headers(host, None), none).is_some(), "{host}");
        }
        // The page itself, and the page through a proxy with TLS.
        for origin in ["http://127.0.0.1:7074", "https://127.0.0.1:7074"] {
            let refused = a.refuse(&headers("127.0.0.1:7074", Some(origin)), none);
            assert_eq!(refused, None, "{origin}");
        }
        for origin in [
            "http://evil.example",
            "https://evil.example",
            "http://127.0.0.1:8080",
            "null",
        ] {
            assert!(
                a.refuse(&headers("127.0.0.1:7074", Some(origin)), none)
                    .is_some(),
                "{origin}"
            );
        }
        // A name of the settings' "Names in the network", as `ft.lan` behind the owner's Caddy.
        let names = ["ft.lan".to_string()];
        assert!(a.refuse(&headers("ft.lan", None), none).is_some());
        let through_proxy = headers("ft.lan", Some("https://ft.lan"));
        assert_eq!(a.refuse(&through_proxy, &names), None);
        let foreign = headers("ft.lan", Some("https://evil.example"));
        assert!(a.refuse(&foreign, &names).is_some());
    }
}
