#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod i18n;
mod icons;
mod theme;
mod views;

use app::OxideApp;
use iced::Size;

fn main() -> iced::Result {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,wgpu=warn,iced=warn")),
        )
        .try_init();

    iced::application(OxideApp::boot, OxideApp::update, OxideApp::view)
        .title(OxideApp::title)
        .theme(OxideApp::theme)
        .subscription(OxideApp::subscription)
        .window(iced::window::Settings {
            size: Size::new(1240.0, 780.0),
            min_size: Some(Size::new(960.0, 620.0)),
            ..Default::default()
        })
        .run()
}
