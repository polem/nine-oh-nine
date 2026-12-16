mod audio;
mod control;
mod panel;

use std::borrow::Cow;
use std::sync::Arc;

use gpui::{App, Bounds, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;
use tr909::machine::Shared;

fn main() {
    let shared = Arc::new(Shared::default());
    load_detroit_techno_groove(&shared);
    let _stream = audio::start(shared.clone());
    control::listen(shared.clone());
    application().run(move |cx: &mut App| {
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
fn load_deep_house_groove(shared: &Shared) {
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

/// A 90s Detroit techno groove at 138 BPM: driving kick, sixteenth hats with off-beat accents,
/// a 3-3-3-3-2-2 rim shot figure against high, short toms.
fn load_detroit_techno_groove(shared: &Shared) {
    const ROWS: [(usize, &str); 7] = [
        (0, "x...x...x...x..."),
        (6, "....x.......x..."),
        (7, "xx.xxx.xxx.xxx.x"),
        (8, "..x...x...x...x."),
        (5, "x..x..x..x..x.x."),
        (2, "......x.......x."),
        (4, "...x.......x...."),
    ];
    for (track, row) in ROWS {
        for (step, cell) in row.chars().enumerate() {
            if cell == 'x' {
                shared.toggle_step(track, step);
            }
        }
    }
    for step in [2, 6, 10, 14] {
        shared.toggle_accent(step);
    }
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
