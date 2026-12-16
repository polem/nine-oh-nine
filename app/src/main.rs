mod audio;
mod panel;

use std::borrow::Cow;
use std::sync::Arc;

use gpui::{App, Bounds, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;
use tr909::machine::Shared;

fn main() {
    let shared = Arc::new(Shared::default());
    for step in [0, 4, 8, 12] {
        shared.toggle_step(0, step);
    }
    let _stream = audio::start(shared.clone());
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
