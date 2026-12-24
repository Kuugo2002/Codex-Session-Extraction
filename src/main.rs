#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browser;
mod library;
mod remote;
mod session;
mod ui;

use gpui_kit::{AppContext, QuitMode, WindowBounds, WindowOptions, component::TitleBar, px, size};

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx| {
            gpui_kit::init(cx);
            gpui_kit::component::set_locale("zh-CN");
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(1140.), px(760.)), cx)),
                window_min_size: Some(size(px(800.), px(560.))),
                app_id: Some(env!("CARGO_PKG_NAME").into()),
                #[cfg(target_os = "linux")]
                window_decorations: Some(gpui_kit::WindowDecorations::Client),
                ..TitleBar::window_options()
            };
            let opening = gpui_kit::open_window(options, cx, |window, cx| {
                window.set_window_title("Codex 会话提取器");
                cx.new(|cx| ui::Extractor::new(window, cx))
            });
            cx.spawn(async move |cx| {
                if let Err(error) = opening.await {
                    eprintln!("无法启动 Codex 会话提取器：{error}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}
