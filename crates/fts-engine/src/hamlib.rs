// SPDX-License-Identifier: GPL-3.0-only
//! The transceiver through the Hamlib library, loaded while the program runs rather than linked
//! when it is built (the owner's decision of 2026-12-04; rule 9). Building and CI
//! need no Hamlib, and without it the program still has `rigctld` and VOX. The operator updates
//! Hamlib as WSJT-X's users do. Hamlib is LGPL-2.1-or-later, which a GPL-3.0 program may load.
//!
//! What WSJT-X does with the library (`Transceiver/HamlibTransceiver.cpp`,
//! `Transceiver/TransceiverFactory.cpp`) is done here with functions whose arguments are numbers,
//! strings and handles only: the layout of Hamlib's structures changes between versions. The port
//! is set up by Hamlib's own configuration names (`rig_token_lookup`, `rig_set_conf`), and what a
//! model can do is asked one thing at a time (`rig_get_caps_int`, Hamlib 4.2 on).

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]
#![expect(
    unsafe_code,
    reason = "Hamlib is a C library loaded at run time: every call into it is unsafe"
)]

use std::ffi::{CStr, CString, c_char, c_int, c_long, c_uint, c_void};
use std::io;
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::api::{CatPort, MeterKind, RigModel};
use crate::rig::{Refused, RigController};
use crate::settings::{
    AudioSource, ControlLine, DataBits, Handshake, PttMethod, Rig, RigKind, StopBits,
};

/// A Hamlib model, `rig_model_t`.
pub type Model = u32;
/// Hamlib's "Dummy", which keeps what it is told: WSJT-X's "None", which keys PTT on DTR or RTS
/// through it.
pub const DUMMY: Model = 1;
/// "Hamlib NET rigctl": the program speaks to `rigctld` itself ([`RigKind::Rigctld`]).
pub const NET_RIGCTL: Model = 2;
/// The "Dummy" without VFOs, for Hamlib's own tests, which WSJT-X leaves out of its list.
const DUMMY_NOVFO: Model = 6;

/// `RIG *`.
type Handle = *mut c_void;
type Vfo = c_uint;
type Freq = f64;
type RMode = u64;
type Width = c_long;
type Token = c_long;

const VFO_A: Vfo = 1;
const VFO_B: Vfo = 1 << 1;
const VFO_SUB: Vfo = 1 << 25;
const VFO_MAIN: Vfo = 1 << 26;
const VFO_CURR: Vfo = 1 << 29;
const PTT_OFF: c_int = 0;
const PTT_ON: c_int = 1;
const PTT_ON_DATA: c_int = 3;
const SPLIT_OFF: c_int = 0;
const SPLIT_ON: c_int = 1;
/// `RIG_PASSBAND_NOCHANGE`: the mode changes, the filter the operator chose stays, as WSJT-X
/// sets it.
const PASSBAND_NOCHANGE: Width = -1;
/// `rig_caps_int_e`.
const CAPS_PORT_TYPE: c_int = 2;
const CAPS_PTT_TYPE: c_int = 3;
/// `rig_caps_cptr_e`.
const CAPS_MFG_NAME: c_int = 1;
const CAPS_MODEL_NAME: c_int = 2;
/// `ptt_type_t`.
const PTT_RIG: u64 = 1;
const PTT_RIG_MICDATA: u64 = 5;
/// `rig_port_t`.
const PORT_SERIAL: u64 = 1;
const PORT_NETWORK: u64 = 2;
const PORT_USB: u64 = 9;
/// `RIG_DEBUG_ERR`: Hamlib writes its errors to standard error, and nothing more.
const DEBUG_ERR: c_int = 2;
/// `RIG_CONF_END`: the model has no such configuration item.
const CONF_END: Token = 0;
/// `setting_t`: a level, `RIG_LEVEL_*`.
type Setting = u64;

/// `value_t`, a union of two words at most, of which a float level writes `f`.
#[repr(C)]
union Value {
    f: f32,
    _words: [usize; 2],
}

/// The level of a meter, `rig.h` of Hamlib 4.
fn level(kind: MeterKind) -> Setting {
    match kind {
        MeterKind::Swr => 1 << 28,
        MeterKind::Alc => 1 << 29,
        MeterKind::Power => 1 << 32,
    }
}

/// The functions of the library the program calls.
struct Api {
    load_all_backends: unsafe extern "C" fn() -> c_int,
    list_foreach_model: Option<
        unsafe extern "C" fn(extern "C" fn(Model, *mut c_void) -> c_int, *mut c_void) -> c_int,
    >,
    list_foreach: unsafe extern "C" fn(
        extern "C" fn(*const c_void, *mut c_void) -> c_int,
        *mut c_void,
    ) -> c_int,
    get_caps_int: unsafe extern "C" fn(Model, c_int) -> u64,
    get_caps_cptr: unsafe extern "C" fn(Model, c_int) -> *const c_char,
    init: unsafe extern "C" fn(Model) -> Handle,
    open: unsafe extern "C" fn(Handle) -> c_int,
    close: unsafe extern "C" fn(Handle) -> c_int,
    cleanup: unsafe extern "C" fn(Handle) -> c_int,
    token_lookup: unsafe extern "C" fn(Handle, *const c_char) -> Token,
    set_conf: unsafe extern "C" fn(Handle, Token, *const c_char) -> c_int,
    get_freq: unsafe extern "C" fn(Handle, Vfo, *mut Freq) -> c_int,
    set_freq: unsafe extern "C" fn(Handle, Vfo, Freq) -> c_int,
    set_mode: unsafe extern "C" fn(Handle, Vfo, RMode, Width) -> c_int,
    parse_mode: unsafe extern "C" fn(*const c_char) -> RMode,
    set_ptt: unsafe extern "C" fn(Handle, Vfo, c_int) -> c_int,
    set_split_freq: unsafe extern "C" fn(Handle, Vfo, Freq) -> c_int,
    set_split_mode: unsafe extern "C" fn(Handle, Vfo, RMode, Width) -> c_int,
    set_split_vfo: unsafe extern "C" fn(Handle, Vfo, c_int, Vfo) -> c_int,
    get_level: unsafe extern "C" fn(Handle, Vfo, Setting, *mut Value) -> c_int,
    get_vfo_list: Option<unsafe extern "C" fn(Handle, *mut c_char, c_int) -> c_int>,
    rigerror: unsafe extern "C" fn(c_int) -> *const c_char,
    rigerror2: Option<unsafe extern "C" fn(c_int) -> *const c_char>,
    set_debug: unsafe extern "C" fn(c_int),
}

/// The Hamlib library, loaded.
pub struct Hamlib {
    api: Api,
    version: String,
    /// The file loaded, as it was named.
    path: PathBuf,
    /// What every model of the library can do, as it said before any transceiver was opened.
    models: Arc<Vec<RigModel>>,
    // Never unloaded: Hamlib may leave threads and exit handlers behind it.
    _library: ManuallyDrop<libloading::Library>,
}

impl Hamlib {
    /// The library at `path`, or where the system keeps it when `path` is empty: Linux's
    /// `libhamlib.so.4`, macOS's `libhamlib.4.dylib` where Homebrew and MacPorts put it,
    /// Windows' `libhamlib-4.dll`, WSJT-X's own among them.
    pub fn load(path: &str) -> Result<Arc<Hamlib>, String> {
        let path = path.trim();
        let candidates = if path.is_empty() {
            default_names()
        } else {
            vec![PathBuf::from(path)]
        };
        let mut first = None;
        for candidate in candidates {
            match open(&candidate) {
                Ok(library) => return Hamlib::bind(library, candidate).map(Arc::new),
                Err(e) => {
                    first.get_or_insert(failure(&candidate, &e));
                }
            }
        }
        Err(format!(
            "Hamlib: {}",
            first.unwrap_or_else(|| "no library".into())
        ))
    }

    fn bind(library: libloading::Library, path: PathBuf) -> Result<Hamlib, String> {
        macro_rules! needed {
            ($name:literal) => {
                // SAFETY: the type is the function's in Hamlib's `rig.h`, 4.2 to 4.6.
                *unsafe { library.get(concat!($name, "\0").as_bytes()) }
                    .map_err(|_| format!("Hamlib 4.2 or newer is needed: no {}", $name))?
            };
        }
        macro_rules! optional {
            ($name:literal) => {
                // SAFETY: as above, for a function only newer versions have.
                unsafe { library.get(concat!($name, "\0").as_bytes()) }
                    .ok()
                    .map(|f| *f)
            };
        }
        let api = Api {
            load_all_backends: needed!("rig_load_all_backends"),
            list_foreach_model: optional!("rig_list_foreach_model"),
            list_foreach: needed!("rig_list_foreach"),
            get_caps_int: needed!("rig_get_caps_int"),
            get_caps_cptr: needed!("rig_get_caps_cptr"),
            init: needed!("rig_init"),
            open: needed!("rig_open"),
            close: needed!("rig_close"),
            cleanup: needed!("rig_cleanup"),
            token_lookup: needed!("rig_token_lookup"),
            set_conf: needed!("rig_set_conf"),
            get_freq: needed!("rig_get_freq"),
            set_freq: needed!("rig_set_freq"),
            set_mode: needed!("rig_set_mode"),
            parse_mode: needed!("rig_parse_mode"),
            set_ptt: needed!("rig_set_ptt"),
            set_split_freq: needed!("rig_set_split_freq"),
            set_split_mode: needed!("rig_set_split_mode"),
            set_split_vfo: needed!("rig_set_split_vfo"),
            get_level: needed!("rig_get_level"),
            get_vfo_list: optional!("rig_get_vfo_list"),
            rigerror: needed!("rigerror"),
            rigerror2: optional!("rigerror2"),
            set_debug: needed!("rig_set_debug"),
        };
        // `hamlib_version` is a `const char[]`: the symbol's address is the text.
        // SAFETY: Hamlib 4 declares it so.
        let version = unsafe { library.get::<*const c_char>(b"hamlib_version\0") }
            .ok()
            .map(|v| text(*v))
            .unwrap_or_default();
        // SAFETY: a plain call, before any transceiver is opened.
        unsafe { (api.set_debug)(DEBUG_ERR) };
        let models = known_models(&api);
        Ok(Hamlib {
            api,
            version,
            path,
            models,
            _library: ManuallyDrop::new(library),
        })
    }

    /// "Hamlib 4.6.5 …", as the library says.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The file loaded: the path given, or the name of the system's or WSJT-X's library.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// WSJT-X's "Rig:" list: every model, by maker and name, but the two "Dummy" models, the
    /// first of which is WSJT-X's "None", and "Hamlib NET rigctl", which the program speaks to
    /// itself (`register_callback`).
    pub fn models(&self) -> Vec<RigModel> {
        let mut models: Vec<RigModel> = self
            .models
            .iter()
            .filter(|m| ![DUMMY, NET_RIGCTL, DUMMY_NOVFO].contains(&m.model))
            .cloned()
            .collect();
        models.sort_by_key(|m| m.name.to_lowercase());
        models
    }

    /// What WSJT-X's settings need to know of a model (`TransceiverFactory::Capabilities`), as
    /// the library said when it was loaded; nothing of a model it does not have.
    pub fn model(&self, model: Model) -> RigModel {
        self.models
            .iter()
            .find(|m| m.model == model)
            .cloned()
            .unwrap_or(RigModel {
                model,
                name: String::new(),
                port: CatPort::None,
                cat_ptt: false,
                mic_data: false,
            })
    }

    /// Hamlib's text for an error code, one line of it.
    fn error(&self, code: c_int) -> String {
        // SAFETY: Hamlib returns a static text for any code.
        let full = text(unsafe { (self.api.rigerror2.unwrap_or(self.api.rigerror))(code) });
        full.lines().next().unwrap_or_default().trim().to_string()
    }
}

/// Every backend of the library loaded and what each model can do read, once in the program's
/// life and before any transceiver is opened, as WSJT-X's `TransceiverFactory` reads them when it
/// starts. Hamlib keeps both for the whole process, and neither can be asked of it later:
/// - `rig_load_all_backends` empties the table of models and fills it again: a transceiver
///   opened meanwhile in another thread, whose `rig_init` loads its model's backend when the
///   model is not there, registers the model twice, and `rig_register` ends the program
///   (`exit(1)`);
/// - a model's capabilities, its CAT port among them, are there only once its backend is loaded;
/// - `rig_set_conf(…, "ptt_type", …)` writes into the model's own capabilities (`conf.c`): a
///   transceiver opened once with VOX leaves its model with no CAT PTT until the program ends.
fn known_models(api: &Api) -> Arc<Vec<RigModel>> {
    // A module loaded again, under another name, is the same module: its functions are where
    // they were.
    static KNOWN: Mutex<Vec<(usize, Arc<Vec<RigModel>>)>> = Mutex::new(Vec::new());
    let module = (api.load_all_backends as *const ()).addr();
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, models)) = known.iter().find(|(m, _)| *m == module) {
        return models.clone();
    }
    // SAFETY: a plain call.
    unsafe { (api.load_all_backends)() };
    let models: Arc<Vec<RigModel>> = Arc::new(
        registered(api)
            .into_iter()
            .map(|m| capabilities(api, m))
            .collect(),
    );
    known.push((module, models.clone()));
    models
}

/// The models the library has registered.
fn registered(api: &Api) -> Vec<Model> {
    extern "C" fn by_model(model: Model, numbers: *mut c_void) -> c_int {
        // SAFETY: `numbers` is the vector passed below, for the length of the call.
        unsafe { &mut *numbers.cast::<Vec<Model>>() }.push(model);
        1
    }
    extern "C" fn by_caps(caps: *const c_void, numbers: *mut c_void) -> c_int {
        // SAFETY: `struct rig_caps` has begun with its `rig_model_t` in every Hamlib.
        let model = unsafe { *caps.cast::<Model>() };
        by_model(model, numbers)
    }
    let mut numbers: Vec<Model> = Vec::new();
    let data = (&raw mut numbers).cast::<c_void>();
    // SAFETY: the callbacks take what Hamlib gives them, and `data` outlives the call.
    unsafe {
        match api.list_foreach_model {
            Some(each) => each(by_model, data),
            None => (api.list_foreach)(by_caps, data),
        };
    }
    numbers
}

/// What WSJT-X's settings need to know of a model (`TransceiverFactory::Capabilities`).
fn capabilities(api: &Api, model: Model) -> RigModel {
    let cptr = |what| {
        // SAFETY: Hamlib returns a static text, or null for a model it does not know.
        text(unsafe { (api.get_caps_cptr)(model, what) })
    };
    let int = |what| {
        // SAFETY: a plain call.
        unsafe { (api.get_caps_int)(model, what) }
    };
    let port = match int(CAPS_PORT_TYPE) {
        PORT_SERIAL => CatPort::Serial,
        PORT_NETWORK => CatPort::Network,
        PORT_USB => CatPort::Usb,
        _ => CatPort::None,
    };
    let ptt = int(CAPS_PTT_TYPE);
    RigModel {
        model,
        name: format!("{} {}", cptr(CAPS_MFG_NAME), cptr(CAPS_MODEL_NAME))
            .trim()
            .to_string(),
        port,
        cat_ptt: model != DUMMY && (ptt == PTT_RIG || ptt == PTT_RIG_MICDATA),
        mic_data: ptt == PTT_RIG_MICDATA,
    }
}

/// The library at `path`. On Windows the DLLs a library given by its full path needs are looked
/// for in its own folder first: WSJT-X keeps Hamlib's beside it, not where the system looks.
fn open(path: &Path) -> Result<libloading::Library, libloading::Error> {
    #[cfg(windows)]
    if path.is_absolute() {
        use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library};
        // SAFETY: as below.
        return unsafe { Library::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH) }
            .map(Into::into);
    }
    // SAFETY: Hamlib's initialisers do nothing but register its backends.
    unsafe { libloading::Library::new(path) }
}

/// Why the library at `path` did not load, with its name: Windows' message names neither the
/// file nor the reason, which is the error's source.
fn failure(path: &Path, e: &libloading::Error) -> String {
    use std::error::Error;
    let mut text = e.to_string();
    if let Some(reason) = e.source() {
        text = format!("{text}: {reason}");
    }
    let name = path.display().to_string();
    if text.contains(&name) {
        text
    } else {
        format!("{name}: {text}")
    }
}

/// The library looked for first when none is given.
pub fn default_library() -> String {
    default_names()[0].display().to_string()
}

/// Where the system keeps the library, in the order it is tried.
fn default_names() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    let names = [
        "libhamlib.4.dylib",
        "/opt/homebrew/lib/libhamlib.4.dylib",
        "/usr/local/lib/libhamlib.4.dylib",
        "/opt/local/lib/libhamlib.4.dylib",
        "/Applications/wsjtx.app/Contents/Frameworks/libhamlib.4.dylib",
    ];
    #[cfg(windows)]
    let names = ["libhamlib-4.dll", r"C:\WSJT\wsjtx\bin\libhamlib-4.dll"];
    #[cfg(all(unix, not(target_os = "macos")))]
    let names = ["libhamlib.so.4", "libhamlib.so"];
    names.iter().map(PathBuf::from).collect()
}

/// A C text Hamlib owns, as Rust's; empty for none.
fn text(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: Hamlib's texts end in a nul.
    unsafe { CStr::from_ptr(p) }
        .to_string_lossy()
        .trim()
        .to_string()
}

/// Hamlib's "soft" errors (`RIG_IS_SOFT_ERRCODE`): the transceiver did not do what it was told,
/// but trying again or opening it anew would change nothing, so the connection stays.
fn soft(code: c_int) -> bool {
    matches!(
        code.abs(),
        1 | 4 | 9 | 10 | 11 | 12 | 16 | 17 | 18 | 19 | 20
    )
}

/// What WSJT-X tells Hamlib before it opens the port (`HamlibTransceiver::HamlibTransceiver`), in
/// Hamlib's configuration names, for `model` as the library described it when it was loaded.
/// Hamlib's "Dummy" is reached by nothing, and takes the PTT settings only.
pub fn conf(rig: &Rig, model: &RigModel) -> Vec<(&'static str, String)> {
    let port = model.port;
    let dummy = model.model == DUMMY;
    let mut conf: Vec<(&'static str, String)> = Vec::new();
    let mut put = |name, value: &str| conf.push((name, value.to_string()));
    let s = &rig.serial;
    if !dummy {
        let path = match port {
            CatPort::Serial => rig.serial_port.trim(),
            CatPort::Network => rig.network_port.trim(),
            CatPort::Usb => rig.usb_port.trim(),
            CatPort::None => "",
        };
        if !path.is_empty() {
            put("rig_pathname", path);
        }
        if port == CatPort::Serial {
            put("serial_speed", &s.baud.to_string());
            match s.data_bits {
                DataBits::Default => {}
                DataBits::Seven => put("data_bits", "7"),
                DataBits::Eight => put("data_bits", "8"),
            }
            match s.stop_bits {
                StopBits::Default => {}
                StopBits::One => put("stop_bits", "1"),
                StopBits::Two => put("stop_bits", "2"),
            }
            match s.handshake {
                Handshake::Default => {}
                Handshake::None => put("serial_handshake", "None"),
                Handshake::XonXoff => put("serial_handshake", "XONXOFF"),
                Handshake::Hardware => put("serial_handshake", "Hardware"),
            }
            match s.dtr {
                ControlLine::Unset => {}
                ControlLine::High => put("dtr_state", "ON"),
                ControlLine::Low => put("dtr_state", "OFF"),
            }
            // With hardware handshake RTS is the port's own.
            if s.handshake != Handshake::Hardware {
                match s.rts {
                    ControlLine::Unset => {}
                    ControlLine::High => put("rts_state", "ON"),
                    ControlLine::Low => put("rts_state", "OFF"),
                }
            }
        }
    }
    match rig.ptt {
        PttMethod::Vox => put("ptt_type", "None"),
        // The model's own way, which WSJT-X leaves as it is. It is named here: Hamlib keeps the
        // way an earlier opening was told in the model itself (`known_models`).
        PttMethod::Cat if model.mic_data => put("ptt_type", "RIGMICDATA"),
        PttMethod::Cat if model.cat_ptt => put("ptt_type", "RIG"),
        PttMethod::Cat => {}
        PttMethod::Dtr | PttMethod::Rts => {
            // The CAT port's own lines need no second opening of it.
            let ptt_port = rig.ptt_port.trim();
            if !ptt_port.is_empty()
                && ptt_port != "None"
                && (dummy || port != CatPort::Serial || ptt_port != rig.serial_port.trim())
            {
                #[cfg(windows)]
                put("ptt_pathname", &format!(r"\\.\{ptt_port}"));
                #[cfg(not(windows))]
                put("ptt_pathname", ptt_port);
            }
            put(
                "ptt_type",
                if rig.ptt == PttMethod::Dtr {
                    "DTR"
                } else {
                    "RTS"
                },
            );
            put("ptt_share", "1");
        }
    }
    // WSJT-X's: Icom's split commands glitch less.
    put("no_xchg", "1");
    conf
}

/// A transceiver opened through Hamlib.
pub struct HamlibRig {
    hamlib: Arc<Hamlib>,
    handle: Handle,
    opened: bool,
    /// What PTT on is: none with VOX, which Hamlib is told is no PTT at all.
    ptt_on: Option<c_int>,
    /// The VFO split transmits on, as WSJT-X picks it (`get_vfos`): B, or Sub on a transceiver
    /// with Main and Sub.
    tx_vfo: Vfo,
}

// SAFETY: one thread at a time uses the handle, the transceiver's own; Hamlib keeps no thread
// of its own to it.
unsafe impl Send for HamlibRig {}

impl HamlibRig {
    /// The transceiver of `settings` opened: its model with [`RigKind::Hamlib`]; Hamlib's own
    /// "Hamlib NET rigctl" for `rigctld`, to key DTR or RTS; Hamlib's "Dummy" with no CAT, or
    /// with OmniRig's rigs, for PTT on DTR or RTS of a port of its own.
    pub fn open(hamlib: Arc<Hamlib>, settings: &Rig) -> io::Result<HamlibRig> {
        let mut settings = settings.clone();
        let model = match settings.kind {
            RigKind::Hamlib => settings.model,
            RigKind::Rigctld => {
                settings.network_port = format!("{}:{}", settings.host, settings.port);
                NET_RIGCTL
            }
            RigKind::None | RigKind::OmniRig1 | RigKind::OmniRig2 => DUMMY,
        };
        let settings = &settings;
        let caps = hamlib.model(model);
        // SAFETY: a plain call; a model Hamlib does not know gives null.
        let handle = unsafe { (hamlib.api.init)(model) };
        if handle.is_null() {
            return Err(io::Error::other(format!(
                "Hamlib initialisation error: no model {model}"
            )));
        }
        let ptt_on = match settings.ptt {
            PttMethod::Vox => None,
            PttMethod::Cat if caps.mic_data && settings.audio_source == AudioSource::Rear => {
                Some(PTT_ON_DATA)
            }
            PttMethod::Cat | PttMethod::Dtr | PttMethod::Rts => Some(PTT_ON),
        };
        let mut rig = HamlibRig {
            hamlib,
            handle,
            opened: false,
            ptt_on,
            tx_vfo: VFO_B,
        };
        for (name, value) in conf(settings, &caps) {
            rig.set_conf(name, &value)?;
        }
        // SAFETY: the handle is the one `rig_init` gave.
        let opened = unsafe { (rig.hamlib.api.open)(rig.handle) };
        rig.check(opened, "opening connection to rig")?;
        rig.opened = true;
        rig.tx_vfo = rig.second_vfo();
        Ok(rig)
    }

    fn set_conf(&mut self, name: &str, value: &str) -> io::Result<()> {
        let c_name = CString::new(name)?;
        let c_value = CString::new(value)?;
        // SAFETY: the handle is the one `rig_init` gave; the texts end in a nul.
        let token = unsafe { (self.hamlib.api.token_lookup)(self.handle, c_name.as_ptr()) };
        // Only what the model has, as WSJT-X sets it.
        if token == CONF_END {
            return Ok(());
        }
        // SAFETY: as above.
        let code = unsafe { (self.hamlib.api.set_conf)(self.handle, token, c_value.as_ptr()) };
        self.check(code, &format!("setting {name}"))
    }

    /// B, or Sub on a transceiver with Main and Sub and no B.
    fn second_vfo(&self) -> Vfo {
        let Some(list) = self.hamlib.api.get_vfo_list else {
            return VFO_B;
        };
        let mut buf: [c_char; 256] = [0; 256];
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_possible_wrap,
            reason = "the buffer is 256 bytes"
        )]
        // SAFETY: the buffer's length is passed with it.
        let code = unsafe { list(self.handle, buf.as_mut_ptr(), buf.len() as c_int) };
        let vfos = text(buf.as_ptr());
        let has = |name: &str| vfos.split_whitespace().any(|v| v == name);
        if code == 0 && !has("VFOB") && has("Sub") {
            VFO_SUB
        } else {
            VFO_B
        }
    }

    /// The VFO the transceiver receives on while split.
    fn rx_vfo(&self) -> Vfo {
        if self.tx_vfo == VFO_SUB {
            VFO_MAIN
        } else {
            VFO_A
        }
    }

    /// WSJT-X's "Hamlib error: … while …". A soft error is a refusal: the connection stays.
    fn check(&self, code: c_int, doing: &str) -> io::Result<()> {
        if code >= 0 {
            return Ok(());
        }
        let text = format!("Hamlib error: {} while {doing}", self.hamlib.error(code));
        Err(io::Error::other(if soft(code) {
            Box::new(Refused(text)) as Box<dyn std::error::Error + Send + Sync>
        } else {
            text.into()
        }))
    }

    fn mode(&self, mode: &str) -> io::Result<RMode> {
        let c_mode = CString::new(mode)?;
        // SAFETY: the text ends in a nul.
        match unsafe { (self.hamlib.api.parse_mode)(c_mode.as_ptr()) } {
            0 => Err(io::Error::other(Refused(format!("Hamlib: no mode {mode}")))),
            m => Ok(m),
        }
    }
}

impl RigController for HamlibRig {
    fn frequency(&mut self) -> io::Result<u64> {
        let mut hz: Freq = 0.0;
        // SAFETY: the handle is open; `hz` outlives the call.
        let code = unsafe { (self.hamlib.api.get_freq)(self.handle, VFO_CURR, &raw mut hz) };
        self.check(code, "getting current VFO frequency")?;
        fts_core::adif::whole_hz(hz).ok_or_else(|| {
            io::Error::other(Refused(format!(
                "Hamlib error: {hz} Hz is no frequency while getting current VFO frequency"
            )))
        })
    }

    fn set_frequency(&mut self, hz: u64) -> io::Result<()> {
        // SAFETY: the handle is open.
        let code = unsafe { (self.hamlib.api.set_freq)(self.handle, VFO_CURR, hz as Freq) };
        self.check(code, "setting frequency")
    }

    fn set_mode(&mut self, mode: &str) -> io::Result<()> {
        let mode = self.mode(mode)?;
        // SAFETY: the handle is open.
        let code =
            unsafe { (self.hamlib.api.set_mode)(self.handle, VFO_CURR, mode, PASSBAND_NOCHANGE) };
        self.check(code, "setting current VFO mode")
    }

    fn ptt(&mut self, on: bool) -> io::Result<()> {
        let Some(ptt_on) = self.ptt_on else {
            return Ok(());
        };
        let (ptt, doing) = if on {
            (ptt_on, "setting PTT on")
        } else {
            (PTT_OFF, "setting PTT off")
        };
        // SAFETY: the handle is open.
        let code = unsafe { (self.hamlib.api.set_ptt)(self.handle, VFO_CURR, ptt) };
        self.check(code, doing)
    }

    fn set_split(&mut self, tx: Option<u64>, mode: Option<&str>) -> io::Result<()> {
        let api = &self.hamlib.api;
        // The second VFO first and split last, as WSJT-X: some transceivers leave split when a
        // VFO changes (`do_tx_frequency`).
        if let Some(hz) = tx {
            // SAFETY: the handle is open.
            let code = unsafe { (api.set_split_freq)(self.handle, VFO_CURR, hz as Freq) };
            self.check(code, "setting split TX frequency")?;
            if let Some(mode) = mode {
                let mode = self.mode(mode)?;
                // SAFETY: as above.
                let code =
                    unsafe { (api.set_split_mode)(self.handle, VFO_CURR, mode, PASSBAND_NOCHANGE) };
                self.check(code, "setting split TX mode")?;
            }
            // SAFETY: as above.
            let code = unsafe { (api.set_split_vfo)(self.handle, VFO_CURR, SPLIT_ON, self.tx_vfo) };
            self.check(code, "setting split mode")
        } else {
            // SAFETY: as above.
            let code =
                unsafe { (api.set_split_vfo)(self.handle, VFO_CURR, SPLIT_OFF, self.rx_vfo()) };
            self.check(code, "setting/unsetting split mode")
        }
    }

    /// `RIG_ENAVAIL` for a level the model does not read (`rig_get_level`). Whatever went wrong,
    /// the meter is refused: it is not worth the connection.
    fn meter(&mut self, kind: MeterKind) -> io::Result<f32> {
        let mut value = Value { _words: [0; 2] };
        // SAFETY: the handle is open; `value` outlives the call.
        let code = unsafe {
            (self.hamlib.api.get_level)(self.handle, VFO_CURR, level(kind), &raw mut value)
        };
        if code < 0 {
            let error = self.hamlib.error(code);
            return Err(io::Error::other(Refused(format!(
                "Hamlib error: {error} while getting {}",
                kind.hamlib()
            ))));
        }
        // SAFETY: the level is a float one, which Hamlib wrote.
        Ok(unsafe { value.f })
    }
}

impl Drop for HamlibRig {
    fn drop(&mut self) {
        // SAFETY: the handle is the one `rig_init` gave, closed only if it was opened.
        unsafe {
            if self.opened {
                (self.hamlib.api.close)(self.handle);
            }
            (self.hamlib.api.cleanup)(self.handle);
        }
    }
}

/// The serial ports there are, for WSJT-X's "Port:" lists.
pub fn serial_ports() -> Vec<String> {
    let mut ports = ports();
    ports.sort();
    ports.dedup();
    ports
}

/// Linux: the terminals with a device behind them, but the legacy `ttyS` ports the kernel makes
/// whether or not there is a port (a platform device).
#[cfg(target_os = "linux")]
fn ports() -> Vec<String> {
    let Ok(entries) = std::fs::read_dir("/sys/class/tty") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let device = e.path().join("device");
            let subsystem = std::fs::read_link(device.join("subsystem")).ok()?;
            let platform = subsystem.file_name().is_some_and(|s| s == "platform");
            let legacy = name.starts_with("ttyS");
            (!(legacy && platform)).then(|| format!("/dev/{name}"))
        })
        .collect()
}

/// macOS: the call-out devices.
#[cfg(target_os = "macos")]
fn ports() -> Vec<String> {
    let Ok(entries) = std::fs::read_dir("/dev") else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with("cu."))
        .map(|n| format!("/dev/{n}"))
        .collect()
}

/// Other Unix: the serial devices by their usual names.
#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
fn ports() -> Vec<String> {
    let Ok(entries) = std::fs::read_dir("/dev") else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with("cua") || n.starts_with("ttyU"))
        .map(|n| format!("/dev/{n}"))
        .collect()
}

/// Windows: the ports the system has named, `HKLM\HARDWARE\DEVICEMAP\SERIALCOMM`.
#[cfg(windows)]
fn ports() -> Vec<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let Ok(out) = std::process::Command::new("reg")
        .args(["query", r"HKLM\HARDWARE\DEVICEMAP\SERIALCOMM"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| l.contains("REG_SZ"))
        .filter_map(|l| l.split_whitespace().last().map(String::from))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::settings::SerialParams;

    /// The library for the tests: `FTS_HAMLIB`, or the system's. Where there is none the tests
    /// that need it pass by, unless `FTS_HAMLIB_REQUIRED` says CI has installed it.
    pub(crate) fn hamlib() -> Option<Arc<Hamlib>> {
        let path = std::env::var("FTS_HAMLIB").unwrap_or_default();
        match Hamlib::load(&path) {
            Ok(h) => Some(h),
            Err(e) if std::env::var_os("FTS_HAMLIB_REQUIRED").is_some() => panic!("{e}"),
            Err(e) => {
                eprintln!("{e}: skipped");
                None
            }
        }
    }

    fn serial_rig() -> Rig {
        Rig {
            kind: RigKind::Hamlib,
            model: 2014,
            serial_port: "/dev/ttyUSB0".into(),
            network_port: "localhost:12345".into(),
            serial: SerialParams {
                baud: 38400,
                data_bits: DataBits::Eight,
                stop_bits: StopBits::Two,
                handshake: Handshake::Hardware,
                dtr: ControlLine::High,
                rts: ControlLine::Low,
            },
            ptt: PttMethod::Cat,
            ..Rig::default()
        }
    }

    /// Model 2014 as the library would describe it, reached through `port`. How it keys PTT is
    /// the PTT test's.
    fn reached(port: CatPort) -> RigModel {
        RigModel {
            model: 2014,
            name: String::new(),
            port,
            cat_ptt: false,
            mic_data: false,
        }
    }

    fn names(conf: &[(&'static str, String)]) -> Vec<String> {
        conf.iter().map(|(n, v)| format!("{n}={v}")).collect()
    }

    /// The port as WSJT-X sets it up: the serial parameters it was given, RTS left to hardware
    /// handshake, and the network or USB port as the model is reached.
    #[test]
    fn the_port_is_set_up_as_wsjtx_sets_it_up() {
        assert_eq!(
            names(&conf(&serial_rig(), &reached(CatPort::Serial))),
            [
                "rig_pathname=/dev/ttyUSB0",
                "serial_speed=38400",
                "data_bits=8",
                "stop_bits=2",
                "serial_handshake=Hardware",
                "dtr_state=ON",
                "no_xchg=1"
            ]
        );
        let defaults = Rig {
            serial_port: "COM3".into(),
            ptt: PttMethod::Cat,
            ..Rig::default()
        };
        assert_eq!(
            names(&conf(&defaults, &reached(CatPort::Serial))),
            ["rig_pathname=COM3", "serial_speed=4800", "no_xchg=1"]
        );
        let low = Rig {
            serial: SerialParams {
                rts: ControlLine::Low,
                ..SerialParams::default()
            },
            ..defaults
        };
        assert!(names(&conf(&low, &reached(CatPort::Serial))).contains(&"rts_state=OFF".into()));
        assert_eq!(
            names(&conf(&serial_rig(), &reached(CatPort::Network))),
            ["rig_pathname=localhost:12345", "no_xchg=1"]
        );
        assert_eq!(
            names(&conf(&serial_rig(), &reached(CatPort::Usb))),
            ["no_xchg=1"],
            "no USB device given: Hamlib's own"
        );
    }

    /// VOX is no PTT to Hamlib; DTR and RTS key a port of their own, or the CAT port's lines.
    #[test]
    fn ptt_is_set_up_as_wsjtx_sets_it_up() {
        let ptt = |method, port: &str| {
            let rig = Rig {
                ptt: method,
                ptt_port: port.into(),
                ..serial_rig()
            };
            let conf = names(&conf(&rig, &reached(CatPort::Serial)));
            conf.into_iter()
                .filter(|c| c.starts_with("ptt_"))
                .collect::<Vec<_>>()
        };
        assert_eq!(ptt(PttMethod::Vox, ""), ["ptt_type=None"]);
        assert!(
            ptt(PttMethod::Cat, "/dev/ttyUSB1").is_empty(),
            "a model with no CAT PTT"
        );
        // CAT is named as the library described the model when it was loaded.
        let keyed = |model: RigModel| {
            names(&conf(&serial_rig(), &model))
                .into_iter()
                .filter(|c| c.starts_with("ptt_"))
                .collect::<Vec<_>>()
        };
        let cat = RigModel {
            cat_ptt: true,
            ..reached(CatPort::Serial)
        };
        assert_eq!(keyed(cat.clone()), ["ptt_type=RIG"]);
        assert_eq!(
            keyed(RigModel {
                mic_data: true,
                ..cat
            }),
            ["ptt_type=RIGMICDATA"]
        );
        #[cfg(not(windows))]
        assert_eq!(
            ptt(PttMethod::Rts, "/dev/ttyUSB1"),
            ["ptt_pathname=/dev/ttyUSB1", "ptt_type=RTS", "ptt_share=1"]
        );
        assert_eq!(
            ptt(PttMethod::Dtr, "/dev/ttyUSB0"),
            ["ptt_type=DTR", "ptt_share=1"],
            "the CAT port's own DTR"
        );
        assert_eq!(ptt(PttMethod::Dtr, "None"), ["ptt_type=DTR", "ptt_share=1"]);
        // "None" keys on a port of its own through the "Dummy", which has no CAT port.
        let dummy = Rig {
            kind: RigKind::None,
            ptt: PttMethod::Rts,
            ptt_port: "/dev/ttyUSB0".into(),
            ..serial_rig()
        };
        // Windows' device namespace, as WSJT-X names a PTT port there.
        let prefix = if cfg!(windows) { r"\\.\" } else { "" };
        let pathname = format!("ptt_pathname={prefix}/dev/ttyUSB0");
        assert_eq!(
            names(&conf(
                &dummy,
                &RigModel {
                    model: DUMMY,
                    ..reached(CatPort::None)
                }
            )),
            [
                pathname.as_str(),
                "ptt_type=RTS",
                "ptt_share=1",
                "no_xchg=1"
            ]
        );
    }

    #[test]
    fn soft_errors_keep_the_connection() {
        // RIG_ENAVAIL, RIG_ERJCTED: refused; RIG_EIO, RIG_ETIMEOUT: the port is gone.
        assert!(soft(-11) && soft(-9));
        assert!(!soft(-6) && !soft(-5));
    }

    /// Hamlib's "Dummy" through the library: the frequency it is told, PTT, split on the
    /// second VFO and off again, a refusal that keeps it open.
    #[test]
    fn the_dummy_is_driven_through_the_library() {
        let Some(hamlib) = hamlib() else { return };
        assert!(hamlib.version().contains("Hamlib"), "{}", hamlib.version());
        let models = hamlib.models();
        assert!(models.len() > 100, "{}", models.len());
        assert!(
            !models
                .iter()
                .any(|m| [DUMMY, NET_RIGCTL, DUMMY_NOVFO].contains(&m.model))
        );
        let dummy = hamlib.model(DUMMY);
        assert_eq!(dummy.port, CatPort::None);
        assert!(!dummy.cat_ptt, "WSJT-X's None keys no PTT by CAT");
        let settings = Rig {
            kind: RigKind::Hamlib,
            model: DUMMY,
            ptt: PttMethod::Cat,
            ..Rig::default()
        };
        let mut rig = HamlibRig::open(hamlib.clone(), &settings).unwrap();
        rig.set_frequency(14_074_000).unwrap();
        assert_eq!(rig.frequency().unwrap(), 14_074_000);
        rig.set_mode("PKTUSB").unwrap();
        rig.ptt(true).unwrap();
        rig.ptt(false).unwrap();
        rig.set_split(Some(14_076_000), Some("PKTUSB")).unwrap();
        rig.set_split(None, None).unwrap();
        assert_eq!(rig.frequency().unwrap(), 14_074_000, "the receiving VFO");
        let e = rig.set_mode("NOPE").unwrap_err();
        assert!(crate::rig::refused(&e), "{e}");
        assert_eq!(rig.frequency().unwrap(), 14_074_000);
        // The "Dummy" reads every level, its output power a share of its full one.
        let power = rig.meter(MeterKind::Power).unwrap();
        assert!((0.0..=1.0).contains(&power), "{power}");
        assert!(rig.meter(MeterKind::Swr).unwrap().is_finite());
        assert!(rig.meter(MeterKind::Alc).unwrap().is_finite());
        let none = Rig {
            kind: RigKind::Hamlib,
            model: 999_999,
            ..Rig::default()
        };
        let e = HamlibRig::open(hamlib, &none).err().unwrap();
        assert!(e.to_string().contains("999999"), "{e}");
    }

    /// What a model can do is known as soon as the library is loaded, before the list of
    /// transceivers is asked for: the transceiver of the saved settings is opened at the start,
    /// on the port its model is reached by. The library loaded again is the one loaded, with
    /// its backends as they were.
    #[test]
    fn a_model_is_known_before_the_list_is_asked_for() {
        let Some(first) = hamlib() else { return };
        let again = Hamlib::load(&first.path().display().to_string()).unwrap();
        assert_eq!(
            again.model(2028).port,
            CatPort::Serial,
            "the TS-480's CAT port"
        );
        assert!(Arc::ptr_eq(&first.models, &again.models));
    }

    /// Hamlib keeps what `ptt_type` was set to in the model itself: a transceiver opened once
    /// with VOX left its model with no CAT PTT, and the settings with no "CAT" to choose.
    #[test]
    fn a_transceiver_opened_with_vox_keeps_its_models_cat_ptt() {
        let Some(hamlib) = hamlib() else { return };
        let vox = Rig {
            kind: RigKind::Hamlib,
            model: 2028,
            serial_port: "/nowhere/ttyFTS".into(),
            ptt: PttMethod::Vox,
            ..Rig::default()
        };
        // There is no such port: Hamlib is told the settings, and the opening fails.
        assert!(HamlibRig::open(hamlib.clone(), &vox).is_err());
        let ts480 = |h: &Hamlib| h.models().into_iter().find(|m| m.model == 2028).unwrap();
        assert!(ts480(&hamlib).cat_ptt, "{:?}", ts480(&hamlib));
        assert!(hamlib.model(2028).cat_ptt);
        let again = Hamlib::load(&hamlib.path().display().to_string()).unwrap();
        assert!(ts480(&again).cat_ptt, "{:?}", ts480(&again));
    }

    #[test]
    fn a_library_that_is_not_there_says_so() {
        let e = Hamlib::load("/nowhere/libhamlib.so.4").err().unwrap();
        assert!(e.starts_with("Hamlib: "), "{e}");
        assert!(e.contains("/nowhere/libhamlib.so.4"), "{e}");
    }
}
