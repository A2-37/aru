//! What Wayland desktops tell besides what XWayland shows: how long nobody has
//! touched the computer (KDE, Sway, Hyprland and others), and which window is
//! in front (Sway, Hyprland and others built like them). GNOME tells neither
//! this way; see `linux` for its idle time.
//!
//! One thread listens; asking costs nothing.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use wayland_client::backend::ObjectId;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_output::{self, WlOutput};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{delegate_noop, event_created_child, Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{self, ExtIdleNotificationV1};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::{self, State, ZwlrForeignToplevelHandleV1};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1};

/// Shorter breaks than this read as none.
const AWAY_AFTER: Duration = Duration::from_secs(10);

#[derive(Clone, Default, Debug, PartialEq)]
struct Window {
    app: String,
    front: bool,
    full: bool,
    outputs: Vec<ObjectId>,
}

/// What the thread has heard so far.
#[derive(Default)]
struct Heard {
    /// Whether the desktop tells when nobody is there.
    tells_idle: bool,
    /// The last touch, while nobody is there.
    last_touch: Option<Instant>,
    windows: HashMap<ObjectId, Window>,
    /// The top left corner of each screen.
    outputs: HashMap<ObjectId, (i32, i32)>,
    /// The desktop's own number for each screen: it says it went by that.
    numbers: HashMap<u32, ObjectId>,
}

impl Heard {
    /// A screen was unplugged.
    fn gone(&mut self, number: u32) -> Option<ObjectId> {
        let id = self.numbers.remove(&number)?;
        self.outputs.remove(&id);
        self.windows.values_mut().for_each(|w| w.outputs.retain(|o| *o != id));
        Some(id)
    }
}

static HEARD: Mutex<Option<Heard>> = Mutex::new(None);

fn heard<T>(f: impl FnOnce(&mut Heard) -> T) -> T {
    f(HEARD.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

/// Collects a window's news until its `done`, when it all counts at once.
#[derive(Default)]
struct Listener {
    pending: HashMap<ObjectId, Window>,
}

impl Dispatch<ExtIdleNotificationV1, ()> for Listener {
    fn event(_: &mut Self, _: &ExtIdleNotificationV1, event: ext_idle_notification_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let idled = matches!(event, ext_idle_notification_v1::Event::Idled);
        heard(|h| h.last_touch = if idled { Instant::now().checked_sub(AWAY_AFTER) } else { None });
    }
}

impl Dispatch<WlOutput, ()> for Listener {
    fn event(_: &mut Self, output: &WlOutput, event: wl_output::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_output::Event::Geometry { x, y, .. } = event {
            heard(|h| h.outputs.insert(output.id(), (x, y)));
        }
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for Listener {
    fn event(_: &mut Self, _: &ZwlrForeignToplevelManagerV1, _: zwlr_foreign_toplevel_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}

    event_created_child!(Listener, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for Listener {
    fn event(me: &mut Self, handle: &ZwlrForeignToplevelHandleV1, event: zwlr_foreign_toplevel_handle_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use zwlr_foreign_toplevel_handle_v1::Event;
        let id = handle.id();
        let w = me.pending.entry(id.clone()).or_default();
        match event {
            Event::AppId { app_id } => w.app = app_id,
            Event::OutputEnter { output } => w.outputs.push(output.id()),
            Event::OutputLeave { output } => w.outputs.retain(|o| *o != output.id()),
            Event::State { state } => {
                // An array of native 32-bit numbers.
                let on = |s: State| state.as_chunks::<4>().0.contains(&(s as u32).to_ne_bytes());
                (w.front, w.full) = (on(State::Activated), on(State::Fullscreen));
            }
            Event::Done => {
                let w = w.clone();
                heard(|h| h.windows.insert(id, w));
            }
            Event::Closed => {
                me.pending.remove(&id);
                heard(|h| h.windows.remove(&id));
                handle.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Listener {
    fn event(me: &mut Self, registry: &WlRegistry, event: wl_registry::Event, _: &GlobalListContents, _: &Connection, handle: &QueueHandle<Self>) {
        match event {
            // A screen plugged in later.
            wl_registry::Event::Global { name, interface, .. } if interface == WlOutput::interface().name => follow_screen(registry, name, handle),
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(id) = heard(|h| h.gone(name)) {
                    me.pending.values_mut().for_each(|w| w.outputs.retain(|o| *o != id));
                }
            }
            _ => {}
        }
    }
}

fn follow_screen(registry: &WlRegistry, number: u32, handle: &QueueHandle<Listener>) {
    let output = registry.bind::<WlOutput, _, _>(number, 1, handle, ());
    heard(|h| h.numbers.insert(number, output.id()));
}

delegate_noop!(Listener: ignore WlSeat);
delegate_noop!(Listener: ExtIdleNotifierV1);

/// Err: this desktop tells nothing, so asking again is no use. None: it
/// doesn't answer (yet).
fn connect() -> Result<Option<(EventQueue<Listener>, Listener)>, ()> {
    let Some((globals, mut queue)) = Connection::connect_to_env().ok().and_then(|c| registry_queue_init::<Listener>(&c).ok()) else { return Ok(None) };
    let handle = queue.handle();
    let seat = globals.bind::<WlSeat, _, _>(&handle, 1..=1, ()).ok();
    let notifier = globals.bind::<ExtIdleNotifierV1, _, _>(&handle, 1..=1, ()).ok();
    let tells_idle = match (&notifier, &seat) {
        (Some(n), Some(s)) => {
            n.get_idle_notification(AWAY_AFTER.as_millis() as u32, s, &handle, ());
            true
        }
        _ => false,
    };
    let windows = globals.bind::<ZwlrForeignToplevelManagerV1, _, _>(&handle, 1..=3, ()).is_ok();
    if !tells_idle && !windows {
        return Err(());
    }
    for g in globals.contents().clone_list() {
        if g.interface == WlOutput::interface().name {
            follow_screen(globals.registry(), g.name, &handle);
        }
    }
    heard(|h| h.tells_idle = tells_idle);
    let mut listener = Listener::default();
    // Once for the windows there are, once more for what they are.
    for _ in 0..2 {
        if queue.roundtrip(&mut listener).is_err() {
            forget();
            return Ok(None);
        }
    }
    Ok(Some((queue, listener)))
}

/// The desktop is gone, and what it told with it.
fn forget() {
    *HEARD.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Whether somebody is listening, and when to try if not.
#[derive(Default)]
struct Link {
    busy: bool,
    tries: u32,
    next: Option<Instant>,
}

impl Link {
    /// Time to connect? Whoever is told so has to say how it `went`.
    fn turn(&mut self, now: Instant) -> bool {
        let due = !self.busy && self.next.is_none_or(|t| now >= t);
        self.busy |= due;
        due
    }

    /// It didn't work, or it ended: again after a while, longer each time.
    fn ended(&mut self, now: Instant) {
        self.busy = false;
        self.tries += 1;
        self.next = Some(now + Duration::from_secs(5) * 2u32.pow(self.tries.min(7)));
    }
}

/// Start listening, unless somebody is.
fn listen() {
    static LINK: Mutex<Link> = Mutex::new(Link { busy: false, tries: 0, next: None });
    let link = || LINK.lock().unwrap_or_else(|e| e.into_inner());
    if !link().turn(Instant::now()) {
        return;
    }
    let (mut queue, mut listener) = match connect() {
        Ok(Some(c)) => c,
        Ok(None) => return link().ended(Instant::now()),
        // It stays "busy", so nobody asks again.
        Err(()) => return,
    };
    link().tries = 0;
    let started = std::thread::Builder::new().name("aru-wayland".into()).spawn(move || {
        while queue.blocking_dispatch(&mut listener).is_ok() {}
        forget();
        link().ended(Instant::now());
    });
    if started.is_err() {
        link().ended(Instant::now());
    }
}

/// Seconds since the last touch, or None where the desktop doesn't tell.
pub fn idle_secs() -> Option<u64> {
    listen();
    heard(|h| h.tells_idle.then(|| h.last_touch.map_or(0, |t| t.elapsed().as_secs())))
}

/// The app in front, such as "firefox".
pub fn front_app() -> Option<String> {
    listen();
    heard(|h| h.windows.values().find(|w| w.front).map(|w| app_name(&w.app)).filter(|n| !n.is_empty()))
}

/// "org.gnome.Nautilus" is "Nautilus", as its program would be.
fn app_name(id: &str) -> String {
    let parts: Vec<&str> = id.split('.').collect();
    let named = parts.len() > 2 && matches!(parts[0], "org" | "com" | "net" | "io" | "dev" | "app" | "de" | "me");
    if named { parts[parts.len() - 1] } else { id }.to_string()
}

/// Is the window in front full screen, on the screen with this corner?
pub fn fullscreen_on(corner: (i32, i32)) -> bool {
    listen();
    heard(|h| fullscreen(h.windows.values(), &h.outputs, corner))
}

fn fullscreen<'a>(windows: impl IntoIterator<Item = &'a Window>, outputs: &HashMap<ObjectId, (i32, i32)>, corner: (i32, i32)) -> bool {
    // With one screen there is nothing to tell apart.
    windows.into_iter().any(|w| w.front && w.full && (outputs.len() < 2 || w.outputs.iter().any(|o| outputs.get(o) == Some(&corner))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unplugged_screen_is_forgotten() {
        // (The library makes no other id without a desktop.)
        let screen = ObjectId::null();
        let mut h = Heard::default();
        h.numbers.insert(7, screen.clone());
        h.outputs.insert(screen.clone(), (1920, 0));
        h.windows.insert(screen.clone(), Window { outputs: vec![screen], ..Default::default() });
        assert!(h.gone(8).is_none() && h.outputs.len() == 1);
        assert!(h.gone(7).is_some() && h.outputs.is_empty() && h.windows.values().all(|w| w.outputs.is_empty()));
    }

    #[test]
    fn a_desktop_that_doesnt_answer_is_asked_again() {
        let (mut l, t) = (Link::default(), Instant::now());
        assert!(l.turn(t) && !l.turn(t), "one at a time");
        l.ended(t);
        assert!(!l.turn(t + Duration::from_secs(9)) && l.turn(t + Duration::from_secs(10)));
        l.ended(t);
        assert!(!l.turn(t + Duration::from_secs(19)) && l.turn(t + Duration::from_secs(20)), "less and less often");
    }

    #[test]
    fn names_and_full_screen() {
        assert_eq!(app_name("org.gnome.Nautilus"), "Nautilus");
        assert_eq!(app_name("firefox"), "firefox");
        assert_eq!(app_name("google-chrome"), "google-chrome");
        let w = |front, full| Window { front, full, ..Default::default() };
        let one = HashMap::new();
        assert!(fullscreen(&[w(false, false), w(true, true)], &one, (0, 0)));
        assert!(!fullscreen(&[w(false, true), w(true, false)], &one, (0, 0)), "only the window in front counts");
    }
}
