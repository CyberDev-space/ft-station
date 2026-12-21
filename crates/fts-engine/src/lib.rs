// SPDX-License-Identifier: GPL-3.0-only
//! The application engine as a library with no interface: audio, CAT, the network, decoding
//! sessions, the QSO automaton. An interface sends [`EngineCommand`]s and reads [`EngineEvent`]s;
//! it touches neither the sound card, the transceiver nor the decoder.
//!
//! ```no_run
//! use fts_engine::{Engine, EngineCommand, EngineEvent, Options};
//!
//! let (engine, events) = Engine::start(Options::default()).unwrap();
//! engine.send(EngineCommand::Monitor(true));
//! while let Some(event) = events.recv() {
//!     if let EngineEvent::Decode(d) = event {
//!         println!("{} {:>3} {:>4.1} {:>4} {}", d.time, d.snr, d.dt, d.freq, d.text);
//!     }
//! }
//! ```

// PTT is released as the engine's threads are dropped, a panic's unwinding included: built to
// abort on a panic, a bug would leave the transmitter keyed.
#[cfg(not(panic = "unwind"))]
compile_error!("fts-engine releases PTT as a panic unwinds: build it with panic = \"unwind\"");

mod all_txt;
pub mod api;
#[cfg(feature = "audio")]
mod audio;
mod browse;
mod call3;
mod decoder;
mod engine;
pub mod hamlib;
pub mod hamlib_update;
pub mod heard_by;
mod omnirig;
pub mod palette;
pub mod playback;
pub mod pskreporter;
pub mod qrz;
pub mod rig;
pub mod rx;
mod save;
pub mod settings;
pub mod site;
pub mod sntp;
mod time;
pub mod view;
pub mod wsjtx_udp;

pub use api::{EngineCommand, EngineEvent};
pub use engine::{CommandSender, Engine, EngineEvents, Options};
/// WSJT-X's decode highlighting: the kinds of decode, the defaults the "Colors" tab resets to.
pub use fts_core::flags;
pub use fts_core::highlight;
pub use settings::Settings;
pub use view::View;

/// The program's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;

    /// A new empty folder for a test, under the system's temporary folder.
    pub(crate) fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fts-engine-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}
