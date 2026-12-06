use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};
use oxidemc_core::config::ThemeMode;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub sidebar: Color,
    pub card: Color,
    pub card_alt: Color,
    pub border: Color,
    pub text: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub info: Color,
    pub warn: Color,
    pub danger: Color,
    pub danger_hover: Color,
    pub on_accent: Color,
}

impl Palette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self {
                bg: Color::from_rgb8(13, 17, 23),
                sidebar: Color::from_rgb8(19, 25, 35),
                card: Color::from_rgb8(24, 32, 46),
                card_alt: Color::from_rgb8(31, 41, 58),
                border: Color::from_rgb8(46, 59, 82),
                text: Color::from_rgb8(241, 245, 249),
                text_muted: Color::from_rgb8(148, 163, 184),
                accent: Color::from_rgb8(34, 197, 94),
                accent_hover: Color::from_rgb8(22, 163, 74),
                info: Color::from_rgb8(56, 189, 248),
                warn: Color::from_rgb8(245, 158, 11),
                danger: Color::from_rgb8(239, 68, 68),
                danger_hover: Color::from_rgb8(220, 38, 38),
                on_accent: Color::from_rgb8(8, 20, 12),
            },
            ThemeMode::Light => Self {
                bg: Color::from_rgb8(244, 247, 251),
                sidebar: Color::from_rgb8(232, 238, 246),
                card: Color::from_rgb8(255, 255, 255),
                card_alt: Color::from_rgb8(241, 245, 249),
                border: Color::from_rgb8(203, 213, 225),
                text: Color::from_rgb8(15, 23, 42),
                text_muted: Color::from_rgb8(100, 116, 139),
                accent: Color::from_rgb8(22, 163, 74),
                accent_hover: Color::from_rgb8(21, 128, 61),
                info: Color::from_rgb8(2, 132, 199),
                warn: Color::from_rgb8(217, 119, 6),
                danger: Color::from_rgb8(220, 38, 38),
                danger_hover: Color::from_rgb8(185, 28, 28),
                on_accent: Color::from_rgb8(255, 255, 255),
            },
        }
    }
}

pub fn iced_theme(mode: ThemeMode) -> Theme {
    match mode {
        ThemeMode::Dark => Theme::Dark,
        ThemeMode::Light => Theme::Light,
    }
}

pub fn page_bg(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.bg)),
        text_color: Some(p.text),
        ..Default::default()
    }
}

pub fn sidebar_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.sidebar)),
        text_color: Some(p.text),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn card_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.card)),
        text_color: Some(p.text),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.16),
            offset: Vector::new(0.0, 2.0),
            blur_radius: 8.0,
        },
        ..Default::default()
    }
}

pub fn subtle_box(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.card_alt)),
        text_color: Some(p.text),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn badge_style(bg: Color, text: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        text_color: Some(text),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn primary_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => p.accent_hover,
            button::Status::Disabled => p.border,
            _ => p.accent,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: p.on_accent,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn secondary_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => p.border,
            _ => p.card_alt,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: p.text,
            border: Border {
                color: p.border,
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn danger_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => p.danger_hover,
            _ => p.danger,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: Color::WHITE,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn nav_button(p: Palette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, text_color) = if active {
            (
                Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.18),
                p.accent,
            )
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            (p.card_alt, p.text)
        } else {
            (Color::TRANSPARENT, p.text_muted)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: if active {
                    Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.45)
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn input_style(p: Palette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let border_color = match status {
            text_input::Status::Focused { .. } => p.accent,
            text_input::Status::Hovered => p.info,
            _ => p.border,
        };
        text_input::Style {
            background: Background::Color(p.card_alt),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 8.0.into(),
            },
            icon: p.text_muted,
            placeholder: p.text_muted,
            value: p.text,
            selection: Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.35),
        }
    }
}
