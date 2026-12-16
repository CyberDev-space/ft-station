// SPDX-License-Identifier: GPL-3.0-only
//! The web build as a browser sees it: one WebSocket, the view, the events, the waterfall.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ft_station_web::{Access, Hub, router};
use fts_engine::api::{
    CatPort, Country, DecodeEvent, Grid, Marks, Mode, RigModel, Rigs, SpectrumRow, Tx, Wave,
};
use fts_engine::settings::{
    Continent, Depth, Filter, Ignore, IgnoreList, ModeSwitch, Priority, PttMethod, Rig, RigKind,
    Save, SavePeriods, SerialParams,
};
use fts_engine::{Engine, EngineCommand, EngineEvent, Options, Settings};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Page = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn serve(hub: Arc<Hub>, access: Access) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router(hub, access)).await });
    addr
}

async fn open(addr: SocketAddr) -> Page {
    connect_async(format!("ws://{addr}/ws")).await.unwrap().0
}

/// The next message, waiting a while for it.
async fn next(page: &mut Page) -> Message {
    tokio::time::timeout(Duration::from_secs(120), page.next())
        .await
        .expect("a message in time")
        .expect("the connection open")
        .expect("a message")
}

/// The next JSON message, the waterfall passed over.
async fn next_json(page: &mut Page) -> Value {
    loop {
        if let Message::Text(text) = next(page).await {
            return serde_json::from_str(text.as_str()).unwrap();
        }
    }
}

fn decode(id: u64) -> EngineEvent {
    EngineEvent::Decode(DecodeEvent {
        id,
        mode: Mode::Ft8,
        period: 7,
        time: "101500".into(),
        snr: -10,
        dt: 0.1,
        freq: 1500,
        text: "CQ K1ABC FN42".into(),
        wave: Wave::Fast,
        apriori: None,
        low_confidence: false,
        marks: Marks::default(),
        to_me: false,
        cq: true,
        rx_window: true,
        band_activity: true,
        separator: None,
    })
}

/// A page is given the view first, then the events as they come and the waterfall in binary
/// frames; what it asks goes to the engine, all but ending the program.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_gets_the_view_then_the_events_and_its_commands_reach_the_engine() {
    let (tx, commands) = std::sync::mpsc::channel();
    let hub = Hub::new(move |c| {
        let _ = tx.send(c);
    });
    hub.publish(EngineEvent::Started {
        version: "0.1.0".into(),
        settings: Settings::default(),
        config_dir: "/config".into(),
    });
    hub.publish(decode(1));
    let addr = serve(hub.clone(), Access::default()).await;
    let mut page = open(addr).await;

    let first = next_json(&mut page).await;
    assert_eq!(first["view"]["version"], "0.1.0");
    assert_eq!(first["view"]["band_activity"][0]["text"], "CQ K1ABC FN42");
    assert_eq!(first["view"]["rx_frequency"][0]["decode"]["id"], 1);
    assert_eq!(first["view"]["decoding"], false);
    // The country filter as the page reads it: two lists, a switch for each, the continents.
    assert_eq!(
        first["view"]["settings"]["filter"],
        json!({ "exclude": false, "excluded": [], "hunt": false, "wanted": [], "continents": [] })
    );
    assert_eq!(first["view"]["countries"], json!([]));

    hub.publish(EngineEvent::Hidden(3));
    assert_eq!(next_json(&mut page).await, json!({ "hidden": 3 }));
    // The countries of `cty.dat`, for the filter's lists.
    hub.publish(EngineEvent::Countries(vec![Country {
        name: "Ukraine".into(),
        prefix: "UR".into(),
    }]));
    assert_eq!(
        next_json(&mut page).await,
        json!({ "countries": [{ "name": "Ukraine", "prefix": "UR" }] })
    );
    // WSJT-X's "Decode" lit.
    hub.publish(EngineEvent::Decoding(true));
    assert_eq!(next_json(&mut page).await, json!({ "decoding": true }));
    hub.publish(EngineEvent::PlaybackDone);
    assert_eq!(next_json(&mut page).await, json!("playback_done"));
    // WSJT-X's "Rig:" and "Port:" lists.
    hub.publish(EngineEvent::Rigs(Rigs {
        hamlib: "Hamlib 4.6.5".into(),
        hamlib_error: None,
        library: "libhamlib.so.4".into(),
        models: vec![RigModel {
            model: 2028,
            name: "Kenwood TS-480".into(),
            port: CatPort::Serial,
            cat_ptt: true,
            mic_data: false,
        }],
        serial_ports: vec!["COM5".into()],
        omnirig: true,
    }));
    assert_eq!(
        next_json(&mut page).await,
        json!({ "rigs": {
            "hamlib": "Hamlib 4.6.5",
            "hamlib_error": null,
            "library": "libhamlib.so.4",
            "models": [{
                "model": 2028,
                "name": "Kenwood TS-480",
                "port": "serial",
                "cat_ptt": true,
                "mic_data": false
            }],
            "serial_ports": ["COM5"],
            "omnirig": true
        }})
    );
    hub.publish(EngineEvent::Spectrum(SpectrumRow {
        hz_per_bin: 2.9296875,
        bins: vec![0, 7, 255],
    }));
    match next(&mut page).await {
        Message::Binary(frame) => assert_eq!(frame.as_ref(), [0x01, 0, 7, 255]),
        other => panic!("{other:?}"),
    }

    for text in [
        r#"{"rx_frequency":1200}"#,
        r#""enable_tx""#,
        r#""activity""#,
        r#"{"tune":true}"#,
        r#"{"tx_level":-12.5}"#,
        // "Decode", and a double click on the waterfall.
        r#""decode_again""#,
        // WSJT-X's "Radio": its lists, "Test CAT", "Test PTT" and the dialog closed.
        r#""list_rigs""#,
        r#"{"test_cat":{"kind":"hamlib","model":2028,"serial_port":"COM5","serial":{"baud":115200},"ptt":"cat"}}"#,
        r#"{"test_ptt":true}"#,
        r#"{"test_cat":null}"#,
        // What tab "1", DX Call, DX Grid, Report and Pounce send.
        r#"{"dx_call":"k1abc"}"#,
        r#"{"dx_grid":"FN42"}"#,
        r#"{"dx_grid":null}"#,
        r#"{"report":-5}"#,
        r#"{"message":{"tx":"Tx5","text":"TNX 73 GL"}}"#,
        r#"{"select":"Tx3"}"#,
        r#"{"now":"Tx2"}"#,
        r#""generate_messages""#,
        r#"{"pounce":true}"#,
        // What the menu "Save" and the settings' "Save Directory" send.
        r#"{"settings":{"save":{"periods":"decoded","dir":"/data/save","remove_after_30_days":true}}}"#,
        // What WSJT-Z's tabs "Ignore" and "Others", a decode's menu and the settings' "Ignore
        // List" send.
        r#""ignore_dx_call""#,
        r#"{"ignore_decode":7}"#,
        r#"{"ignore_list":["K1ABC","w1aw"]}"#,
        r#""clear_ignored""#,
        r#""keep_ignored""#,
        r#"{"settings":{"priority":"farthest","mode_switch":{"enabled":true,"auto_call":3},"ignore":{"permanent":["W1AW"],"auto":false,"reset_minutes":30}}}"#,
        // What the "UaHam" tab's switches and the settings' "UaHam Filter" send.
        r#"{"settings":{"filter":{"exclude":true,"excluded":["UA","UA9"],"hunt":false,"wanted":["JA"],"continents":["AS","EU"]}}}"#,
        r#""shutdown""#,
    ] {
        page.send(Message::text(text)).await.unwrap();
    }
    let refusal = next_json(&mut page).await;
    assert_eq!(refusal["notice"]["level"], "error", "{refusal}");
    let got: Vec<_> = commands.try_iter().collect();
    assert_eq!(
        got,
        [
            EngineCommand::RxFrequency(1200),
            EngineCommand::EnableTx,
            EngineCommand::Activity,
            EngineCommand::Tune(true),
            EngineCommand::TxLevel(-12.5),
            EngineCommand::DecodeAgain,
            EngineCommand::ListRigs,
            EngineCommand::TestCat(Some(Box::new(Rig {
                kind: RigKind::Hamlib,
                model: 2028,
                serial_port: "COM5".into(),
                serial: SerialParams {
                    baud: 115_200,
                    ..SerialParams::default()
                },
                ptt: PttMethod::Cat,
                ..Rig::default()
            }))),
            EngineCommand::TestPtt(true),
            EngineCommand::TestCat(None),
            EngineCommand::DxCall("k1abc".into()),
            EngineCommand::DxGrid(Grid::parse("FN42")),
            EngineCommand::DxGrid(None),
            EngineCommand::Report(-5),
            EngineCommand::Message {
                tx: Tx::Tx5,
                text: "TNX 73 GL".into()
            },
            EngineCommand::Select(Tx::Tx3),
            EngineCommand::Now(Tx::Tx2),
            EngineCommand::GenerateMessages,
            EngineCommand::Pounce(true),
            EngineCommand::Settings(Box::new(Settings {
                save: Save {
                    periods: SavePeriods::Decoded,
                    dir: Some("/data/save".into()),
                    remove_after_30_days: true,
                },
                ..Settings::default()
            })),
            EngineCommand::IgnoreDxCall,
            EngineCommand::IgnoreDecode(7),
            EngineCommand::IgnoreList(vec!["K1ABC".into(), "w1aw".into()]),
            EngineCommand::ClearIgnored,
            EngineCommand::KeepIgnored,
            EngineCommand::Settings(Box::new(Settings {
                priority: Priority::Farthest,
                mode_switch: ModeSwitch {
                    enabled: true,
                    auto_call: 3,
                    ..ModeSwitch::default()
                },
                ignore: Ignore {
                    permanent: IgnoreList::new(["W1AW"]),
                    auto: false,
                    reset_minutes: 30,
                },
                ..Settings::default()
            })),
            EngineCommand::Settings(Box::new(Settings {
                filter: Filter {
                    exclude: true,
                    excluded: vec!["UA".into(), "UA9".into()],
                    hunt: false,
                    wanted: vec!["JA".into()],
                    continents: vec![Continent::Asia, Continent::Europe],
                },
                ..Settings::default()
            })),
        ]
    );
}

/// A page of another site open in the same browser cannot connect, nor can one that reaches the
/// program by a name pointed at this machine; the program's own page can.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_programs_own_page_connects() {
    let hub = Hub::new(|_| {});
    let addr = serve(
        hub,
        Access {
            names: vec!["shack-pi".into()],
        },
    )
    .await;
    let request = |header: &'static str, value: String| {
        let mut r = format!("ws://{addr}/ws").into_client_request().unwrap();
        r.headers_mut()
            .insert(header, HeaderValue::from_str(&value).unwrap());
        r
    };
    for (header, value) in [
        ("Origin", "http://evil.example".to_string()),
        ("Origin", format!("http://localhost:{}", addr.port() + 1)),
        ("Host", format!("evil.example:{}", addr.port())),
    ] {
        match connect_async(request(header, value.clone())).await {
            Err(tungstenite::Error::Http(r)) => assert_eq!(r.status(), 403, "{value}"),
            other => panic!("{header}: {value}: {:?}", other.map(|_| ())),
        }
    }
    for (header, value) in [
        ("Origin", format!("http://{addr}")),
        ("Host", format!("shack-pi:{}", addr.port())),
    ] {
        let (mut page, _) = connect_async(request(header, value)).await.unwrap();
        assert!(next_json(&mut page).await.get("view").is_some());
    }
}

/// The page, its script and its style come from the program itself, and the page says it may be
/// put in no frame.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_is_served_with_its_policy() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let addr = serve(Hub::new(|_| {}), Access::default()).await;
    for (path, kind) in [
        ("/", "text/html"),
        ("/app.js", "text/javascript"),
        ("/style.css", "text/css"),
        ("/palettes.json", "application/json"),
        ("/highlighting.json", "application/json"),
    ] {
        let mut s = TcpStream::connect(addr).await.unwrap();
        let request = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
        s.write_all(request.as_bytes()).await.unwrap();
        let mut answer = String::new();
        s.read_to_string(&mut answer).await.unwrap();
        let head = answer
            .split("\r\n\r\n")
            .next()
            .unwrap()
            .to_ascii_lowercase();
        assert!(head.starts_with("http/1.1 200"), "{path}: {head}");
        assert!(head.contains(&format!("content-type: {kind}")), "{head}");
        assert!(head.contains("frame-ancestors 'none'"), "{head}");
    }
}

/// Recordings played by the real engine reach the page, both waves of decodes, and a page that
/// opens afterwards finds them in its view.
#[tokio::test(flavor = "multi_thread")]
async fn recordings_played_by_the_engine_reach_every_page() {
    let dir = std::env::temp_dir().join(format!("ft-station-web-it-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut settings = Settings::default();
    settings.udp.enabled = false;
    settings.site.enabled = false;
    // The quick fast phase leaves messages to the background wave in every recording. At full
    // depth these three have none left for it: the one the background alone decoded,
    // `<...> DF1XG JO53` in the last of them, is sent a second time there and is found sent
    // again, in the fast wave.
    settings.decoding.depth = Depth::Quick;
    fts_engine::settings::save(&dir, &settings, "").unwrap();
    let (engine, events) = Engine::start(Options {
        config_dir: Some(dir.clone()),
        ..Options::default()
    })
    .unwrap();
    let hub = Hub::new({
        let sender = engine.sender();
        move |c| {
            sender.send(c);
        }
    });
    let pump = std::thread::spawn({
        let hub = hub.clone();
        move || {
            while let Some(e) = events.recv() {
                let stopped = e == EngineEvent::Stopped;
                hub.publish(e);
                if stopped {
                    break;
                }
            }
        }
    });
    let addr = serve(hub, Access::default()).await;
    let mut page = open(addr).await;
    assert!(next_json(&mut page).await.get("view").is_some());

    let files: Vec<PathBuf> = [
        "191111_110630.wav",
        "191111_110645.wav",
        "191111_110700.wav",
    ]
    .iter()
    .map(|f| std::fs::canonicalize(PathBuf::from("../../testdata/ft8/ft8_lib").join(f)).unwrap())
    .collect();
    let play = json!({ "playback": { "files": files, "realtime": false } });
    page.send(Message::text(play.to_string())).await.unwrap();
    let mut decodes = Vec::new();
    let mut listening = Vec::new();
    loop {
        let v = next_json(&mut page).await;
        if v == json!("playback_done") {
            break;
        }
        if let Some(d) = v.get("decode") {
            decodes.push(d.clone());
        }
        if let Some(l) = v.get("listening") {
            listening.push(l.clone());
        }
    }
    let waves: Vec<_> = decodes.iter().map(|d| d["wave"].clone()).collect();
    assert!(waves.contains(&json!("fast")) && waves.contains(&json!("background")));
    assert!(decodes.len() >= 10, "{decodes:?}");
    assert_eq!(listening, [json!("recordings"), json!("off")]);

    let mut late = open(addr).await;
    let view = next_json(&mut late).await;
    let kept = view["view"]["band_activity"].as_array().unwrap();
    assert_eq!(kept.len(), decodes.len());
    assert_eq!(kept.last(), decodes.last());
    assert_eq!(view["view"]["listening"], "off");

    drop(engine);
    pump.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
