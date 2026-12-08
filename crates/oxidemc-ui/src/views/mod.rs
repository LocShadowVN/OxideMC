pub mod accounts;
pub mod automation;
pub mod console;
pub mod instances;
pub mod modrinth;
pub mod settings;
pub mod sidebar;

use crate::theme::Palette;
use iced::widget::container;
use iced::{Color, Element, Length};

pub fn divider<'a, M: 'a>(p: Palette) -> Element<'a, M> {
    container("")
        .width(Length::Fill)
        .height(1)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(p.border_subtle)),
            ..Default::default()
        })
        .into()
}

pub fn format_downloads(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

pub fn format_bytes(n: u64) -> String {
    if n >= 1024 * 1024 {
        format!("{:.2} MB", n as f64 / (1024.0 * 1024.0))
    } else if n >= 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{n} B")
    }
}

pub fn pill<'a, M: 'a>(label: impl Into<String>, bg: Color, fg: Color) -> Element<'a, M> {
    container(iced::widget::text(label.into()).size(11).color(fg))
        .padding([3, 8])
        .style(crate::theme::badge_style(bg, fg))
        .into()
}

pub fn neutral_tag<'a, M: 'a>(label: impl Into<String>, p: Palette) -> Element<'a, M> {
    container(
        iced::widget::text(label.into())
            .size(11)
            .color(p.text_muted),
    )
    .padding([3, 8])
    .style(crate::theme::tag_style(p))
    .into()
}
