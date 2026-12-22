//! The pick lifecycle against Tauri's mock runtime and a fake screen that
//! the test steps one sample at a time, so each race happens on purpose.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hue_hunter_sampler::types::{Color, PixelSampler, Point};
use tauri::test::{mock_builder, mock_context, noop_assets, MockRuntime};
use tauri::{App, Manager};

use super::{Builder, Error, HueHunterExt, Input, Picked, Slot};

const RED: Color = Color::new(255, 0, 0);
const BLUE: Color = Color::new(0, 0, 255);
const WAIT: Duration = Duration::from_secs(5);

/// What the fake screen does next: open or sample successfully, or fail.
type Step = Result<Color, String>;

struct Screen {
    app: App<MockRuntime>,
    /// Signals each time the pick thread blocks waiting for a step.
    waiting: Receiver<()>,
    steps: Sender<Step>,
    picked: Receiver<Picked>,
    done: Sender<Picked>,
}

struct FakeSampler {
    waiting: Sender<()>,
    steps: Arc<Mutex<Receiver<Step>>>,
}

impl FakeSampler {
    fn next(&self) -> Step {
        self.waiting.send(()).unwrap();
        self.steps.lock().unwrap().recv().unwrap()
    }
}

impl PixelSampler for FakeSampler {
    fn get_cursor_position(&self) -> Result<Point, String> {
        Ok(Point { x: 0, y: 0 })
    }

    fn sample_grid(&mut self, _: i32, _: i32, size: usize) -> Result<Vec<Vec<Color>>, String> {
        self.next().map(|color| vec![vec![color; size]; size])
    }
}

impl Screen {
    fn new() -> Self {
        Self::with(Builder::new())
    }

    fn with(builder: Builder) -> Self {
        let (waiting_tx, waiting) = channel();
        let (steps, steps_rx) = channel();
        let steps_rx = Arc::new(Mutex::new(steps_rx));
        let (done, picked) = channel();

        let plugin = builder
            .sampler(move || {
                let sampler = FakeSampler {
                    waiting: waiting_tx.clone(),
                    steps: steps_rx.clone(),
                };
                sampler.next()?;
                Ok(Box::new(sampler) as Box<dyn PixelSampler>)
            })
            .build();
        let app = mock_builder()
            .plugin(plugin)
            .build(mock_context(noop_assets()))
            .unwrap();

        Screen {
            app,
            waiting,
            steps,
            picked,
            done,
        }
    }

    fn pick(&self) -> bool {
        let done = self.done.clone();
        self.app
            .hue_hunter()
            .pick(move |picked| done.send(picked).unwrap())
    }

    /// Waits until the pick thread is blocked on the screen, then lets it go.
    fn step(&self, step: Step) {
        self.wait();
        self.steps.send(step).unwrap();
    }

    fn wait(&self) {
        self.waiting
            .recv_timeout(WAIT)
            .expect("the pick thread asks the screen");
    }

    fn picked(&self) -> Picked {
        self.picked.recv_timeout(WAIT).expect("the pick finishes")
    }

    fn label(&self) -> String {
        match &*self.app.hue_hunter().slot.lock().unwrap() {
            Slot::Active(session) => session.label.clone(),
            Slot::Idle => panic!("no pick is open"),
        }
    }

    fn input(&self, label: &str, input: Input) {
        self.app.hue_hunter().handle(label, input);
    }

    fn magnifier_open(&self) -> bool {
        self.app.get_webview_window(&self.label()).is_some()
    }
}

#[test]
fn clicking_picks_the_color_under_the_cursor() {
    let screen = Screen::new();
    assert!(screen.pick());
    screen.step(Ok(RED));
    screen.step(Ok(RED));
    screen.wait();
    assert!(screen.magnifier_open());

    screen.input(&screen.label(), Input::Select);
    screen.steps.send(Ok(RED)).unwrap();

    assert_eq!(screen.picked().unwrap(), Some("#FF0000".into()));
    assert!(!screen.app.hue_hunter().is_picking());
}

#[test]
fn a_frame_sampled_after_the_click_does_not_change_the_color() {
    let screen = Screen::new();
    screen.pick();
    screen.step(Ok(RED));
    screen.step(Ok(RED));

    // The next frame is being sampled when the click arrives.
    screen.wait();
    screen.input(&screen.label(), Input::Select);
    screen.steps.send(Ok(BLUE)).unwrap();

    assert_eq!(screen.picked().unwrap(), Some("#FF0000".into()));
}

#[test]
fn cancelling_closes_without_a_color() {
    let screen = Screen::new();
    screen.pick();
    screen.step(Ok(RED));
    screen.step(Ok(RED));
    screen.wait();

    screen.app.hue_hunter().cancel();
    screen.steps.send(Ok(RED)).unwrap();

    assert_eq!(screen.picked().unwrap(), None);
}

#[test]
fn a_cancel_during_startup_wins_over_a_later_failure() {
    let screen = Screen::new();
    screen.pick();

    // Startup is waiting, as it does on the screen recording prompt.
    screen.wait();
    screen.app.hue_hunter().cancel();
    screen.steps.send(Err("permission denied".into())).unwrap();

    assert_eq!(screen.picked().unwrap(), None);
}

#[test]
fn a_startup_failure_is_reported() {
    let screen = Screen::new();
    screen.pick();
    screen.step(Err("permission denied".into()));

    assert!(matches!(screen.picked(), Err(Error::Sampler(error)) if error == "permission denied"));
}

#[test]
fn input_from_another_window_is_ignored() {
    let screen = Screen::new();
    screen.pick();
    screen.step(Ok(RED));
    screen.step(Ok(RED));
    screen.wait();

    screen.input("hue-hunter-99", Input::Select);
    screen.input(&screen.label(), Input::Cancel);
    screen.steps.send(Ok(RED)).unwrap();

    assert_eq!(screen.picked().unwrap(), None);
}

#[test]
fn a_new_pick_waits_until_the_last_one_has_cleaned_up() {
    let screen = Screen::new();
    screen.pick();
    screen.step(Ok(RED));
    screen.step(Ok(RED));
    screen.wait();
    let first = screen.label();

    screen.app.hue_hunter().cancel();
    assert!(!screen.pick(), "the cancelled pick is still sampling");

    screen.steps.send(Ok(RED)).unwrap();
    assert_eq!(screen.picked().unwrap(), None);

    assert!(screen.pick());
    assert_ne!(screen.label(), first);
}

#[test]
fn a_panic_ends_the_pick_and_frees_it_for_the_next_one() {
    let screen = Screen::with(Builder::new().color_name(|_| panic!("no name")));
    screen.pick();
    screen.step(Ok(RED));
    screen.step(Ok(RED));

    assert!(matches!(screen.picked(), Err(Error::Panicked)));
    assert!(screen.pick());
}
