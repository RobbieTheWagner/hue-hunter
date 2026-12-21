use std::borrow::Cow;

use hue_hunter_sampler::types::{Color, Point};
use serde::Serialize;
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, PhysicalPosition, Runtime, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder,
};

use crate::lens::Lens;

pub const LABEL: &str = "hue-hunter";
pub const SCHEME: &str = "hue-hunter";

const INDEX: &[u8] = include_bytes!("../magnifier/index.html");
const SCRIPT: &[u8] = include_bytes!("../magnifier/magnifier.js");
const STYLES: &[u8] = include_bytes!("../magnifier/magnifier.css");

/// What the magnifier page reports, as the path it requests under `/input/`.
#[derive(Debug, PartialEq, Eq)]
pub enum Input {
    Select,
    Cancel,
    ZoomDiameter(i32),
    ZoomDensity(i32),
}

impl Input {
    fn parse(path: &str) -> Option<Input> {
        let (name, delta) = path.split_once('/').unwrap_or((path, ""));
        match name {
            "select" => Some(Input::Select),
            "cancel" => Some(Input::Cancel),
            "zoom-diameter" => delta.parse().ok().map(Input::ZoomDiameter),
            "zoom-density" => delta.parse().ok().map(Input::ZoomDensity),
            _ => None,
        }
    }
}

/// Serves the magnifier page, and hands what it reports to `on_input`. The
/// page talks to the plugin only through this scheme, so the app needs no
/// command or capability for it.
pub fn serve(
    request: &Request<Vec<u8>>,
    on_input: impl FnOnce(Input),
) -> Response<Cow<'static, [u8]>> {
    let path = request.uri().path();
    eprintln!(
        "[hue-hunter debug] serve {} {}",
        request.method(),
        request.uri()
    );
    if let Some(input) = path.strip_prefix("/input/") {
        return match Input::parse(input) {
            Some(input) => {
                on_input(input);
                respond(StatusCode::NO_CONTENT, "text/plain", &[])
            }
            None => respond(StatusCode::BAD_REQUEST, "text/plain", &[]),
        };
    }

    match path {
        "/" | "/index.html" => respond(StatusCode::OK, "text/html", INDEX),
        "/magnifier.js" => respond(StatusCode::OK, "text/javascript", SCRIPT),
        "/magnifier.css" => respond(StatusCode::OK, "text/css", STYLES),
        _ => respond(StatusCode::NOT_FOUND, "text/plain", &[]),
    }
}

fn respond(status: StatusCode, mime: &str, body: &'static [u8]) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        // WebKit treats a custom scheme's module scripts as cross-origin, and
        // won't run them without this.
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(Cow::Borrowed(body))
        .expect("a static response is valid")
}

/// Windows serves custom schemes from `http://<scheme>.localhost`.
fn page_url() -> tauri::Url {
    let url = if cfg!(windows) {
        format!("http://{SCHEME}.localhost/index.html")
    } else {
        format!("{SCHEME}://localhost/index.html")
    };
    url.parse().expect("the magnifier URL is valid")
}

/// Opens the full-screen magnifier over the monitor under the cursor.
pub fn open<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<WebviewWindow<R>> {
    let cursor = app.cursor_position()?;
    let monitor = app
        .monitor_from_point(cursor.x, cursor.y)?
        .or(app.primary_monitor()?)
        .ok_or(tauri::Error::WindowNotFound)?;
    let scale = monitor.scale_factor();
    let position: LogicalPosition<f64> = monitor.position().to_logical(scale);
    let size: LogicalSize<f64> = monitor.size().to_logical(scale);

    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::CustomProtocol(page_url()))
        .title("Color Picker")
        .position(position.x, position.y)
        .inner_size(size.width, size.height)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .content_protected(true)
        .visible_on_all_workspaces(true)
        .focused(true)
        .build()?;
    #[cfg(target_os = "macos")]
    cover_menu_bar(&window);

    Ok(window)
}

/// Raises the magnifier over the menu bar and the Dock, which `always_on_top`
/// stays under, so every pixel on screen can be picked.
#[cfg(target_os = "macos")]
fn cover_menu_bar<R: Runtime>(window: &WebviewWindow<R>) {
    /// NSScreenSaverWindowLevel.
    const SCREEN_SAVER_LEVEL: isize = 1000;

    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        if let Ok(ns_window) = target.ns_window() {
            let ns_window = ns_window.cast::<objc2::runtime::AnyObject>();
            // SAFETY: ns_window is this window's live NSWindow, on the main thread.
            unsafe {
                let _: () = objc2::msg_send![ns_window, setLevel: SCREEN_SAVER_LEVEL];
            }
        }
    });
}

#[derive(Serialize)]
struct Position {
    x: f64,
    y: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PixelGrid<'a> {
    center_color: Color,
    color_name: Option<&'a str>,
    pixels: &'a [Vec<Color>],
    diameter: u32,
    grid_size: usize,
    square_size: u32,
}

/// Draws one sampled frame in the magnifier, if it is open.
pub fn render<R: Runtime>(
    app: &AppHandle<R>,
    cursor: Point,
    lens: Lens,
    grid: &[Vec<Color>],
    center: Color,
    color_name: Option<&str>,
) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0);
    let origin = window.outer_position().unwrap_or_default();

    let (x, y) = page_cursor(physical_cursor(&window, cursor, scale), origin, scale);
    let pixels = PixelGrid {
        center_color: center,
        color_name,
        pixels: grid,
        diameter: lens.diameter,
        grid_size: lens.grid_size(),
        square_size: lens.square_size,
    };

    if let (Ok(position), Ok(pixels)) = (
        serde_json::to_string(&Position { x, y }),
        serde_json::to_string(&pixels),
    ) {
        static FRAMES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        if FRAMES.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 30 {
            eprintln!("[hue-hunter debug] first frame, url {:?}", window.url());
            let _ = window.eval("fetch('input/debug-' + (typeof window.__hueHunter) + '-' + document.readyState, {method: 'POST'}).catch(e => document.title = String(e))");
            let _ = window.eval("['mousemove','mousedown','click','keydown'].forEach(t => document.addEventListener(t, () => fetch('input/debug-' + t, {method: 'POST'}), {once: true}))");
        }
        let _ = window.eval(format!("window.__hueHunter?.frame({position}, {pixels})"));
    }
}

/// The cursor in the page's logical pixels, measured from the window's
/// top-left corner in physical pixels first. Absolute logical coordinates
/// don't line up across monitors with different scales on Windows or X11.
fn page_cursor(cursor: (f64, f64), origin: PhysicalPosition<i32>, scale: f64) -> (f64, f64) {
    (
        (cursor.0 - f64::from(origin.x)) / scale,
        (cursor.1 - f64::from(origin.y)) / scale,
    )
}

/// The cursor in physical desktop pixels. X11 samplers already report them.
/// macOS reports points, which the window's scale converts. The Windows
/// sampler divides by the system DPI scale, which is wrong on a monitor with
/// another scale, so the window asks the OS instead.
fn physical_cursor<R: Runtime>(window: &WebviewWindow<R>, cursor: Point, scale: f64) -> (f64, f64) {
    let sampled = (f64::from(cursor.x), f64::from(cursor.y));
    if cfg!(target_os = "macos") {
        (sampled.0 * scale, sampled.1 * scale)
    } else if cfg!(windows) {
        window
            .cursor_position()
            .map(|p| (p.x, p.y))
            .unwrap_or(sampled)
    } else {
        let _ = window;
        sampled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(path: &str) -> Response<Cow<'static, [u8]>> {
        let request = Request::get(format!("{SCHEME}://localhost{path}"))
            .body(Vec::new())
            .unwrap();
        serve(&request, |input| panic!("unexpected input {input:?}"))
    }

    #[test]
    fn parses_what_the_page_reports() {
        assert_eq!(Input::parse("select"), Some(Input::Select));
        assert_eq!(Input::parse("cancel"), Some(Input::Cancel));
        assert_eq!(
            Input::parse("zoom-diameter/-1"),
            Some(Input::ZoomDiameter(-1))
        );
        assert_eq!(Input::parse("zoom-density/2"), Some(Input::ZoomDensity(2)));
        assert_eq!(Input::parse("zoom-density/x"), None);
        assert_eq!(Input::parse("explode"), None);
    }

    #[test]
    fn hands_input_to_the_picker() {
        let request = Request::post(format!("{SCHEME}://localhost/input/zoom-diameter/1"))
            .body(Vec::new())
            .unwrap();
        let mut received = None;
        let response = serve(&request, |input| received = Some(input));
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(received, Some(Input::ZoomDiameter(1)));
    }

    #[test]
    fn serves_every_file_the_page_loads() {
        let index = get("/index.html");
        assert_eq!(index.status(), StatusCode::OK);
        let html = String::from_utf8_lossy(index.body());
        assert!(
            html.contains("./magnifier.js"),
            "index.html loads magnifier.js"
        );
        assert!(
            html.contains("./magnifier.css"),
            "index.html loads magnifier.css"
        );

        for path in ["/magnifier.js", "/magnifier.css"] {
            let response = get(path);
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert!(!response.body().is_empty(), "{path} is not empty");
        }
        assert_eq!(get("/missing.js").status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn page_cursor_is_logical_within_the_window() {
        // A 200% monitor to the right of a 1920px-wide 100% one.
        let origin = PhysicalPosition::new(1920, 0);
        assert_eq!(page_cursor((2000.0, 600.0), origin, 2.0), (40.0, 300.0));
        assert_eq!(
            page_cursor((100.0, 50.0), PhysicalPosition::new(0, 0), 1.0),
            (100.0, 50.0)
        );
    }
}
