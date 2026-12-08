//! Minimalist monochrome hairline SVG icons (strictly single-color, zero colorful glyphs or emojis).

use iced::widget::svg;
use iced::{Color, Element, Length};

const BRAND_MARK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2.5 20.5 7.4v9.2L12 21.5 3.5 16.6V7.4z"/><path d="M12 21.5V12"/><path d="M20.5 7.4 12 12 3.5 7.4"/></svg>"##;

const ICON_INSTANCES: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><rect x="3.5" y="3.5" width="7" height="7" rx="1.5"/><rect x="13.5" y="3.5" width="7" height="7" rx="1.5"/><rect x="3.5" y="13.5" width="7" height="7" rx="1.5"/><rect x="13.5" y="13.5" width="7" height="7" rx="1.5"/></svg>"##;

const ICON_MODRINTH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3 20 7.5v9L12 21l-8-4.5v-9z"/><path d="M12 12 20 7.5"/><path d="M12 12v9"/><path d="M12 12 4 7.5"/></svg>"##;

const ICON_AUTOMATION: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><polyline points="8 6 3 12 8 18"/><polyline points="16 6 21 12 16 18"/><line x1="14" y1="4" x2="10" y2="20"/></svg>"##;

const ICON_ACCOUNTS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="8" r="4"/><path d="M4.5 20a7.5 7.5 0 0 1 15 0"/></svg>"##;

const ICON_CONSOLE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2.5"/><polyline points="7.5 9.5 10.5 12 7.5 14.5"/><line x1="12.5" y1="14.5" x2="16.5" y2="14.5"/></svg>"##;

const ICON_SETTINGS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><line x1="4" y1="6.5" x2="20" y2="6.5"/><circle cx="9" cy="6.5" r="2.2"/><line x1="4" y1="12" x2="20" y2="12"/><circle cx="15" cy="12" r="2.2"/><line x1="4" y1="17.5" x2="20" y2="17.5"/><circle cx="10" cy="17.5" r="2.2"/></svg>"##;

#[derive(Debug, Clone, Copy)]
pub enum MonoIcon {
    Brand,
    Instances,
    Modrinth,
    Automation,
    Accounts,
    Console,
    Settings,
}

impl MonoIcon {
    fn bytes(self) -> &'static [u8] {
        match self {
            MonoIcon::Brand => BRAND_MARK,
            MonoIcon::Instances => ICON_INSTANCES,
            MonoIcon::Modrinth => ICON_MODRINTH,
            MonoIcon::Automation => ICON_AUTOMATION,
            MonoIcon::Accounts => ICON_ACCOUNTS,
            MonoIcon::Console => ICON_CONSOLE,
            MonoIcon::Settings => ICON_SETTINGS,
        }
    }
}

/// Render a crisp monochrome SVG icon tinted strictly with `color`.
pub fn render<'a, M: 'a>(icon: MonoIcon, size: f32, color: Color) -> Element<'a, M> {
    svg(svg::Handle::from_memory(icon.bytes()))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}
