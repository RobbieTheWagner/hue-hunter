use tauri_plugin_hue_hunter::HueHunterExt;

/// Opens the picker, prints what it returns, and exits. Exits with 0 only
/// when a color was picked, so CI can click the magnifier and check it.
fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(
            tauri_plugin_hue_hunter::Builder::new()
                .color_name(|color| format!("rgb({}, {}, {})", color.r, color.g, color.b))
                .build(),
        )
        // CI waits for this line before it clicks the magnifier.
        .on_page_load(|webview, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                println!("loaded {}", webview.label());
            }
        })
        .setup(|app| {
            let handle = app.handle().clone();
            app.hue_hunter().pick(move |picked| {
                println!("picked: {picked:?}");
                handle.exit(if matches!(picked, Ok(Some(_))) { 0 } else { 1 });
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the example");
}
