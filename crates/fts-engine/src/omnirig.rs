// SPDX-License-Identifier: GPL-3.0-only
//! OmniRig's rigs, WSJT-X's "OmniRig Rig 1" and "OmniRig Rig 2", on Windows: the transceiver as
//! OmniRig keeps it, through its COM object `OmniRig.OmniRigX`, asked what WSJT-X asks it
//! (`Transceiver/OmniRigTransceiver.cpp`). The members and their numbers are OmniRig's type
//! library (`OmniRig.ridl`).
//!
//! OmniRig polls the transceiver itself, and the program reads what OmniRig read last, at the
//! poll interval. WSJT-X listens to OmniRig's events instead and has no poll interval for it.
//!
//! What OmniRig is asked lives here, over [`Automation`], so that tests try it without Windows;
//! the COM calls are in `com`, on Windows only.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::io;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::hamlib::{Hamlib, HamlibRig};
use crate::rig::{Refused, RigController};
use crate::settings::{PttMethod, Rig};

/// A member of an OmniRig object: its name, for what is told, and its number (DISPID).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Member(pub(crate) &'static str, pub(crate) i32);

// `IOmniRigX`.
const RIG_1: Member = Member("Rig1", 3);
const RIG_2: Member = Member("Rig2", 4);
// `IRigX`.
const WRITEABLE_PARAMS: Member = Member("WriteableParams", 3);
const STATUS: Member = Member("Status", 6);
const STATUS_STR: Member = Member("StatusStr", 7);
const FREQ: Member = Member("Freq", 8);
const FREQ_A: Member = Member("FreqA", 9);
const FREQ_B: Member = Member("FreqB", 10);
const VFO: Member = Member("Vfo", 13);
const TX: Member = Member("Tx", 17);
const MODE: Member = Member("Mode", 18);
const SET_SIMPLEX_MODE: Member = Member("SetSimplexMode", 20);
const SET_SPLIT_MODE: Member = Member("SetSplitMode", 21);
const GET_RX_FREQUENCY: Member = Member("GetRxFrequency", 24);
const PORT_BITS: Member = Member("PortBits", 26);
// `IPortBits`.
const RTS: Member = Member("Rts", 2);
const DTR: Member = Member("Dtr", 3);

/// OmniRig's `RigParamX`: the bits of what a transceiver can set, and the values of its VFO, PTT
/// and mode.
mod pm {
    pub(super) const UNKNOWN: i32 = 0x1;
    pub(super) const FREQ: i32 = 0x2;
    pub(super) const FREQ_A: i32 = 0x4;
    pub(super) const FREQ_B: i32 = 0x8;
    pub(super) const VFO_BA: i32 = 0x200;
    pub(super) const VFO_BB: i32 = 0x400;
    pub(super) const VFO_A: i32 = 0x800;
    pub(super) const VFO_B: i32 = 0x1000;
    pub(super) const VFO_EQUAL: i32 = 0x2000;
    pub(super) const VFO_SWAP: i32 = 0x4000;
    pub(super) const RX: i32 = 0x20_0000;
    pub(super) const TX: i32 = 0x40_0000;
    pub(super) const SSB_U: i32 = 0x200_0000;
    pub(super) const DIG_U: i32 = 0x800_0000;
}

/// OmniRig's `RigStatusX` for a transceiver that answers: `ST_ONLINE`.
const ONLINE: i32 = 4;

/// How long OmniRig may say the transceiver is gone before the connection goes: OmniRig says so
/// and finds it again on its own, and WSJT-X gives it 10 s (`offline_timer_`).
const OFFLINE: Duration = Duration::from_secs(10);

/// An OmniRig object as the program calls it: `IDispatch` on Windows, a stand-in in tests.
pub(crate) trait Automation: Send {
    /// A property: a `long`, an enumeration or a `VARIANT_BOOL`, as a number.
    fn get(&mut self, m: Member) -> io::Result<i32>;
    /// A property that is a text.
    fn text(&mut self, m: Member) -> io::Result<String>;
    /// A property that is an object.
    fn object(&mut self, m: Member) -> io::Result<Box<dyn Automation>>;
    fn put(&mut self, m: Member, value: i32) -> io::Result<()>;
    fn put_bool(&mut self, m: Member, value: bool) -> io::Result<()>;
    /// A method with `long` arguments, and its `long` result: 0 for none.
    fn call(&mut self, m: Member, args: &[i32]) -> io::Result<i32>;
}

/// The transceiver OmniRig keeps as its rig 1 or 2.
pub(crate) struct OmniRig {
    /// DTR or RTS of another port, through Hamlib's "Dummy", as WSJT-X keys it there.
    ptt_rig: Option<Box<dyn RigController>>,
    /// OmniRig's `PortBits`, for DTR or RTS of the port OmniRig has open.
    port: Option<Box<dyn Automation>>,
    rig: Box<dyn Automation>,
    ptt: PttMethod,
    writeable: i32,
    offline_since: Option<Instant>,
    /// `OmniRig.OmniRigX`, kept as WSJT-X keeps it, and let go last: COM with it.
    _omni: Box<dyn Automation>,
}

/// OmniRig's rig `n` with PTT keyed as `settings` say, as WSJT-X keys it: OmniRig's `Tx` for
/// CAT; DTR or RTS of the port OmniRig has open while the PTT port is left empty, of another
/// port through Hamlib's "Dummy" (`hamlib`).
pub(crate) fn connect(
    n: u8,
    settings: &Rig,
    hamlib: &Result<Arc<Hamlib>, String>,
) -> Result<OmniRig, String> {
    let serial_ptt = matches!(settings.ptt, PttMethod::Dtr | PttMethod::Rts);
    let ptt_rig = if serial_ptt && !settings.ptt_port.trim().is_empty() {
        let rig = HamlibRig::open(hamlib.clone()?, settings).map_err(|e| e.to_string())?;
        Some(Box::new(rig) as Box<dyn RigController>)
    } else {
        None
    };
    let omni = com::create().map_err(|e| e.to_string())?;
    OmniRig::open(omni, n, settings.ptt, ptt_rig).map_err(|e| e.to_string())
}

impl OmniRig {
    /// Rig `n` of OmniRig's object once it is on line, as WSJT-X starts it (`do_start`).
    fn open(
        mut omni: Box<dyn Automation>,
        n: u8,
        ptt: PttMethod,
        ptt_rig: Option<Box<dyn RigController>>,
    ) -> io::Result<OmniRig> {
        let mut rig = omni.object(if n == 2 { RIG_2 } else { RIG_1 })?;
        // OmniRig's first poll may be under way: WSJT-X gives it 1.5 s.
        for _ in 0..5 {
            if rig.get(STATUS)? == ONLINE {
                break;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        if rig.get(STATUS)? != ONLINE {
            return Err(gone(&mut *rig));
        }
        // The line starts off, so that nothing keys the transmitter by chance.
        let port = match (ptt, &ptt_rig) {
            (PttMethod::Dtr | PttMethod::Rts, None) => {
                let mut port = rig.object(PORT_BITS)?;
                port.put_bool(line(ptt), false)?;
                Some(port)
            }
            _ => None,
        };
        let writeable = rig.get(WRITEABLE_PARAMS)?;
        // VFO A on a transceiver whose VFO is not read but can be set.
        let both = pm::VFO_A | pm::VFO_B;
        if rig.get(VFO)? == pm::UNKNOWN && writeable & both == both {
            rig.put(VFO, pm::VFO_A)?;
        }
        Ok(OmniRig {
            ptt_rig,
            port,
            rig,
            ptt,
            writeable,
            offline_since: None,
            _omni: omni,
        })
    }

    /// The transceiver receives on VFO B: WSJT-X's `reversed_`.
    fn reversed(&mut self) -> io::Result<bool> {
        let vfo = self.rig.get(VFO)?;
        Ok(matches!(vfo, pm::VFO_B | pm::VFO_BA | pm::VFO_BB))
    }

    /// The mode of the second VFO too, as WSJT-X sets it on a transceiver whose VFO is not read:
    /// nothing where OmniRig makes the VFOs equal, mode and all; else over to VFO B and back, or
    /// a swap and back.
    fn second_vfo_mode(&mut self, mode: &str) -> io::Result<()> {
        let w = self.writeable;
        let both = pm::VFO_A | pm::VFO_B;
        let (there, back) = if w & pm::VFO_EQUAL != 0 {
            return Ok(());
        } else if w & both == both {
            (pm::VFO_B, pm::VFO_A)
        } else if w & pm::VFO_SWAP != 0 {
            (pm::VFO_SWAP, pm::VFO_SWAP)
        } else {
            return Ok(());
        };
        self.rig.put(VFO, there)?;
        self.set_mode(mode)?;
        self.rig.put(VFO, back)
    }
}

impl RigController for OmniRig {
    fn frequency(&mut self) -> io::Result<u64> {
        if self.rig.get(STATUS)? == ONLINE {
            self.offline_since = None;
        } else if self
            .offline_since
            .get_or_insert_with(Instant::now)
            .elapsed()
            >= OFFLINE
        {
            return Err(gone(&mut *self.rig));
        }
        let hz = self.rig.call(GET_RX_FREQUENCY, &[])?;
        Ok(u64::try_from(hz).unwrap_or(0))
    }

    /// Where WSJT-X sets it (`do_frequency`): the frequency, else the VFO received on.
    fn set_frequency(&mut self, hz: u64) -> io::Result<()> {
        let hz = long(hz)?;
        let member = if self.writeable & pm::FREQ != 0 {
            FREQ
        } else {
            let (member, bit) = if self.reversed()? {
                (FREQ_B, pm::FREQ_B)
            } else {
                (FREQ_A, pm::FREQ_A)
            };
            if self.writeable & bit == 0 {
                return Err(refused(
                    "OmniRig: don't know how to set rig frequency".into(),
                ));
            }
            member
        };
        self.rig.put(member, hz)
    }

    /// `USB` and `PKTUSB` as WSJT-X maps them (`map_mode`): OmniRig's upper sideband and its
    /// upper sideband data.
    fn set_mode(&mut self, mode: &str) -> io::Result<()> {
        let param = match mode {
            "USB" => pm::SSB_U,
            "PKTUSB" => pm::DIG_U,
            _ => 0,
        };
        if self.writeable & param == 0 {
            return Err(refused(format!("OmniRig: invalid mode {mode}")));
        }
        self.rig.put(MODE, param)
    }

    /// As WSJT-X keys it (`do_ptt`).
    fn ptt(&mut self, on: bool) -> io::Result<()> {
        if let Some(r) = &mut self.ptt_rig {
            return r.ptt(on);
        }
        match (self.ptt, &mut self.port) {
            (PttMethod::Cat, _) => self.rig.put(TX, if on { pm::TX } else { pm::RX }),
            (PttMethod::Dtr | PttMethod::Rts, Some(port)) => port.put_bool(line(self.ptt), on),
            _ => Ok(()),
        }
    }

    /// As WSJT-X sets it (`do_tx_frequency`): OmniRig's `SetSplitMode` with the dial and the Tx
    /// dial, `SetSimplexMode` with the dial. The mode goes first.
    fn set_split(&mut self, tx: Option<u64>, mode: Option<&str>) -> io::Result<()> {
        let rx = self.rig.call(GET_RX_FREQUENCY, &[])?;
        let Some(tx) = tx else {
            return self.rig.call(SET_SIMPLEX_MODE, &[rx]).map(|_| ());
        };
        if let Some(mode) = mode {
            self.set_mode(mode)?;
            if self.rig.get(VFO)? == pm::UNKNOWN {
                self.second_vfo_mode(mode)?;
            }
        }
        self.rig.call(SET_SPLIT_MODE, &[rx, long(tx)?]).map(|_| ())
    }
}

/// The line of the port that keys PTT.
fn line(ptt: PttMethod) -> Member {
    if ptt == PttMethod::Dtr { DTR } else { RTS }
}

/// What OmniRig says of a transceiver that is not on line: WSJT-X's "OmniRig: " and its status.
fn gone(rig: &mut dyn Automation) -> io::Error {
    match rig.text(STATUS_STR) {
        Ok(status) => io::Error::other(format!("OmniRig: {status}")),
        Err(e) => e,
    }
}

/// A frequency as OmniRig's `long`.
fn long(hz: u64) -> io::Result<i32> {
    i32::try_from(hz).map_err(|_| refused(format!("OmniRig: {hz} Hz")))
}

fn refused(text: String) -> io::Error {
    io::Error::other(Refused(text))
}

/// On Windows: OmniRig's objects through `IDispatch`.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "COM is reached through Microsoft's bindings, whose functions are unsafe"
)]
mod com {
    use std::io;
    use std::ptr::null_mut;

    use windows::Win32::Foundation::{VARIANT_FALSE, VARIANT_TRUE};
    use windows::Win32::System::Com::{
        CLSCTX_LOCAL_SERVER, CLSIDFromProgID, COINIT_MULTITHREADED, CoCreateInstance,
        CoInitializeEx, CoUninitialize, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET,
        DISPATCH_PROPERTYPUT, DISPPARAMS, IDispatch,
    };
    use windows::Win32::System::Ole::DISPID_PROPERTYPUT;
    use windows::Win32::System::Variant::{
        VAR_CHANGE_FLAGS, VARIANT, VT_BOOL, VT_BSTR, VT_DISPATCH, VT_EMPTY, VT_I4,
        VariantChangeType, VariantClear,
    };
    use windows::core::{GUID, w};

    use super::{Automation, Member};

    /// COM on this thread while it is kept: the multithreaded apartment, which WSJT-X's
    /// transceiver thread joins too.
    struct Apartment;

    impl Apartment {
        fn join() -> io::Result<Apartment> {
            // SAFETY: a plain call, undone by `CoUninitialize` when the apartment is dropped.
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
                .ok()
                .map_err(error)?;
            Ok(Apartment)
        }
    }

    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: this thread's `CoInitializeEx` succeeded.
            unsafe { CoUninitialize() };
        }
    }

    /// An OmniRig object.
    struct Object {
        dispatch: IDispatch,
        /// The apartment, kept by the first object and let go after it.
        _apartment: Option<Apartment>,
    }

    #[expect(
        clippy::non_send_fields_in_send_ty,
        reason = "a COM interface is not `Send` by its type; these are, by their apartment"
    )]
    // SAFETY: the objects live in the multithreaded apartment, whose interfaces any of its threads
    // may call; and they stay on the transceiver's thread, which made them.
    unsafe impl Send for Object {}

    /// `OmniRig.OmniRigX`: COM starts OmniRig if it is not running.
    pub(super) fn create() -> io::Result<Box<dyn Automation>> {
        let apartment = Apartment::join()?;
        // SAFETY: a plain call.
        let class = unsafe { CLSIDFromProgID(w!("OmniRig.OmniRigX")) }
            .map_err(|_| io::Error::other("OmniRig is not installed"))?;
        // SAFETY: as above.
        let dispatch: IDispatch =
            unsafe { CoCreateInstance(&raw const class, None, CLSCTX_LOCAL_SERVER) }
                .map_err(error)?;
        Ok(Box::new(Object {
            dispatch,
            _apartment: Some(apartment),
        }))
    }

    impl Object {
        /// `IDispatch::Invoke` with the arguments in their order, and what comes back.
        fn invoke(
            &self,
            m: Member,
            flags: DISPATCH_FLAGS,
            mut args: Vec<VARIANT>,
        ) -> io::Result<VARIANT> {
            // `IDispatch` takes them last first.
            args.reverse();
            let put = flags == DISPATCH_PROPERTYPUT;
            let mut named = DISPID_PROPERTYPUT;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a call passes an argument or two"
            )]
            let params = DISPPARAMS {
                rgvarg: args.as_mut_ptr(),
                rgdispidNamedArgs: if put { &raw mut named } else { null_mut() },
                cArgs: args.len() as u32,
                cNamedArgs: u32::from(put),
            };
            let mut result = VARIANT::default();
            let no_interface = GUID::zeroed();
            // SAFETY: what the parameters point at lives through the call.
            unsafe {
                self.dispatch.Invoke(
                    m.1,
                    &raw const no_interface,
                    0,
                    flags,
                    &raw const params,
                    Some(&raw mut result),
                    None,
                    None,
                )
            }
            .map_err(|e| io::Error::other(format!("OmniRig: {}: {}", m.0, e.message())))?;
            Ok(result)
        }
    }

    impl Automation for Object {
        fn get(&mut self, m: Member) -> io::Result<i32> {
            let v = self.invoke(m, DISPATCH_PROPERTYGET, Vec::new())?;
            number(v, m)
        }

        fn text(&mut self, m: Member) -> io::Result<String> {
            let mut v = self.invoke(m, DISPATCH_PROPERTYGET, Vec::new())?;
            // SAFETY: the VARIANT is read as its type says.
            let text = unsafe {
                let inner = &v.Anonymous.Anonymous;
                (inner.vt == VT_BSTR).then(|| inner.Anonymous.bstrVal.to_string())
            };
            clear(&mut v);
            text.ok_or_else(|| io::Error::other(format!("OmniRig: {}: no text", m.0)))
        }

        fn object(&mut self, m: Member) -> io::Result<Box<dyn Automation>> {
            let mut v = self.invoke(m, DISPATCH_PROPERTYGET, Vec::new())?;
            // SAFETY: as above; the interface is taken with a reference of its own.
            let dispatch = unsafe {
                let inner = &v.Anonymous.Anonymous;
                if inner.vt == VT_DISPATCH {
                    (*inner.Anonymous.pdispVal).clone()
                } else {
                    None
                }
            };
            clear(&mut v);
            let dispatch =
                dispatch.ok_or_else(|| io::Error::other(format!("OmniRig: {}: no object", m.0)))?;
            Ok(Box::new(Object {
                dispatch,
                _apartment: None,
            }))
        }

        fn put(&mut self, m: Member, value: i32) -> io::Result<()> {
            let mut v = self.invoke(m, DISPATCH_PROPERTYPUT, vec![long(value)])?;
            clear(&mut v);
            Ok(())
        }

        fn put_bool(&mut self, m: Member, value: bool) -> io::Result<()> {
            let mut v = self.invoke(m, DISPATCH_PROPERTYPUT, vec![boolean(value)])?;
            clear(&mut v);
            Ok(())
        }

        fn call(&mut self, m: Member, args: &[i32]) -> io::Result<i32> {
            let v = self.invoke(m, DISPATCH_METHOD, args.iter().map(|&a| long(a)).collect())?;
            // SAFETY: the type of a VARIANT is always there to read.
            if unsafe { v.Anonymous.Anonymous.vt } == VT_EMPTY {
                return Ok(0);
            }
            number(v, m)
        }
    }

    /// A number, whichever whole type it came as.
    fn number(mut v: VARIANT, m: Member) -> io::Result<i32> {
        let mut n = VARIANT::default();
        // SAFETY: both are VARIANTs; `n` holds a plain number after it.
        let changed =
            unsafe { VariantChangeType(&raw mut n, &raw const v, VAR_CHANGE_FLAGS(0), VT_I4) };
        clear(&mut v);
        changed.map_err(|e| io::Error::other(format!("OmniRig: {}: {}", m.0, e.message())))?;
        // SAFETY: as above.
        Ok(unsafe { n.Anonymous.Anonymous.Anonymous.lVal })
    }

    fn long(value: i32) -> VARIANT {
        let mut v = VARIANT::default();
        // SAFETY: a number written into an empty VARIANT.
        unsafe {
            (*v.Anonymous.Anonymous).vt = VT_I4;
            (*v.Anonymous.Anonymous).Anonymous.lVal = value;
        }
        v
    }

    fn boolean(value: bool) -> VARIANT {
        let mut v = VARIANT::default();
        // SAFETY: as above.
        unsafe {
            (*v.Anonymous.Anonymous).vt = VT_BOOL;
            (*v.Anonymous.Anonymous).Anonymous.boolVal =
                if value { VARIANT_TRUE } else { VARIANT_FALSE };
        }
        v
    }

    fn clear(v: &mut VARIANT) {
        // SAFETY: a VARIANT from `Invoke` or of ours.
        let _ = unsafe { VariantClear(v) };
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "an error as `map_err` hands it over"
    )]
    fn error(e: windows::core::Error) -> io::Error {
        io::Error::other(format!("OmniRig: {}", e.message()))
    }
}

/// Elsewhere: OmniRig is a program for Windows.
#[cfg(not(windows))]
mod com {
    use std::io;

    use super::Automation;

    pub(super) fn create() -> io::Result<Box<dyn Automation>> {
        Err(io::Error::other("OmniRig is there on Windows only"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// OmniRig as a test has it: the answers its objects give, and what they were told.
    struct Omni {
        /// The statuses the rig gives in turn, the last one for good.
        status: Vec<i32>,
        writeable: i32,
        vfo: i32,
        rx: i32,
        log: Vec<String>,
    }

    /// One of its objects: `OmniRigX`, `Rig2`, `PortBits`.
    struct Fake {
        name: &'static str,
        omni: Arc<Mutex<Omni>>,
    }

    impl Automation for Fake {
        fn get(&mut self, m: Member) -> io::Result<i32> {
            let mut o = self.omni.lock().unwrap();
            Ok(match m {
                STATUS if o.status.len() > 1 => o.status.remove(0),
                STATUS => o.status[0],
                WRITEABLE_PARAMS => o.writeable,
                VFO => o.vfo,
                _ => 0,
            })
        }

        fn text(&mut self, m: Member) -> io::Result<String> {
            assert_eq!(m, STATUS_STR);
            Ok("Rig is not responding".into())
        }

        fn object(&mut self, m: Member) -> io::Result<Box<dyn Automation>> {
            self.omni.lock().unwrap().log.push(m.0.into());
            Ok(Box::new(Fake {
                name: m.0,
                omni: self.omni.clone(),
            }))
        }

        fn put(&mut self, m: Member, value: i32) -> io::Result<()> {
            let mut o = self.omni.lock().unwrap();
            o.log.push(format!("{}.{} = {value}", self.name, m.0));
            if m == VFO {
                o.vfo = value;
            }
            Ok(())
        }

        fn put_bool(&mut self, m: Member, value: bool) -> io::Result<()> {
            let mut o = self.omni.lock().unwrap();
            o.log.push(format!("{}.{} = {value}", self.name, m.0));
            Ok(())
        }

        fn call(&mut self, m: Member, args: &[i32]) -> io::Result<i32> {
            let mut o = self.omni.lock().unwrap();
            if m == GET_RX_FREQUENCY {
                return Ok(o.rx);
            }
            o.log.push(format!("{}.{}{args:?}", self.name, m.0));
            Ok(0)
        }
    }

    /// A TS-480 as OmniRig describes it: frequency, both VFOs and modes can be set.
    const TS_480: i32 =
        pm::FREQ_A | pm::FREQ_B | pm::VFO_A | pm::VFO_B | pm::RX | pm::TX | pm::SSB_U | pm::DIG_U;

    fn omni(writeable: i32, vfo: i32) -> Arc<Mutex<Omni>> {
        Arc::new(Mutex::new(Omni {
            status: vec![ONLINE],
            writeable,
            vfo,
            rx: 7_074_000,
            log: Vec::new(),
        }))
    }

    fn open(o: &Arc<Mutex<Omni>>, n: u8, ptt: PttMethod) -> io::Result<OmniRig> {
        let fake = Fake {
            name: "OmniRigX",
            omni: o.clone(),
        };
        OmniRig::open(Box::new(fake), n, ptt, None)
    }

    fn log(o: &Arc<Mutex<Omni>>) -> Vec<String> {
        std::mem::take(&mut o.lock().unwrap().log)
    }

    /// What a member was told: `Rig1.Mode = 33554432`.
    fn told(member: &str, value: impl std::fmt::Display) -> String {
        format!("{member} = {value}")
    }

    /// The rig asked for, once OmniRig has it on line; what OmniRig says when it never has.
    #[test]
    fn the_rig_is_taken_once_on_line() {
        let o = omni(TS_480, pm::VFO_A);
        o.lock().unwrap().status = vec![3, 3, ONLINE];
        let mut rig = open(&o, 2, PttMethod::Cat).unwrap();
        assert_eq!(log(&o), ["Rig2"]);
        assert_eq!(rig.frequency().unwrap(), 7_074_000);
        let o = omni(TS_480, pm::VFO_A);
        o.lock().unwrap().status = vec![3];
        let e = open(&o, 1, PttMethod::Cat).err().unwrap();
        assert_eq!(e.to_string(), "OmniRig: Rig is not responding");
        assert_eq!(log(&o), ["Rig1"]);
    }

    /// OmniRig says the transceiver is gone and finds it again: the connection waits 10 s, as
    /// WSJT-X does, before it goes.
    #[test]
    fn a_transceiver_gone_a_while_keeps_the_connection() {
        let o = omni(TS_480, pm::VFO_A);
        let mut rig = open(&o, 1, PttMethod::Cat).unwrap();
        o.lock().unwrap().status = vec![3];
        assert_eq!(rig.frequency().unwrap(), 7_074_000);
        o.lock().unwrap().status = vec![ONLINE];
        rig.frequency().unwrap();
        assert_eq!(rig.offline_since, None);
        o.lock().unwrap().status = vec![3];
        rig.frequency().unwrap();
        rig.offline_since = Instant::now().checked_sub(OFFLINE);
        let e = rig.frequency().unwrap_err();
        assert_eq!(e.to_string(), "OmniRig: Rig is not responding");
        assert!(!crate::rig::refused(&e));
    }

    /// The frequency where WSJT-X sets it: `Freq` where it can be, else the VFO received on.
    #[test]
    fn the_frequency_goes_where_wsjtx_puts_it() {
        let o = omni(TS_480, pm::VFO_A);
        let mut rig = open(&o, 1, PttMethod::Cat).unwrap();
        log(&o);
        rig.set_frequency(14_074_000).unwrap();
        o.lock().unwrap().vfo = pm::VFO_BB;
        rig.set_frequency(14_075_000).unwrap();
        let want = [
            told("Rig1.FreqA", 14_074_000),
            told("Rig1.FreqB", 14_075_000),
        ];
        assert_eq!(log(&o), want);
        let o = omni(pm::FREQ | pm::FREQ_A, pm::VFO_B);
        let mut rig = open(&o, 1, PttMethod::Cat).unwrap();
        log(&o);
        rig.set_frequency(14_074_000).unwrap();
        assert_eq!(log(&o), [told("Rig1.Freq", 14_074_000)]);
        let o = omni(pm::FREQ_A, pm::VFO_B);
        let mut rig = open(&o, 1, PttMethod::Cat).unwrap();
        let e = rig.set_frequency(14_074_000).unwrap_err();
        assert!(crate::rig::refused(&e), "{e}");
    }

    /// A transceiver whose VFO is not read starts on VFO A, as WSJT-X starts it.
    #[test]
    fn a_vfo_not_read_starts_on_vfo_a() {
        let o = omni(TS_480, pm::UNKNOWN);
        open(&o, 1, PttMethod::Cat).unwrap();
        assert_eq!(log(&o), ["Rig1".to_string(), told("Rig1.Vfo", pm::VFO_A)]);
    }

    /// "USB" and "Data/Pkt" as WSJT-X maps them; what the transceiver cannot do is refused.
    #[test]
    fn modes_are_wsjtxs() {
        let o = omni(TS_480, pm::VFO_A);
        let mut rig = open(&o, 1, PttMethod::Cat).unwrap();
        log(&o);
        rig.set_mode("USB").unwrap();
        rig.set_mode("PKTUSB").unwrap();
        let want = [told("Rig1.Mode", pm::SSB_U), told("Rig1.Mode", pm::DIG_U)];
        assert_eq!(log(&o), want);
        let o = omni(pm::FREQ | pm::SSB_U, pm::VFO_A);
        let mut rig = open(&o, 1, PttMethod::Cat).unwrap();
        let e = rig.set_mode("PKTUSB").unwrap_err();
        assert!(crate::rig::refused(&e), "{e}");
        assert_eq!(e.to_string(), "OmniRig: invalid mode PKTUSB");
    }

    /// CAT PTT is OmniRig's `Tx`; DTR and RTS of OmniRig's port its `PortBits`, off from the
    /// start; VOX keys nothing.
    #[test]
    fn ptt_is_keyed_as_wsjtx_keys_it() {
        let o = omni(TS_480, pm::VFO_A);
        let mut rig = open(&o, 2, PttMethod::Cat).unwrap();
        log(&o);
        rig.ptt(true).unwrap();
        rig.ptt(false).unwrap();
        assert_eq!(log(&o), [told("Rig2.Tx", pm::TX), told("Rig2.Tx", pm::RX)]);
        for (ptt, line) in [
            (PttMethod::Dtr, "PortBits.Dtr"),
            (PttMethod::Rts, "PortBits.Rts"),
        ] {
            let o = omni(TS_480, pm::VFO_A);
            let mut rig = open(&o, 1, ptt).unwrap();
            rig.ptt(true).unwrap();
            rig.ptt(false).unwrap();
            let want = [
                "Rig1".to_string(),
                "PortBits".to_string(),
                told(line, false),
                told(line, true),
                told(line, false),
            ];
            assert_eq!(log(&o), want);
        }
        let o = omni(TS_480, pm::VFO_A);
        let mut rig = open(&o, 1, PttMethod::Vox).unwrap();
        rig.ptt(true).unwrap();
        assert_eq!(log(&o), ["Rig1"]);
    }

    /// DTR or RTS of another port: the transceiver given for it keys PTT, not OmniRig.
    #[test]
    fn a_line_of_another_port_keys_ptt_there() {
        struct Line(Arc<Mutex<Vec<bool>>>);
        impl RigController for Line {
            fn frequency(&mut self) -> io::Result<u64> {
                Ok(0)
            }
            fn set_frequency(&mut self, _: u64) -> io::Result<()> {
                Ok(())
            }
            fn set_mode(&mut self, _: &str) -> io::Result<()> {
                Ok(())
            }
            fn ptt(&mut self, on: bool) -> io::Result<()> {
                self.0.lock().unwrap().push(on);
                Ok(())
            }
            fn set_split(&mut self, _: Option<u64>, _: Option<&str>) -> io::Result<()> {
                Ok(())
            }
        }
        let o = omni(TS_480, pm::VFO_A);
        let keyed = Arc::new(Mutex::new(Vec::new()));
        let fake = Fake {
            name: "OmniRigX",
            omni: o.clone(),
        };
        let line = Box::new(Line(keyed.clone()));
        let mut rig = OmniRig::open(Box::new(fake), 1, PttMethod::Rts, Some(line)).unwrap();
        rig.ptt(true).unwrap();
        rig.ptt(false).unwrap();
        assert_eq!(*keyed.lock().unwrap(), [true, false]);
        assert_eq!(log(&o), ["Rig1"]);
    }

    /// Split as WSJT-X sets it: the mode, then `SetSplitMode` with the dial and the Tx dial;
    /// `SetSimplexMode` with the dial for none. On a transceiver whose VFO is not read, the
    /// second VFO gets the mode too.
    #[test]
    fn split_is_omnirigs() {
        let o = omni(TS_480, pm::VFO_A);
        let mut rig = open(&o, 1, PttMethod::Cat).unwrap();
        log(&o);
        rig.set_split(Some(7_074_500), Some("PKTUSB")).unwrap();
        rig.set_split(None, Some("PKTUSB")).unwrap();
        let want = [
            told("Rig1.Mode", pm::DIG_U),
            "Rig1.SetSplitMode[7074000, 7074500]".to_string(),
            "Rig1.SetSimplexMode[7074000]".to_string(),
        ];
        assert_eq!(log(&o), want);
        let o = omni(TS_480, pm::UNKNOWN);
        let mut rig = open(&o, 1, PttMethod::Cat).unwrap();
        o.lock().unwrap().vfo = pm::UNKNOWN;
        log(&o);
        rig.set_split(Some(7_074_500), Some("USB")).unwrap();
        let want = [
            told("Rig1.Mode", pm::SSB_U),
            told("Rig1.Vfo", pm::VFO_B),
            told("Rig1.Mode", pm::SSB_U),
            told("Rig1.Vfo", pm::VFO_A),
            "Rig1.SetSplitMode[7074000, 7074500]".to_string(),
        ];
        assert_eq!(log(&o), want);
    }
}
