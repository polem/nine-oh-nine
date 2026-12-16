mod audio;
mod operation;
mod panel;

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{App, Bounds, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;
use tr909::machine::Shared;
use tr909::memory::Memory;

fn main() {
    let path = memory_path();
    let saved = std::fs::read(&path).ok().and_then(|bytes| Memory::from_bytes(&bytes));
    let seed = saved.is_none();
    let shared = Arc::new(Shared::new(saved.unwrap_or_default()));
    load_deep_house_groove(&shared, seed);
    let _stream = audio::start(shared.clone());
    application().run(move |cx: &mut App| {
        keep_memory(shared.clone(), path, cx);
        cx.text_system()
            .add_fonts(vec![
                Cow::Borrowed(include_bytes!("../assets/fonts/TR-909.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../assets/fonts/DSEG7Classic-Bold.ttf").as_slice()),
            ])
            .expect("load panel fonts");
        let bounds = Bounds::centered(None, size(px(1440.), px(850.)), cx);
        let window = cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            |_, cx| cx.new(|cx| panel::Panel::new(shared, cx)),
        );
        #[cfg(feature = "screenshot")]
        if let Some(path) = std::env::var_os("TR909_SCREENSHOT") {
            cx.spawn(async move |cx| {
                let window = window.await.expect("open window");
                cx.background_executor().timer(std::time::Duration::from_millis(1500)).await;
                let image = window.update(cx, |_, window, _| window.render_to_image()).expect("window").expect("render");
                image.save(&path).expect("save screenshot");
                cx.update(|cx| cx.quit());
            })
            .detach();
            return;
        }
        cx.spawn(async move |_| window.await.map(|_| ())).detach_and_log_err(cx);
        cx.activate(true);
    });
}

/// A 90s New Jersey deep house groove at 122 BPM: four-on-the-floor kick, clap on 2 and 4,
/// off-beat open hats over sixteenth closed hats, syncopated rim shots and a low tom answer.
/// The groove is pattern 1 of group 1, bank I; its notes are written only into a fresh memory.
fn load_deep_house_groove(shared: &Shared, seed: bool) {
    const ROWS: [(usize, &str); 8] = [
        (0, "x...x...x...x..."),
        (6, "....x.......x..."),
        (7, "xx.xxx.xxx.xxx.x"),
        (8, "..x...x...x...x."),
        (5, "...x..x....x...."),
        (2, ".......x......x."),
        (3, "...............x"),
        (10, "x.x.x.x.x.x.x.x."),
    ];
    if seed {
        for (track, row) in ROWS {
            for (step, cell) in row.chars().enumerate() {
                if cell == 'x' {
                    shared.toggle_step(track, step);
                }
            }
        }
        for step in [4, 12] {
            shared.toggle_accent(step);
        }
    }
    shared.set_tempo(122.0);
    shared.set_total_accent(0.6);
    // BD tuned down with a long decay and softer attack, LT tuned down, ride pulled back.
    shared.set_knob(0, 0, 0.35);
    shared.set_knob(0, 2, 0.6);
    shared.set_knob(0, 3, 0.9);
    shared.set_knob(2, 0, 0.3);
    shared.set_knob(9, 0, 0.35);
    shared.set_running(true);
}

/// `$TR909_MEMORY`, else `~/.tr909/memory.bin`.
fn memory_path() -> PathBuf {
    std::env::var_os("TR909_MEMORY")
        .map(Into::into)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".tr909/memory.bin"))
}

/// Stands in for the battery backup: saves the memory after each change and at quit.
fn keep_memory(shared: Arc<Shared>, path: PathBuf, cx: &mut App) {
    let save = move |shared: &Shared| {
        if shared.memory().take_dirty() {
            let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&path, shared.memory().to_bytes()));
            if let Err(error) = written {
                eprintln!("memory: cannot save {}: {error}", path.display());
            }
        }
    };
    let on_quit = (shared.clone(), save.clone());
    cx.on_app_quit(move |_| {
        on_quit.1(&on_quit.0);
        async {}
    })
    .detach();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
            save(&shared);
        }
    })
    .detach();
}
