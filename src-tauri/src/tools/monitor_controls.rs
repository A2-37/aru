//! Monitor controls: change external monitor brightness, contrast, volume and input.
//! Called from the UI as `api.tool("monitor-controls", action, args)`. Owner: "Build window and keyboard tools".
//!
//! External screens are driven over DDC/CI (the monitor's own settings, the
//! ones its buttons change); a laptop's built-in screen through WMI, and
//! through PowerShell where that fails. On a Mac, the built-in screen and
//! Apple's own displays go the way the brightness keys do, and other monitors
//! over DDC/CI, on Apple silicon. macOS has no public call for either, so both
//! are looked up by name and left out where they're missing.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;

use super::wk;

pub const BRIGHTNESS: u8 = 0x10;
pub const CONTRAST: u8 = 0x12;
pub const INPUT: u8 = 0x60;
pub const VOLUME: u8 = 0x62;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Level {
    pub value: u32,
    pub max: u32,
}

#[derive(Serialize, Clone, Debug)]
pub struct Screen {
    /// Pass back to "set".
    pub id: String,
    pub name: String,
    pub internal: bool,
    pub brightness: Option<Level>,
    pub contrast: Option<Level>,
    pub volume: Option<Level>,
    /// The current input and the ones the monitor says it has.
    pub input: Option<u32>,
    pub inputs: Vec<u32>,
}

/// VCP codes and their allowed values from a DDC capabilities string, e.g.
/// `(prot(monitor)type(lcd)vcp(10 12 60(0F 11 12) 62)mccs_ver(2.2))`.
pub fn parse_caps(caps: &str) -> Vec<(u8, Vec<u32>)> {
    let lower = caps.to_ascii_lowercase();
    let Some(start) = lower.find("vcp(") else { return Vec::new() };
    let bytes = lower.as_bytes();
    let mut i = start + 4;
    let mut depth = 1;
    let mut out: Vec<(u8, Vec<u32>)> = Vec::new();
    let mut tok = String::new();
    let mut inner: Option<Vec<u32>> = None;
    let flush = |tok: &mut String, inner: &mut Option<Vec<u32>>, out: &mut Vec<(u8, Vec<u32>)>| {
        if tok.is_empty() {
            return;
        }
        if let Ok(v) = u32::from_str_radix(tok, 16) {
            match inner.as_mut() {
                Some(list) => list.push(v),
                None => {
                    if v <= 0xFF {
                        out.push((v as u8, Vec::new()));
                    }
                }
            }
        }
        tok.clear();
    };
    while i < bytes.len() && depth > 0 {
        let c = bytes[i] as char;
        match c {
            '(' => {
                flush(&mut tok, &mut inner, &mut out);
                depth += 1;
                if depth == 2 {
                    inner = Some(Vec::new());
                }
            }
            ')' => {
                flush(&mut tok, &mut inner, &mut out);
                depth -= 1;
                if depth == 1 {
                    if let (Some(list), Some(last)) = (inner.take(), out.last_mut()) {
                        last.1 = list;
                    }
                }
            }
            c if c.is_ascii_hexdigit() => tok.push(c),
            _ => flush(&mut tok, &mut inner, &mut out),
        }
        i += 1;
    }
    out
}

/// What people call an input source value (MCCS 0x60).
pub fn input_name(v: u32) -> String {
    match v & 0xFF {
        0x01 => "VGA".into(),
        0x02 => "VGA 2".into(),
        0x03 => "DVI".into(),
        0x04 => "DVI 2".into(),
        0x0F => "DisplayPort".into(),
        0x10 => "DisplayPort 2".into(),
        0x11 => "HDMI".into(),
        0x12 => "HDMI 2".into(),
        0x13 => "HDMI 3".into(),
        0x1B => "USB-C".into(),
        0x19 | 0x1A => "Thunderbolt".into(),
        x => format!("Input {x:02X}"),
    }
}

static CHANGES: Newest = Newest::new();

/// A dragged slider sends changes faster than some screens take them. For each
/// slider (screen and code) one runs at a time, and of those waiting only the
/// newest is still wanted, so the screen always ends where the slider did.
struct Newest {
    lines: Mutex<BTreeMap<(String, u8), Line>>,
    moved: Condvar,
}

#[derive(Default)]
struct Line {
    newest: u64,
    busy: bool,
}

impl Newest {
    const fn new() -> Self {
        Newest { lines: Mutex::new(BTreeMap::new()), moved: Condvar::new() }
    }

    /// Runs `change` when its turn comes. Ok at once if a newer one takes its
    /// place: that one reports how it went.
    fn run(&self, slider: (String, u8), change: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        self.turn(slider, change).map(|_| ())
    }

    /// As `run`. Gives this change's number if it ran.
    fn turn(&self, slider: (String, u8), change: impl FnOnce() -> Result<(), String>) -> Result<Option<u64>, String> {
        let mut lines = self.lines.lock().unwrap();
        let line = lines.entry(slider.clone()).or_default();
        line.newest += 1;
        let mine = line.newest;
        self.moved.notify_all();
        loop {
            let line = lines.entry(slider.clone()).or_default();
            if line.newest != mine {
                return Ok(None);
            }
            if !line.busy {
                line.busy = true;
                break;
            }
            lines = self.moved.wait(lines).unwrap();
        }
        drop(lines);
        let _turn = Turn(self, slider);
        change().map(|()| Some(mine))
    }

    /// Runs `check` once the slider has rested for `rest` after change `mine`.
    /// Not at all if a newer change comes first.
    fn at_rest(&self, slider: (String, u8), mine: u64, rest: Duration, check: impl FnOnce()) {
        let until = Instant::now() + rest;
        let mut lines = self.lines.lock().unwrap();
        loop {
            let line = lines.entry(slider.clone()).or_default();
            if line.newest != mine {
                return;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                line.busy = true;
                break;
            }
            lines = self.moved.wait_timeout(lines, left).unwrap().0;
        }
        drop(lines);
        let _turn = Turn(self, slider);
        check();
    }
}

/// Lets the next change go, also when this one panicked.
struct Turn<'a>(&'a Newest, (String, u8));

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        if let Some(line) = self.0.lines.lock().unwrap().get_mut(&self.1) {
            line.busy = false;
        }
        self.0.moved.notify_all();
    }
}

/// The sliders' changes come at most this far apart during a drag (150 ms), and then some.
const REST: Duration = Duration::from_millis(400);

/// Asking Windows itself about the built-in screen takes milliseconds.
#[cfg_attr(not(windows), allow(dead_code))]
static DIRECT: Direct = Direct::new(Duration::from_secs(4));

/// Calls into Windows that may never answer. The first one that takes longer
/// than `limit` is left behind on its own thread, and no more are made until
/// Aru restarts: PowerShell does it from then on.
#[cfg_attr(not(windows), allow(dead_code))]
struct Direct {
    limit: Duration,
    given_up: AtomicBool,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Direct {
    const fn new(limit: Duration) -> Self {
        Direct { limit, given_up: AtomicBool::new(false) }
    }

    fn given_up(&self) -> bool {
        self.given_up.load(Ordering::SeqCst)
    }

    fn give_up(&self) {
        self.given_up.store(true, Ordering::SeqCst);
    }

    fn ask<T: Send + 'static>(&self, call: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
        if self.given_up() {
            return Err("Windows didn't do it earlier".into());
        }
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("brightness".into())
            .spawn(move || {
                let _ = tx.send(call());
            })
            .map_err(|e| e.to_string())?;
        rx.recv_timeout(self.limit).unwrap_or_else(|_| {
            self.give_up();
            Err("Windows didn't answer".into())
        })
    }
}

/// Whether the screen is somewhere else than asked. Screens round to the
/// nearest of their own steps, on some laptops more than 10 apart.
#[cfg_attr(not(windows), allow(dead_code))]
fn elsewhere(asked: u32, now: u32) -> bool {
    asked.min(100).abs_diff(now) > 15
}

pub fn call(_app: &AppHandle, action: &str, args: Value) -> Result<Value, String> {
    match action {
        "list" => wk::json(imp::list()?),
        "set" => {
            let id: String = wk::arg(&args, "id")?;
            let code: u8 = wk::arg(&args, "code")?;
            let value: u32 = wk::arg(&args, "value")?;
            if ![BRIGHTNESS, CONTRAST, INPUT, VOLUME].contains(&code) {
                return Err("Aru only changes brightness, contrast, volume and input".into());
            }
            if code == INPUT {
                imp::set(&id, code, value)?;
            } else if id == "internal" {
                let slider = (id.clone(), code);
                if let Some(mine) = CHANGES.turn(slider.clone(), || imp::set(&id, code, value))? {
                    CHANGES.at_rest(slider, mine, REST, || imp::check(value));
                }
            } else {
                CHANGES.run((id.clone(), code), || imp::set(&id, code, value))?;
            }
            Ok(Value::Null)
        }
        _ => Err(super::unknown("monitor-controls", action)),
    }
}

pub fn start(_app: &AppHandle) {}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::system::levels::wmi;
    use windows::core::{w, BOOL, BSTR};
    use windows::Win32::Devices::Display::{
        CapabilitiesRequestAndCapabilitiesReply, DestroyPhysicalMonitors, GetCapabilitiesStringLength, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, GetVCPFeatureAndVCPFeatureReply, SetVCPFeature, PHYSICAL_MONITOR,
    };
    use windows::Win32::Foundation::{E_UNEXPECTED, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::System::Wmi::{WBEM_E_NOT_SUPPORTED, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE};

    /// PowerShell needs half a second, several on a busy old PC.
    const POWERSHELL_LIMIT: Duration = Duration::from_secs(20);

    fn monitors() -> Vec<HMONITOR> {
        unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
            (*(data.0 as *mut Vec<HMONITOR>)).push(m);
            BOOL(1)
        }
        let mut out: Vec<HMONITOR> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut _ as isize));
        }
        out
    }

    /// Run `f` on each physical monitor of each screen, then let them go.
    fn with_physical<T>(mut f: impl FnMut(String, &PHYSICAL_MONITOR) -> Option<T>) -> Vec<T> {
        let mut out = Vec::new();
        for (si, m) in monitors().into_iter().enumerate() {
            let mut n = 0u32;
            if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n) }.is_err() || n == 0 {
                continue;
            }
            let mut phys = vec![PHYSICAL_MONITOR::default(); n as usize];
            if unsafe { GetPhysicalMonitorsFromHMONITOR(m, &mut phys) }.is_err() {
                continue;
            }
            for (pi, p) in phys.iter().enumerate() {
                if let Some(v) = f(format!("{si}:{pi}"), p) {
                    out.push(v);
                }
            }
            unsafe {
                let _ = DestroyPhysicalMonitors(&phys);
            }
        }
        out
    }

    fn get(p: &PHYSICAL_MONITOR, code: u8) -> Option<Level> {
        let (mut cur, mut max) = (0u32, 0u32);
        let ok = unsafe { GetVCPFeatureAndVCPFeatureReply(p.hPhysicalMonitor, code, None, &mut cur, Some(&mut max)) } != 0;
        (ok && max > 0).then_some(Level { value: cur, max })
    }

    fn caps(p: &PHYSICAL_MONITOR) -> Vec<(u8, Vec<u32>)> {
        let mut len = 0u32;
        if unsafe { GetCapabilitiesStringLength(p.hPhysicalMonitor, &mut len) } == 0 || len == 0 || len > 8192 {
            return Vec::new();
        }
        let mut buf = vec![0u8; len as usize];
        if unsafe { CapabilitiesRequestAndCapabilitiesReply(p.hPhysicalMonitor, &mut buf) } == 0 {
            return Vec::new();
        }
        parse_caps(&String::from_utf8_lossy(&buf))
    }

    /// The built-in screen's brightness; None where there is no such screen.
    fn brightness() -> windows::core::Result<Option<u32>> {
        // SAFETY: COM calls on this thread's own objects; every out pointer
        // points at a local that outlives the call.
        unsafe {
            let wmi = wmi::connect()?;
            let query = BSTR::from("SELECT CurrentBrightness FROM WmiMonitorBrightness");
            let list = wmi.ExecQuery(&BSTR::from("WQL"), &query, WBEM_FLAG_RETURN_IMMEDIATELY | WBEM_FLAG_FORWARD_ONLY, None);
            match list.and_then(|l| wmi::next(&l)) {
                Ok(Some(o)) => wmi::number(&o, w!("CurrentBrightness")).and_then(|v| u32::try_from(v).ok()).map(Some).ok_or_else(|| E_UNEXPECTED.into()),
                Ok(None) => Ok(None),
                // What a PC without one answers. PowerShell would hear the same.
                Err(e) if e.code().0 == WBEM_E_NOT_SUPPORTED.0 => Ok(None),
                Err(e) => Err(e),
            }
        }
    }

    fn set_brightness(value: u8) -> windows::core::Result<()> {
        // SAFETY: as in `brightness`.
        unsafe {
            let wmi = wmi::connect()?;
            let class = BSTR::from("WmiMonitorBrightnessMethods");
            let method = BSTR::from("WmiSetBrightness");
            let query = BSTR::from("SELECT * FROM WmiMonitorBrightnessMethods");
            let list = wmi.ExecQuery(&BSTR::from("WQL"), &query, WBEM_FLAG_RETURN_IMMEDIATELY | WBEM_FLAG_FORWARD_ONLY, None)?;
            let screen = wmi::next(&list)?.ok_or(E_UNEXPECTED)?;
            let mut path = VARIANT::default();
            screen.Get(w!("__PATH"), 0, &mut path, None, None)?;

            let mut about = None;
            wmi.GetObject(&class, WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut about), None)?;
            let mut takes = None;
            about.ok_or(E_UNEXPECTED)?.GetMethod(&method, 0, &mut takes, std::ptr::null_mut())?;
            let args = takes.ok_or(E_UNEXPECTED)?.SpawnInstance(0)?;
            args.Put(w!("Timeout"), 0, &VARIANT::from(1i32), 0)?;
            args.Put(w!("Brightness"), 0, &VARIANT::from(value), 0)?;
            // Stuck until now: PowerShell has already done this one.
            if DIRECT.given_up() {
                return Ok(());
            }
            wmi.ExecMethod(&BSTR::try_from(&path)?, &method, WBEM_GENERIC_FLAG_TYPE(0), None, &args, None, None)
        }
    }

    /// Says once in the log that PowerShell does it here.
    fn fell_back(e: &str) {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| crate::life::log(&format!("monitor controls: using PowerShell for the built-in screen ({e})")));
    }

    fn internal() -> Option<Screen> {
        let v = match DIRECT.ask(|| brightness().map_err(|e| e.to_string())) {
            Ok(v) => v?,
            Err(e) => {
                fell_back(&e);
                powershell_brightness()?
            }
        };
        Some(Screen {
            id: "internal".into(),
            name: "Built-in screen".into(),
            internal: true,
            brightness: Some(Level { value: v.min(100), max: 100 }),
            contrast: None,
            volume: None,
            input: None,
            inputs: Vec::new(),
        })
    }

    fn powershell_brightness() -> Option<u32> {
        let out = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction Stop | Select-Object -First 1).CurrentBrightness"])
            .creation_flags_hidden()
            .output()
            .ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse().ok()
    }

    fn powershell_set_brightness(value: u8) -> Result<(), String> {
        let cmd = format!(
            "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction Stop | Select-Object -First 1) | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=1; Brightness={value}}} | Out-Null"
        );
        let mut run = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &cmd])
            .creation_flags_hidden()
            .spawn()
            .map_err(|e| e.to_string())?;
        // What got Aru's own call stuck can get this one stuck too, and the next change waits for it.
        let until = Instant::now() + POWERSHELL_LIMIT;
        let st = loop {
            if let Some(st) = run.try_wait().map_err(|e| e.to_string())? {
                break st;
            }
            if Instant::now() >= until {
                let _ = run.kill();
                let _ = run.wait();
                return Err("Windows didn't change the brightness".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        if st.success() { Ok(()) } else { Err("Windows didn't change the brightness".into()) }
    }

    /// After a drag: where Windows said the change was done but the screen
    /// didn't move, PowerShell does it, now and from then on.
    pub fn check(value: u32) {
        if DIRECT.given_up() {
            return;
        }
        if let Ok(Some(now)) = DIRECT.ask(|| brightness().map_err(|e| e.to_string())) {
            if elsewhere(value, now) {
                DIRECT.give_up();
                fell_back(&format!("asked for {value}, still at {now}"));
                let _ = powershell_set_brightness(value.min(100) as u8);
            }
        }
    }

    trait Hidden {
        fn creation_flags_hidden(&mut self) -> &mut Self;
    }
    impl Hidden for std::process::Command {
        fn creation_flags_hidden(&mut self) -> &mut Self {
            use std::os::windows::process::CommandExt;
            self.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        }
    }

    pub fn list() -> Result<Vec<Screen>, String> {
        let mut out: Vec<Screen> = Vec::new();
        out.extend(internal());
        let mut n = 0;
        out.extend(with_physical(|id, p| {
            n += 1;
            let brightness = get(p, BRIGHTNESS);
            let contrast = get(p, CONTRAST);
            let volume = get(p, VOLUME);
            let input = get(p, INPUT).map(|l| l.value & 0xFF);
            if brightness.is_none() && contrast.is_none() && input.is_none() {
                return None;
            }
            let caps = caps(p);
            let inputs = caps.iter().find(|(c, _)| *c == INPUT).map(|(_, v)| v.clone()).unwrap_or_default();
            let raw = p.szPhysicalMonitorDescription;
            let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
            let desc = String::from_utf16_lossy(&raw[..end]).trim().to_string();
            let name = if desc.is_empty() || desc.contains("Generic") { format!("Monitor {n}") } else { desc };
            Some(Screen { id, name, internal: false, brightness, contrast, volume, input, inputs })
        }));
        if out.is_empty() {
            return Err("No screen here can be changed from Windows. External monitors need DDC/CI switched on in their own menu.".into());
        }
        Ok(out)
    }

    pub fn set(id: &str, code: u8, value: u32) -> Result<(), String> {
        if id == "internal" {
            if code != BRIGHTNESS {
                return Err("The built-in screen only has brightness".into());
            }
            let value = value.min(100) as u8;
            let Err(e) = DIRECT.ask(move || set_brightness(value).map_err(|e| e.to_string())) else { return Ok(()) };
            fell_back(&e);
            return powershell_set_brightness(value);
        }
        let done = with_physical(|pid, p| (pid == id).then(|| unsafe { SetVCPFeature(p.hPhysicalMonitor, code, value) } != 0));
        match done.first() {
            Some(true) => Ok(()),
            Some(false) => Err("The monitor didn't accept that. Check DDC/CI is on in its menu.".into()),
            None => Err("That monitor isn't connected any more".into()),
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use crate::tools::wk::ddc;
    use std::ffi::{c_void, CStr, CString};
    use std::sync::OnceLock;

    type CFTypeRef = *const c_void;
    const UTF8: u32 = 0x0800_0100;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGGetOnlineDisplayList(max: u32, ids: *mut u32, n: *mut u32) -> i32;
        fn CGDisplayIsBuiltin(id: u32) -> u32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: CFTypeRef);
        fn CFEqual(a: CFTypeRef, b: CFTypeRef) -> u8;
        fn CFStringCreateWithCString(alloc: CFTypeRef, s: *const i8, enc: u32) -> CFTypeRef;
        fn CFDataGetLength(d: CFTypeRef) -> isize;
        fn CFDataGetBytePtr(d: CFTypeRef) -> *const u8;
    }
    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOServiceMatching(name: *const i8) -> CFTypeRef;
        fn IOServiceGetMatchingServices(port: u32, matching: CFTypeRef, iter: *mut u32) -> i32;
        fn IOIteratorNext(iter: u32) -> u32;
        fn IOObjectRelease(obj: u32) -> i32;
        fn IORegistryEntryGetRegistryEntryID(entry: u32, id: *mut u64) -> i32;
        fn IORegistryEntryCreateCFProperty(entry: u32, key: CFTypeRef, alloc: CFTypeRef, options: u32) -> CFTypeRef;
    }

    /// Owns a +1 Core Foundation reference.
    struct Cf(CFTypeRef);
    impl Drop for Cf {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) }
            }
        }
    }
    impl Cf {
        fn new(p: CFTypeRef) -> Option<Cf> {
            (!p.is_null()).then_some(Cf(p))
        }
    }
    fn cfstr(s: &str) -> Cf {
        let c = CString::new(s).unwrap_or_default();
        Cf(unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), UTF8) })
    }

    /// What the brightness keys use. Values go from 0 to 1.
    pub(super) struct Keys {
        can: unsafe extern "C" fn(u32) -> bool,
        get: unsafe extern "C" fn(u32, *mut f32) -> i32,
        set: unsafe extern "C" fn(u32, f32) -> i32,
        /// Tells Control Centre's slider.
        changed: Option<unsafe extern "C" fn(u32, f64)>,
    }

    fn named(lib: *mut c_void, name: &CStr) -> Option<*mut c_void> {
        // SAFETY: looks a name up in a loaded library.
        let f = unsafe { libc::dlsym(lib, name.as_ptr()) };
        (!f.is_null()).then_some(f)
    }

    pub(super) fn keys() -> Option<&'static Keys> {
        static KEYS: OnceLock<Option<Keys>> = OnceLock::new();
        // SAFETY: Apple's own library, with the shapes these calls have had since 10.12.
        KEYS.get_or_init(|| unsafe {
            let lib = libc::dlopen(c"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices".as_ptr(), libc::RTLD_LAZY);
            if lib.is_null() {
                return None;
            }
            Some(Keys {
                can: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32) -> bool>(named(lib, c"DisplayServicesCanChangeBrightness")?),
                get: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32, *mut f32) -> i32>(named(lib, c"DisplayServicesGetBrightness")?),
                set: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32, f32) -> i32>(named(lib, c"DisplayServicesSetBrightness")?),
                changed: named(lib, c"DisplayServicesBrightnessChanged").map(|f| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32, f64)>(f)),
            })
        })
        .as_ref()
    }

    fn displays() -> Vec<u32> {
        let mut ids = [0u32; 16];
        let mut n = 0;
        let ok = unsafe { CGGetOnlineDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut n) } == 0;
        if ok { ids[..(n as usize).min(ids.len())].to_vec() } else { Vec::new() }
    }

    type Create = unsafe extern "C" fn(CFTypeRef, u32) -> CFTypeRef;
    type CopyEdid = unsafe extern "C" fn(CFTypeRef, *mut CFTypeRef) -> i32;
    type I2c = unsafe extern "C" fn(CFTypeRef, u32, u32, *mut c_void, u32) -> i32;

    /// The wire to a monitor on Apple silicon. Intel Macs have no such calls.
    pub(super) struct Wire {
        create: Create,
        edid: CopyEdid,
        read: I2c,
        write: I2c,
    }

    pub(super) fn wire() -> Option<&'static Wire> {
        static WIRE: OnceLock<Option<Wire>> = OnceLock::new();
        // SAFETY: in IOKit (linked above) since macOS 11, with these shapes.
        WIRE.get_or_init(|| unsafe {
            let all = libc::RTLD_DEFAULT;
            Some(Wire {
                create: std::mem::transmute::<*mut c_void, Create>(named(all, c"IOAVServiceCreateWithService")?),
                edid: std::mem::transmute::<*mut c_void, CopyEdid>(named(all, c"IOAVServiceCopyEDID")?),
                read: std::mem::transmute::<*mut c_void, I2c>(named(all, c"IOAVServiceReadI2C")?),
                write: std::mem::transmute::<*mut c_void, I2c>(named(all, c"IOAVServiceWriteI2C")?),
            })
        })
        .as_ref()
    }

    /// Monitors are slow, and two messages at once garble each other.
    static TALK: Mutex<()> = Mutex::new(());

    struct Monitor {
        id: u64,
        service: Cf,
    }

    /// Every external monitor's end of the wire.
    fn monitors(w: &Wire) -> Vec<Monitor> {
        let mut out = Vec::new();
        // SAFETY: plain IOKit calls; IOServiceGetMatchingServices takes the
        // matching dictionary, and every object from the iterator is released.
        unsafe {
            let mut iter = 0;
            if IOServiceGetMatchingServices(0, IOServiceMatching(c"DCPAVServiceProxy".as_ptr()), &mut iter) != 0 {
                return out;
            }
            let (key, external) = (cfstr("Location"), cfstr("External"));
            loop {
                let entry = IOIteratorNext(iter);
                if entry == 0 {
                    break;
                }
                let place = Cf::new(IORegistryEntryCreateCFProperty(entry, key.0, std::ptr::null(), 0));
                let mut id = 0;
                if place.is_some_and(|p| CFEqual(p.0, external.0) != 0) && IORegistryEntryGetRegistryEntryID(entry, &mut id) == 0 {
                    if let Some(service) = Cf::new((w.create)(std::ptr::null(), entry)) {
                        out.push(Monitor { id, service });
                    }
                }
                IOObjectRelease(entry);
            }
            IOObjectRelease(iter);
        }
        out
    }

    fn edid(w: &Wire, m: &Monitor) -> Option<Vec<u8>> {
        let mut data = std::ptr::null();
        // SAFETY: gives a CFData this owns, copied before it is released.
        unsafe {
            let ok = (w.edid)(m.service.0, &mut data) == 0;
            let data = Cf::new(data).filter(|_| ok)?;
            let n = CFDataGetLength(data.0).max(0) as usize;
            let p = CFDataGetBytePtr(data.0);
            (!p.is_null()).then(|| std::slice::from_raw_parts(p, n).to_vec())
        }
    }

    fn read(w: &Wire, m: &Monitor, code: u8) -> Option<Level> {
        let _one = TALK.lock().unwrap_or_else(|e| e.into_inner());
        for go in 0..6 {
            let mut ask = ddc::ask(code, go % 2 == 0);
            let mut r = [0u8; ddc::REPLY];
            // SAFETY: both buffers are as long as said.
            let heard = unsafe {
                let sent = (w.write)(m.service.0, ddc::MONITOR, ddc::HOST, ask.as_mut_ptr().cast(), ask.len() as u32) == 0;
                // The standard gives a monitor 40 ms to think.
                std::thread::sleep(Duration::from_millis(50));
                sent && (w.read)(m.service.0, ddc::MONITOR, if go < 4 { ddc::HOST } else { 0 }, r.as_mut_ptr().cast(), r.len() as u32) == 0
            };
            if let Some((value, max)) = heard.then(|| ddc::answer(code, &r)).flatten() {
                return Some(Level { value, max });
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }

    pub fn list() -> Result<Vec<Screen>, String> {
        let screen = |id: String, name: String, internal: bool, brightness: Level| Screen {
            id,
            name,
            internal,
            brightness: Some(brightness),
            contrast: None,
            volume: None,
            input: None,
            inputs: Vec::new(),
        };
        let mut out = Vec::new();
        if let Some(k) = keys() {
            for d in displays() {
                let mut v = 0f32;
                // SAFETY: a display macOS just listed, and a number to write to.
                if unsafe { (k.can)(d) && (k.get)(d, &mut v) == 0 } {
                    let built_in = unsafe { CGDisplayIsBuiltin(d) } != 0;
                    let name = if built_in { "Built-in display" } else { "Apple display" };
                    out.push(screen(format!("display:{d}"), name.into(), built_in, Level { value: (v.clamp(0.0, 1.0) * 100.0).round() as u32, max: 100 }));
                }
            }
        }
        if let Some(w) = wire() {
            for m in monitors(w) {
                // No introduction: nothing on that port.
                let Some(e) = edid(w, &m) else { continue };
                // Apple's own displays don't answer here, and are in already.
                let Some(brightness) = read(w, &m, BRIGHTNESS) else { continue };
                let name = ddc::name(&e).unwrap_or_else(|| "Monitor".into());
                let base = screen(format!("wire:{}", m.id), name, false, brightness);
                out.push(Screen { contrast: read(w, &m, CONTRAST), volume: read(w, &m, VOLUME), ..base });
            }
        }
        if out.is_empty() {
            return Err(if cfg!(target_arch = "x86_64") {
                "No screen here can be changed. On an Intel Mac, that's only the built-in screen and Apple's own displays."
            } else {
                "No screen here can be changed. External monitors need DDC/CI switched on in their own menu, and some adapters and docks don't pass it on."
            }
            .into());
        }
        Ok(out)
    }

    pub fn set(id: &str, code: u8, value: u32) -> Result<(), String> {
        const GONE: &str = "That monitor isn't connected any more";
        if let Some(d) = id.strip_prefix("display:").and_then(|d| d.parse::<u32>().ok()) {
            if code != BRIGHTNESS {
                return Err("This screen only has brightness".into());
            }
            let k = keys().ok_or("macOS doesn't allow it")?;
            if !displays().contains(&d) {
                return Err(GONE.into());
            }
            let v = value.min(100) as f32 / 100.0;
            // SAFETY: a display that is there.
            if unsafe { (k.set)(d, v) } != 0 {
                return Err("The screen didn't accept that.".into());
            }
            if let Some(changed) = k.changed {
                unsafe { changed(d, v.into()) };
            }
            return Ok(());
        }
        if code == INPUT {
            return Err("Switching input isn't on Mac yet".into());
        }
        let w = wire().ok_or(GONE)?;
        let m = id.strip_prefix("wire:").and_then(|i| i.parse::<u64>().ok()).and_then(|i| monitors(w).into_iter().find(|m| m.id == i)).ok_or(GONE)?;
        let mut message = ddc::set(code, value.min(u16::MAX.into()) as u16);
        let _one = TALK.lock().unwrap_or_else(|e| e.into_inner());
        let mut taken = false;
        // Twice: nothing says whether a monitor heard it.
        for _ in 0..2 {
            // SAFETY: the buffer is as long as said.
            taken |= unsafe { (w.write)(m.service.0, ddc::MONITOR, ddc::HOST, message.as_mut_ptr().cast(), message.len() as u32) } == 0;
            std::thread::sleep(Duration::from_millis(20));
        }
        if taken { Ok(()) } else { Err("The monitor didn't accept that. Check DDC/CI is on in its menu.".into()) }
    }

    pub fn check(_: u32) {}
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::*;
    pub fn list() -> Result<Vec<Screen>, String> {
        Err("Monitor controls aren't on Linux yet".into())
    }
    pub fn set(_id: &str, _code: u8, _value: u32) -> Result<(), String> {
        Err("Monitor controls aren't on Linux yet".into())
    }

    pub fn check(_: u32) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// macOS may drop these in a new version: then the sliders go missing.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_still_has_the_calls() {
        assert!(imp::keys().is_some());
        assert!(imp::wire().is_some() || cfg!(target_arch = "x86_64"));
        for s in imp::list().unwrap_or_default() {
            println!("{s:?}");
        }
    }

    #[test]
    fn reads_vcp_codes_from_capabilities() {
        let caps = "(prot(monitor)type(LCD)model(P2419H)cmds(01 02 03 07 0C E3 F3)vcp(02 04 05 08 10 12 14(05 08 0B 0C) 16 18 1A 52 60(0F 11 12) AA(01 02) AC AE B2 B6 C6 C8 C9 D6(01 04 05) DC(00 03 05) DF E0 E1 E2(00 1D 02 04 0E 12 14) F0(0C) F1 F2 FD)mswhql(1)asset_eep(40)mccs_ver(2.1))";
        let v = parse_caps(caps);
        assert!(v.iter().any(|(c, _)| *c == 0x10));
        assert_eq!(v.iter().find(|(c, _)| *c == 0x60).map(|(_, l)| l.clone()), Some(vec![0x0F, 0x11, 0x12]));
        assert_eq!(v.iter().find(|(c, _)| *c == 0x14).map(|(_, l)| l.len()), Some(4));
        assert!(!v.iter().any(|(c, _)| *c == 0x01), "cmds() are not vcp codes");
        assert!(parse_caps("garbage").is_empty());
    }

    #[test]
    fn names_inputs() {
        assert_eq!(input_name(0x11), "HDMI");
        assert_eq!(input_name(0x0F), "DisplayPort");
        assert_eq!(input_name(0x1B), "USB-C");
        assert_eq!(input_name(0x7E), "Input 7E");
    }

    /// Waits until `n` changes were asked for on `slider`.
    fn asked(q: &Newest, slider: &(String, u8), n: u64) {
        while q.lines.lock().unwrap().get(slider).is_none_or(|l| l.newest < n) {
            std::thread::yield_now();
        }
    }

    #[test]
    fn a_drag_on_a_slow_screen_skips_to_the_newest() {
        let q = Newest::new();
        let slider = ("internal".to_string(), BRIGHTNESS);
        let ran = Mutex::new(vec![]);
        // Held while the screen is still busy with the first change.
        let screen = Mutex::new(());
        let busy = screen.lock().unwrap();
        std::thread::scope(|s| {
            for i in 0..20u64 {
                let (q, slider, ran, screen) = (&q, &slider, &ran, &screen);
                s.spawn(move || {
                    let change = || {
                        ran.lock().unwrap().push(i);
                        drop(screen.lock().unwrap());
                        Ok(())
                    };
                    assert_eq!(q.run(slider.clone(), change), Ok(()));
                });
                asked(q, slider, i + 1);
                // The first is under way before the rest are asked for.
                while ran.lock().unwrap().is_empty() {
                    std::thread::yield_now();
                }
            }
            // Another slider doesn't wait for this one.
            assert_eq!(q.run(("0:0".into(), CONTRAST), || Err("no".into())), Err("no".into()));
            drop(busy);
        });
        assert_eq!(*ran.lock().unwrap(), [0, 19]);
    }

    #[test]
    fn a_change_that_fails_lets_the_next_one_go() {
        let q = Newest::new();
        let slider = ("0:0".to_string(), VOLUME);
        assert_eq!(q.run(slider.clone(), || Err("no".into())), Err("no".into()));
        let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| q.run(slider.clone(), || panic!("on purpose"))));
        assert!(crashed.is_err());
        assert_eq!(q.run(slider, || Ok(())), Ok(()));
    }

    #[test]
    fn a_call_windows_never_answers_is_left_behind() {
        let direct = Direct::new(Duration::from_millis(50));
        assert_eq!(direct.ask(|| Ok(40)), Ok(40));
        assert_eq!(direct.ask(|| Err::<u32, _>("no".into())), Err("no".into()));
        assert!(!direct.given_up(), "an answer, even a no, is not stuck");

        let q = Newest::new();
        let slider = ("internal".to_string(), BRIGHTNESS);
        let (hold, stuck) = mpsc::channel::<()>();
        let set = |call: Box<dyn FnOnce() -> Result<(), String> + Send>| {
            let mut by_powershell = false;
            let done = q.run(slider.clone(), || {
                direct.ask(call).or_else(|_| {
                    by_powershell = true;
                    Ok(())
                })
            });
            (done, by_powershell)
        };
        assert_eq!(set(Box::new(move || stuck.recv().map_err(|e| e.to_string()))), (Ok(()), true));
        // The first is still stuck, and the slider works.
        assert_eq!(set(Box::new(|| panic!("asked again"))), (Ok(()), true));
        assert!(direct.given_up());
        drop(hold);
    }

    #[test]
    fn the_screen_is_looked_at_once_after_a_drag() {
        let q = Newest::new();
        let slider = ("internal".to_string(), BRIGHTNESS);
        let looked = Mutex::new(vec![]);
        std::thread::scope(|s| {
            for i in 1..=10u64 {
                let mine = q.turn(slider.clone(), || Ok(())).unwrap().unwrap();
                let (q, slider, looked) = (&q, slider.clone(), &looked);
                // Only the last rests: the others would wait for an hour.
                let rest = if i == 10 { Duration::ZERO } else { Duration::from_secs(3600) };
                s.spawn(move || q.at_rest(slider, mine, rest, || looked.lock().unwrap().push(i)));
            }
        });
        assert_eq!(*looked.lock().unwrap(), [10]);
        assert_eq!(q.run(slider, || Ok(())), Ok(()));
    }

    #[test]
    fn a_screen_that_rounds_to_its_own_steps_has_moved() {
        assert!(!elsewhere(47, 40) && !elsewhere(0, 14) && !elsewhere(200, 100));
        assert!(elsewhere(40, 100) && elsewhere(100, 80));
    }
}
