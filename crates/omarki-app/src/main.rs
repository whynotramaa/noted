mod ds;

use gpui::{App, Bounds, Context, Window, WindowBounds, WindowOptions, div, prelude::*, px, size};
use gpui_platform::application;

struct Studio;

impl Render for Studio {
    fn render(&mut self, _w: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let t = ds::tokens::Theme::new(ds::tokens::Mode::Dark);
        div()
            .size_full()
            .bg(t.color("bg-app"))
            .flex()
            .items_center()
            .justify_center()
            .text_color(t.color("text-primary"))
            .child("Omarki Studio")
    }
}

fn main() {
    env_logger::init();
    application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(|_| Studio),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
