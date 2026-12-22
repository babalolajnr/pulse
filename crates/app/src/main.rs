use gpui_kit::{
    AppContext as _, Bounds, TaskExt as _, WindowBounds, WindowOptions, application, assets, init,
    open_window, px, size,
};
use pulse_app::actions::register_keybindings;
use pulse_app::state::HttpEngineGlobal;
use pulse_app::ui::WorkspaceView;
use pulse_core::HttpEngine;

fn main() {
    let engine = HttpEngine::new().expect("failed to initialize HTTP engine");

    application().with_assets(assets::Assets).run(move |cx| {
        init(cx);
        register_keybindings(cx);
        cx.set_global(HttpEngineGlobal { engine });

        let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..WindowOptions::default()
        };

        open_window(options, cx, |window, cx| {
            window.set_window_title("Pulse — HTTP API Client");
            cx.new(|cx| WorkspaceView::new(window, cx))
        })
        .detach_and_log_err(cx);
    });
}
