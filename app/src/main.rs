mod audio;
mod control;
mod midi;
mod panel;

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    App, Bounds, KeyBinding, Menu, MenuItem, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, actions, prelude::*, px, size,
};
use gpui_platform::application;
use tr909::machine::{Selection, Shared};
use tr909::memory::Memory;

actions!(tr909, [Quit]);

fn main() {
    let path = memory_path();
    let saved = std::fs::read(&path).ok().and_then(|bytes| Memory::from_bytes(&bytes));
    let seed = saved.is_none();
    let shared = Arc::new(Shared::new(saved.unwrap_or_default()));
    // Patterns I-1 and I-2. Tempo, total accent and knobs are panel settings on the 909, not pattern data,
    // so only those of the groove that starts playing are applied.
    shared.select(Selection { first: 0, last: 0, ..Selection::default() });
    load_deep_house_groove(&shared, seed, false);
    shared.select(Selection { first: 1, last: 1, ..Selection::default() });
    load_detroit_techno_groove(&shared, seed, true);
    let (_midi, queues) = midi::open(&shared);
    let _stream = audio::start(shared.clone(), queues);
    control::listen(shared.clone());
    application().with_quit_mode(QuitMode::LastWindowClosed).run(move |cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.set_menus([Menu::new("nine-oh-nine").items([MenuItem::action("Quit nine-oh-nine", Quit)])]);
        keep_memory(shared.clone(), path, cx);
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions { title: Some("nine-oh-nine".into()), ..Default::default() }),
                ..Default::default()
            },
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
fn load_deep_house_groove(shared: &Shared, seed: bool, play: bool) {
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
        write_groove(shared, &ROWS, &[4, 12]);
    }
    if play {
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
}

/// A 90s Detroit techno groove at 138 BPM: driving kick, sixteenth hats with off-beat accents,
/// a 3-3-3-3-2-2 rim shot figure against high, short toms.
fn load_detroit_techno_groove(shared: &Shared, seed: bool, play: bool) {
    const ROWS: [(usize, &str); 7] = [
        (0, "x...x...x...x..."),
        (6, "....x.......x..."),
        (7, "xx.xxx.xxx.xxx.x"),
        (8, "..x...x...x...x."),
        (5, "x..x..x..x..x.x."),
        (2, "......x.......x."),
        (4, "...x.......x...."),
    ];
    if seed {
        write_groove(shared, &ROWS, &[2, 6, 10, 14]);
    }
    if play {
        shared.set_tempo(138.0);
        shared.set_total_accent(0.8);
        shared.set_knob(0, 0, 0.55);
        shared.set_knob(0, 2, 1.0);
        shared.set_knob(0, 3, 0.45);
        shared.set_knob(2, 0, 0.7);
        shared.set_knob(2, 2, 0.3);
        shared.set_knob(4, 0, 0.75);
        shared.set_knob(4, 2, 0.3);
        shared.set_knob(7, 1, 0.3);
        shared.set_knob(7, 2, 0.35);
        shared.set_running(true);
    }
}

/// Writes rows and total accents into the selected pattern.
fn write_groove(shared: &Shared, rows: &[(usize, &str)], accents: &[usize]) {
    for &(track, row) in rows {
        for (step, cell) in row.chars().enumerate() {
            if cell == 'x' {
                shared.toggle_step(track, step);
            }
        }
    }
    for &step in accents {
        shared.toggle_accent(step);
    }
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
