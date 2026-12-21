//! A magnifying screen color picker for Tauri apps.
//!
//! ```no_run
//! use tauri_plugin_hue_hunter::HueHunterExt;
//!
//! tauri::Builder::default()
//!     .plugin(tauri_plugin_global_shortcut::Builder::new().build())
//!     .plugin(tauri_plugin_hue_hunter::init())
//!     .setup(|app| {
//!         app.hue_hunter().pick(|picked| match picked {
//!             Ok(Some(hex)) => println!("picked {hex}"),
//!             Ok(None) => println!("cancelled"),
//!             Err(error) => eprintln!("{error}"),
//!         });
//!         Ok(())
//!     });
//! ```

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hue_hunter_sampler::sampler::create_sampler;
use hue_hunter_sampler::types::Point;
use tauri::plugin::{Builder as PluginBuilder, TauriPlugin};
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcut, ShortcutState};

pub use hue_hunter_sampler::types::Color;

mod lens;
mod magnifier;

use lens::Lens;
use magnifier::Input;

const FRAME: Duration = Duration::from_micros(1_000_000 / 15);
const ESCAPE: &str = "Escape";

/// The picked color as `#RRGGBB`, or `None` when the user cancelled.
pub type Picked = Result<Option<String>, Error>;

type ColorName = dyn Fn(Color) -> String + Send + Sync;

#[derive(Debug)]
pub enum Error {
    /// The screen can't be sampled, for example without screen recording permission.
    Sampler(String),
    /// The magnifier window could not open.
    Window(tauri::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Sampler(error) => write!(f, "could not sample the screen: {error}"),
            Error::Window(error) => write!(f, "could not open the magnifier: {error}"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Default)]
pub struct Builder {
    color_name: Option<Arc<ColorName>>,
}

impl Builder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Names the color under the cursor in the magnifier's label. Without it
    /// the label shows only the hex code.
    pub fn color_name(mut self, name: impl Fn(Color) -> String + Send + Sync + 'static) -> Self {
        self.color_name = Some(Arc::new(name));
        self
    }

    pub fn build<R: Runtime>(self) -> TauriPlugin<R> {
        PluginBuilder::new("hue-hunter")
            .register_uri_scheme_protocol(magnifier::SCHEME, |ctx, request| {
                let app = ctx.app_handle().clone();
                magnifier::serve(&request, move |input| app.hue_hunter().handle(input))
            })
            .setup(move |app, _api| {
                app.manage(HueHunter {
                    app: app.clone(),
                    color_name: self.color_name,
                    slot: Mutex::new(Slot::Idle),
                });
                Ok(())
            })
            .build()
    }
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new().build()
}

pub trait HueHunterExt<R: Runtime> {
    fn hue_hunter(&self) -> &HueHunter<R>;
}

impl<R: Runtime, T: Manager<R>> HueHunterExt<R> for T {
    fn hue_hunter(&self) -> &HueHunter<R> {
        self.state::<HueHunter<R>>().inner()
    }
}

pub struct HueHunter<R: Runtime> {
    app: AppHandle<R>,
    color_name: Option<Arc<ColorName>>,
    slot: Mutex<Slot>,
}

#[derive(Default)]
enum Slot {
    #[default]
    Idle,
    Active(Session),
    /// The session is cleaning up its shortcut and window. A new one waits,
    /// or that cleanup would remove the new session's.
    Ending,
}

struct Session {
    stop: Arc<AtomicBool>,
    lens: Arc<Mutex<Lens>>,
    picked: Arc<Mutex<Option<String>>>,
    /// Whether this session registered Escape, so cleanup leaves an app's
    /// own Escape shortcut alone.
    escape: Arc<AtomicBool>,
    done: Box<dyn FnOnce(Picked) + Send>,
}

enum End {
    Select,
    Cancel,
    Fail(Error),
}

impl<R: Runtime> HueHunter<R> {
    /// Opens the magnifier and calls `done` once the user clicks a color,
    /// cancels, or the screen can't be sampled. Returns `false`, without
    /// calling `done`, while another pick is still open.
    ///
    /// The magnifier opens only after the first sample succeeds, so the OS
    /// screen recording prompt is not hidden behind it.
    pub fn pick(&self, done: impl FnOnce(Picked) + Send + 'static) -> bool {
        let mut slot = self.slot.lock().unwrap();
        if !matches!(*slot, Slot::Idle) {
            return false;
        }

        let stop = Arc::new(AtomicBool::new(false));
        let lens = Arc::new(Mutex::new(Lens::default()));
        let picked = Arc::new(Mutex::new(None));
        let escape = Arc::new(AtomicBool::new(false));
        *slot = Slot::Active(Session {
            stop: stop.clone(),
            lens: lens.clone(),
            picked: picked.clone(),
            escape: escape.clone(),
            done: Box::new(done),
        });
        drop(slot);

        if self.listen_for_escape(&stop) {
            escape.store(true, Ordering::SeqCst);
            // `end` sets `stop` before it releases Escape, so a session that
            // ended while Escape was registering still releases it here.
            if stop.load(Ordering::SeqCst) {
                self.release_escape(&escape);
            }
        }

        let app = self.app.clone();
        let color_name = self.color_name.clone();
        std::thread::spawn(move || sample(&app, stop, &lens, &picked, color_name.as_deref()));
        true
    }

    /// Closes the magnifier without a color.
    pub fn cancel(&self) {
        self.end(End::Cancel, |_| true);
    }

    pub fn is_picking(&self) -> bool {
        !matches!(*self.slot.lock().unwrap(), Slot::Idle)
    }

    fn handle(&self, input: Input) {
        let (stop, lens) = match &*self.slot.lock().unwrap() {
            Slot::Active(session) => (session.stop.clone(), session.lens.clone()),
            _ => return,
        };

        match input {
            // Off the page's request, which must not destroy its own webview.
            Input::Select | Input::Cancel => {
                let app = self.app.clone();
                let end = if input == Input::Select {
                    End::Select
                } else {
                    End::Cancel
                };
                std::thread::spawn(move || app.hue_hunter().end_session(&stop, end));
            }
            Input::ZoomDiameter(delta) => lens.lock().unwrap().zoom_diameter(delta),
            Input::ZoomDensity(delta) => lens.lock().unwrap().zoom_density(delta),
        }
    }

    /// The magnifier can't always take keyboard focus, so Escape is a global
    /// shortcut while it is open, when the app has the global shortcut plugin.
    /// Returns whether Escape was registered.
    fn listen_for_escape(&self, stop: &Arc<AtomicBool>) -> bool {
        let Some(shortcuts) = self.app.try_state::<GlobalShortcut<R>>() else {
            return false;
        };
        let stop = stop.clone();
        let listening = shortcuts.on_shortcut(ESCAPE, move |app, _, event| {
            if event.state() == ShortcutState::Pressed {
                // On X11 this runs on global-hotkey's thread, and unregistering
                // the shortcut from it deadlocks against the main thread.
                let (app, stop) = (app.clone(), stop.clone());
                std::thread::spawn(move || app.hue_hunter().end_session(&stop, End::Cancel));
            }
        });
        match listening {
            Ok(()) => true,
            Err(error) => {
                eprintln!("[hue-hunter] could not listen for Escape: {error}");
                false
            }
        }
    }

    /// Unregisters Escape once, whichever of `pick` and `end` gets here first.
    fn release_escape(&self, escape: &AtomicBool) {
        if escape.swap(false, Ordering::SeqCst) {
            if let Some(shortcuts) = self.app.try_state::<GlobalShortcut<R>>() {
                let _ = shortcuts.unregister(ESCAPE);
            }
        }
    }

    /// Ends the session only if it is still the one `stop` belongs to. Input,
    /// Escape and the sampler thread can all outlive their session, and must
    /// not end the next one.
    fn end_session(&self, stop: &Arc<AtomicBool>, end: End) {
        self.end(end, |session| Arc::ptr_eq(&session.stop, stop));
    }

    fn end(&self, end: End, owns: impl FnOnce(&Session) -> bool) {
        let session = {
            let mut slot = self.slot.lock().unwrap();
            match std::mem::replace(&mut *slot, Slot::Ending) {
                Slot::Active(session) if owns(&session) => session,
                other => {
                    *slot = other;
                    return;
                }
            }
        };

        session.stop.store(true, Ordering::SeqCst);
        self.release_escape(&session.escape);
        if let Some(window) = self.app.get_webview_window(magnifier::LABEL) {
            let _ = window.destroy();
        }
        *self.slot.lock().unwrap() = Slot::Idle;

        let picked = match end {
            End::Select => Ok(session.picked.lock().unwrap().take()),
            End::Cancel => Ok(None),
            End::Fail(error) => Err(error),
        };
        (session.done)(picked);
    }
}

fn sample<R: Runtime>(
    app: &AppHandle<R>,
    stop: Arc<AtomicBool>,
    lens: &Mutex<Lens>,
    picked: &Mutex<Option<String>>,
    color_name: Option<&ColorName>,
) {
    let mut sampler = match create_sampler() {
        Ok(sampler) => sampler,
        Err(error) => {
            return app
                .hue_hunter()
                .end_session(&stop, End::Fail(Error::Sampler(error)))
        }
    };

    let mut cursor = Point { x: 0, y: 0 };
    // This session's own window, so a stopped sampler can't draw in the next one's.
    let mut magnifier = None;

    while !stop.load(Ordering::SeqCst) {
        let started = Instant::now();
        let current = *lens.lock().unwrap();

        if let Ok(position) = sampler.get_cursor_position() {
            cursor = position;
        }

        match sampler.sample_grid(cursor.x, cursor.y, current.sampled_grid_size()) {
            Ok(grid) => {
                let half = grid.len() / 2;
                let center = grid[half][half];
                *picked.lock().unwrap() = Some(center.hex_string());

                if magnifier.is_none() {
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                    let window = match magnifier::open(app) {
                        Ok(window) => window,
                        Err(error) => {
                            return app
                                .hue_hunter()
                                .end_session(&stop, End::Fail(Error::Window(error)));
                        }
                    };
                    let (handle, owner) = (app.clone(), stop.clone());
                    window.on_window_event(move |event| {
                        if let tauri::WindowEvent::CloseRequested { .. } = event {
                            handle.hue_hunter().end_session(&owner, End::Cancel);
                        }
                    });
                    // `end` sets `stop` before it looks for the window, so if
                    // the session ended while the window opened, one of the two
                    // sides sees the other and the window is closed.
                    if stop.load(Ordering::SeqCst) {
                        let _ = window.destroy();
                        return;
                    }
                    magnifier = Some(window);
                }

                if let Some(window) = &magnifier {
                    let name = color_name.map(|name| name(center));
                    magnifier::render(window, cursor, current, &grid, center, name.as_deref());
                }
            }
            Err(error) if magnifier.is_none() => {
                return app
                    .hue_hunter()
                    .end_session(&stop, End::Fail(Error::Sampler(error)));
            }
            Err(error) => eprintln!("[hue-hunter] could not sample the screen: {error}"),
        }

        if let Some(remaining) = FRAME.checked_sub(started.elapsed()) {
            std::thread::sleep(remaining);
        }
    }
}
