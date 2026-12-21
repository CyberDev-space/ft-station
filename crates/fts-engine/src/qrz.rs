// SPDX-License-Identifier: GPL-3.0-only
//! Algorithm from WSJT-X, UaHam fork, `UaHam/QrzLookup.cpp` (GPL-3.0).
//!
//! Callsign lookups on QRZ.com's XML service.
//!
//! A session key bought with the account's name and password, a lookup with the key, one quiet
//! new session when QRZ says the old one ran out, QRZ's own words when it refuses. What QRZ
//! answers is shown to the operator and goes nowhere else: its terms forbid passing it on.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use crate::api::{QrzAnswer, QrzRecord};

pub const SERVICE_URL: &str = "https://xmldata.qrz.com/xml/";

enum Request {
    Credentials { user: String, password: String },
    Lookup(String),
}

/// The lookup thread: requests in, answers out through `on_answer`.
pub struct Qrz {
    requests: Option<mpsc::Sender<Request>>,
    thread: Option<JoinHandle<()>>,
}

impl Qrz {
    pub fn start(
        user: String,
        password: String,
        on_answer: impl Fn(QrzAnswer) + Send + 'static,
    ) -> Qrz {
        let (tx, rx) = mpsc::channel();
        #[expect(
            clippy::expect_used,
            reason = "the system refuses a thread only when out of threads or memory: the engine stops then, and unwinding releases PTT"
        )]
        let thread = std::thread::Builder::new()
            .name("qrz".into())
            .spawn(move || run(user, password, rx, on_answer))
            .expect("a thread for QRZ");
        Qrz {
            requests: Some(tx),
            thread: Some(thread),
        }
    }

    pub fn credentials(&self, user: &str, password: &str) {
        self.send(Request::Credentials {
            user: user.to_string(),
            password: password.to_string(),
        });
    }

    pub fn lookup(&self, call: &str) {
        self.send(Request::Lookup(call.trim().to_ascii_uppercase()));
    }

    fn send(&self, r: Request) {
        if let Some(tx) = &self.requests {
            let _ = tx.send(r);
        }
    }
}

impl Drop for Qrz {
    fn drop(&mut self) {
        self.requests = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(
    mut user: String,
    mut password: String,
    requests: mpsc::Receiver<Request>,
    on_answer: impl Fn(QrzAnswer),
) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let get = |query: &[(&str, &str)]| -> Result<String, String> {
        let mut request = agent.get(SERVICE_URL);
        for (k, v) in query {
            request = request.query(*k, *v);
        }
        request
            .call()
            .map_err(|e| e.to_string())?
            .body_mut()
            .read_to_string()
            .map_err(|e| e.to_string())
    };
    let mut key = String::new();
    for request in requests {
        match request {
            Request::Credentials {
                user: u,
                password: p,
            } => {
                // A session bought with the old ones is no good now.
                user = u;
                password = p;
                key.clear();
            }
            Request::Lookup(call) => {
                let failed = |reason: String| QrzAnswer::Failed {
                    call: call.clone(),
                    reason,
                };
                if user.is_empty() || password.is_empty() {
                    on_answer(failed("no QRZ.com account in the settings".into()));
                    continue;
                }
                let mut retried = false;
                let answer = loop {
                    if key.is_empty() {
                        match get(&[("username", &user), ("password", &password)]).map(|x| read(&x))
                        {
                            Err(e) => break failed(e),
                            Ok(r) if !r.error.is_empty() || r.key.is_empty() => {
                                break failed(if r.error.is_empty() {
                                    "no session key returned".into()
                                } else {
                                    r.error
                                });
                            }
                            Ok(r) => key = r.key,
                        }
                    }
                    match get(&[("s", &key), ("callsign", &call)]).map(|x| read(&x)) {
                        Err(e) => break failed(e),
                        Ok(r) if !r.error.is_empty() => {
                            // A session runs out after a while unused, and QRZ says so as an
                            // ordinary error: one new session, quietly.
                            if r.error.to_lowercase().contains("session") && !retried {
                                retried = true;
                                key.clear();
                                continue;
                            }
                            break failed(r.error);
                        }
                        Ok(r) => break QrzAnswer::Found(r.record),
                    }
                };
                on_answer(answer);
            }
        }
    }
}

#[derive(Debug, Default, PartialEq)]
struct Parsed {
    key: String,
    error: String,
    record: QrzRecord,
}

/// The elements QRZ's answer is read for, wherever they stand in it.
fn read(xml: &str) -> Parsed {
    let mut p = Parsed::default();
    let mut rest = xml;
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        if rest.starts_with(['/', '?', '!']) {
            continue;
        }
        let name_end = rest
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .unwrap_or(rest.len());
        let name = &rest[..name_end];
        let Some(close) = rest.find('>') else { break };
        let empty = rest[..close].ends_with('/');
        rest = &rest[close + 1..];
        let text = if empty {
            String::new()
        } else {
            unescape(&rest[..rest.find('<').unwrap_or(rest.len())])
        };
        let r = &mut p.record;
        match name {
            "Key" => p.key = text,
            "Error" => p.error = text,
            "call" => r.call = text,
            "fname" => r.name = text,
            // QRZ gives the name in two, first name then surname.
            "name" => {
                r.name = if r.name.is_empty() {
                    text
                } else {
                    format!("{} {text}", r.name)
                }
            }
            "addr1" => r.address = text,
            "addr2" => r.town = text,
            "state" => r.state = text,
            "zip" => r.postcode = text,
            "country" => r.country = text,
            "grid" => r.grid = text,
            "email" => r.email = text,
            _ => {}
        }
    }
    p
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let Some(semi) = rest.find(';') else { break };
        let entity = &rest[1..semi];
        let c = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        if let Some(c) = c {
            out.push(c);
            rest = &rest[semi + 1..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn an_answer_of_qrz_is_read() {
        let xml = r#"<?xml version="1.0" encoding="utf-8" ?>
<QRZDatabase version="1.34" xmlns="http://xmldata.qrz.com">
  <Callsign>
    <call>K1ABC</call>
    <fname>John &amp; Jane</fname>
    <name>Doe</name>
    <addr1>1 Main St</addr1>
    <addr2>Boston</addr2>
    <state>MA</state>
    <zip>02101</zip>
    <country>United States</country>
    <grid>FN42ai</grid>
    <email/>
  </Callsign>
  <Session>
    <Key>2331uf894c4bd29f3923f3bacf02c532d7bd9</Key>
    <Count>123</Count>
  </Session>
</QRZDatabase>"#;
        let p = read(xml);
        assert_eq!(p.key, "2331uf894c4bd29f3923f3bacf02c532d7bd9");
        assert_eq!(p.error, "");
        assert_eq!(
            p.record,
            QrzRecord {
                call: "K1ABC".into(),
                name: "John & Jane Doe".into(),
                address: "1 Main St".into(),
                town: "Boston".into(),
                state: "MA".into(),
                postcode: "02101".into(),
                country: "United States".into(),
                grid: "FN42ai".into(),
                email: String::new(),
            }
        );
        let p =
            read("<QRZDatabase><Session><Error>Session Timeout</Error></Session></QRZDatabase>");
        assert_eq!(p.error, "Session Timeout");
        assert_eq!(unescape("a &#x41;&#66; &bogus; b"), "a AB &bogus; b");
    }

    /// Something like XML: elements, entities, and what an answer cut short or mangled holds.
    fn xml_like() -> impl Strategy<Value = String> {
        let piece = prop_oneof![
            "</?(Key|Error|call|fname|name|addr1|grid|[A-Za-z]{1,8})( [a-z]{1,4}=\"[^\"<>]{0,6}\")?/?>",
            "&(amp|lt|gt|quot|apos|#[0-9]{0,8}|#x[0-9A-Fa-f]{0,8}|[a-z]{0,6});?",
            "\\PC{0,10}",
            "[<>&;/#x ]{0,6}",
        ];
        prop::collection::vec(piece, 0..16).prop_map(|pieces| pieces.concat())
    }

    proptest! {
        /// QRZ's answer is what a server on the network sent: any text is read, and text with
        /// no entity in it is left as it is, but for the spaces around it.
        #[test]
        fn any_text_reads_as_an_answer(xml in xml_like(), plain in "[^&]{0,16}") {
            let _ = read(&xml);
            prop_assert_eq!(unescape(&plain), plain.trim());
        }
    }
}
