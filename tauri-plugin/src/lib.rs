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
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hue_hunter_sampler::sampler::create_sampler;
use hue_hunter_sampler::types::{PixelSampler, Point};
use tauri::plugin::{Builder as PluginBuilder, TauriPlugin};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcut, ShortcutState};

pub use hue_hunter_sampler::types::Color;

mod lens;
mod magnifier;
#[cfg(test)]
mod tests;

use lens::Lens;
use magnifier::Input;

const FRAME: Duration = Duration::from_micros(1_000_000 / 15);
const ESCAPE: &str = "Escape";

/// The picked color as `#RRGGBB`, or `None` when the user cancelled.
pub type Picked = Result<Option<String>, Error>;

type ColorName = dyn Fn(Color) -> String + Send + Sync;
type OpenSampler = dyn Fn() -> Result<Box<dyn PixelSampler>, String> + Send + Sync;

#[derive(Debug)]
pub enum Error {
    /// The screen can't be sampled, for example without screen recording permission.
    Sampler(String),
    /// The magnifier window could not open.
    Window(tauri::Error),
    /// Sampling or the app's `color_name` function panicked.
    Panicked,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Sampler(error) => write!(f, "could not sample the screen: {error}"),
            Error::Window(error) => write!(f, "could not open the magnifier: {error}"),
            Error::Panicked => write!(f, "the color picker panicked"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Default)]
pub struct Builder {
    color_name: Option<Arc<ColorName>>,
    sampler: Option<Arc<OpenSampler>>,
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

    /// Samples a fake screen instead of the real one.
    #[cfg(test)]
    fn sampler(
        mut self,
        open: impl Fn() -> Result<Box<dyn PixelSampler>, String> + Send + Sync + 'static,
    ) -> Self {
        self.sampler = Some(Arc::new(open));
        self
    }

    pub fn build<R: Runtime>(self) -> TauriPlugin<R> {
        PluginBuilder::new("hue-hunter")
            .register_uri_scheme_protocol(magnifier::SCHEME, |ctx, request| {
                let app = ctx.app_handle().clone();
                let label = ctx.webview_label().to_owned();
                magnifier::serve(&request, move |input| {
                    app.hue_hunter().handle(&label, input)
                })
            })
            .setup(move |app, _api| {
                app.manage(HueHunter {
                    app: app.clone(),
                    color_name: self.color_name,
                    open_sampler: self.sampler.unwrap_or_else(|| Arc::new(create_sampler)),
                    slot: Mutex::new(Slot::Idle),
                    picks: AtomicU64::new(0),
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
    open_sampler: Arc<OpenSampler>,
    slot: Mutex<Slot>,
    picks: AtomicU64,
}

/// A pick stays `Active` until its thread has released Escape and destroyed
/// its window, so the next pick never shares them with it.
#[derive(Default)]
enum Slot {
    #[default]
    Idle,
    Active(Session),
}

struct Session {
    /// The magnifier window's label, unique to this pick. Input, Escape and
    /// window events name it, so ones a finished pick left behind are ignored.
    label: String,
    lens: Lens,
    picked: Option<String>,
    end: Option<End>,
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

        let id = self.picks.fetch_add(1, Ordering::Relaxed);
        let label = format!("{}-{id}", magnifier::SCHEME);
        *slot = Slot::Active(Session {
            label: label.clone(),
            lens: Lens::default(),
            picked: None,
            end: None,
        });
        drop(slot);

        let app = self.app.clone();
        std::thread::spawn(move || {
            let end = app.hue_hunter().run(&label);
            let Slot::Active(session) = std::mem::take(&mut *app.hue_hunter().slot.lock().unwrap())
            else {
                unreachable!("only a pick's own thread frees its slot");
            };
            done(match end {
                End::Select => Ok(session.picked),
                End::Cancel => Ok(None),
                End::Fail(error) => Err(error),
            });
        });
        true
    }

    /// Closes the magnifier without a color.
    pub fn cancel(&self) {
        if let Slot::Active(session) = &mut *self.slot.lock().unwrap() {
            session.end.get_or_insert(End::Cancel);
        }
    }

    pub fn is_picking(&self) -> bool {
        !matches!(*self.slot.lock().unwrap(), Slot::Idle)
    }

    /// Runs on the pick's own thread, the only one that opens or closes its
    /// window and Escape shortcut. Returns how the pick ended.
    fn run(&self, label: &str) -> End {
        let escape = self.listen_for_escape(label);
        let mut magnifier = None;
        // A panic must still release Escape, the window and the slot, or no
        // later pick could start.
        let end = panic::catch_unwind(AssertUnwindSafe(|| self.sample(label, &mut magnifier)))
            .unwrap_or(End::Fail(Error::Panicked));

        if escape {
            if let Some(shortcuts) = self.app.try_state::<GlobalShortcut<R>>() {
                let _ = shortcuts.unregister(ESCAPE);
            }
        }
        if let Some(window) = magnifier {
            let _ = window.destroy();
        }
        end
    }

    /// The pick thread's own session, which stays in the slot until it returns.
    fn own<T>(&self, change: impl FnOnce(&mut Session) -> T) -> T {
        let mut slot = self.slot.lock().unwrap();
        let Slot::Active(session) = &mut *slot else {
            unreachable!("a pick's slot stays active until its thread returns");
        };
        change(session)
    }

    /// A failure, unless the user already ended the pick, such as cancelling
    /// while the screen recording prompt was open.
    fn fail(&self, error: Error) -> End {
        self.own(|session| session.end.take())
            .unwrap_or(End::Fail(error))
    }

    fn sample(&self, label: &str, magnifier: &mut Option<WebviewWindow<R>>) -> End {
        let mut sampler = match (self.open_sampler)() {
            Ok(sampler) => sampler,
            Err(error) => return self.fail(Error::Sampler(error)),
        };
        let mut cursor = Point { x: 0, y: 0 };

        loop {
            let started = Instant::now();
            let lens = match self.own(|session| session.end.take().ok_or(session.lens)) {
                Ok(end) => return end,
                Err(lens) => lens,
            };

            if let Ok(position) = sampler.get_cursor_position() {
                cursor = position;
            }

            match sampler.sample_grid(cursor.x, cursor.y, lens.sampled_grid_size()) {
                Ok(grid) => {
                    let half = grid.len() / 2;
                    let center = grid[half][half];
                    // Under the lock that records Select, so a frame sampled
                    // after the click can't replace the color it picked.
                    let ended = self.own(|session| {
                        let end = session.end.take();
                        if end.is_none() {
                            session.picked = Some(center.hex_string());
                        }
                        end
                    });
                    if let Some(end) = ended {
                        return end;
                    }

                    if magnifier.is_none() {
                        match magnifier::open(&self.app, label) {
                            Ok(window) => {
                                let (app, label) = (self.app.clone(), label.to_owned());
                                window.on_window_event(move |event| {
                                    if let tauri::WindowEvent::CloseRequested { .. } = event {
                                        app.hue_hunter().request_end(&label, End::Cancel);
                                    }
                                });
                                *magnifier = Some(window);
                            }
                            Err(error) => return self.fail(Error::Window(error)),
                        }
                    }

                    if let Some(window) = magnifier {
                        let name = self.color_name.as_ref().map(|name| name(center));
                        magnifier::render(window, cursor, lens, &grid, center, name.as_deref());
                    }
                }
                Err(error) if magnifier.is_none() => return self.fail(Error::Sampler(error)),
                Err(error) => eprintln!("[hue-hunter] could not sample the screen: {error}"),
            }

            if let Some(remaining) = FRAME.checked_sub(started.elapsed()) {
                std::thread::sleep(remaining);
            }
        }
    }

    /// Applies `change` to the pick whose window is `label`, if it is still
    /// the open one.
    fn update(&self, label: &str, change: impl FnOnce(&mut Session)) {
        if let Slot::Active(session) = &mut *self.slot.lock().unwrap() {
            if session.label == label {
                change(session);
            }
        }
    }

    fn request_end(&self, label: &str, end: End) {
        self.update(label, |session| {
            session.end.get_or_insert(end);
        });
    }

    fn handle(&self, label: &str, input: Input) {
        match input {
            Input::Select => self.request_end(label, End::Select),
            Input::Cancel => self.request_end(label, End::Cancel),
            Input::ZoomDiameter(delta) => self.update(label, |s| s.lens.zoom_diameter(delta)),
            Input::ZoomDensity(delta) => self.update(label, |s| s.lens.zoom_density(delta)),
        }
    }

    /// The magnifier can't always take keyboard focus, so Escape is a global
    /// shortcut while it is open, when the app has the global shortcut plugin.
    /// Returns whether this pick registered Escape, so it leaves an app's own
    /// Escape shortcut alone.
    fn listen_for_escape(&self, label: &str) -> bool {
        let Some(shortcuts) = self.app.try_state::<GlobalShortcut<R>>() else {
            return false;
        };
        let label = label.to_owned();
        let listening = shortcuts.on_shortcut(ESCAPE, move |app, _, event| {
            if event.state() == ShortcutState::Pressed {
                app.hue_hunter().request_end(&label, End::Cancel);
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
}
