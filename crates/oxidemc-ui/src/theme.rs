use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Theme};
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
            // Neutral Graphite / Zinc dark theme — restrained, crisp, high-contrast
            ThemeMode::Dark => Self {
                bg: Color::from_rgb8(16, 17, 20),
                sidebar: Color::from_rgb8(20, 22, 26),
                card: Color::from_rgb8(24, 26, 31),
                card_alt: Color::from_rgb8(31, 34, 41),
                border: Color::from_rgb8(44, 48, 58),
                text: Color::from_rgb8(236, 238, 242),
                text_muted: Color::from_rgb8(139, 145, 158),
                accent: Color::from_rgb8(22, 163, 74),
                accent_hover: Color::from_rgb8(21, 128, 61),
                info: Color::from_rgb8(148, 163, 184),
                warn: Color::from_rgb8(217, 119, 6),
                danger: Color::from_rgb8(220, 38, 38),
                danger_hover: Color::from_rgb8(185, 28, 28),
                on_accent: Color::from_rgb8(255, 255, 255),
            },
            ThemeMode::Light => Self {
                bg: Color::from_rgb8(250, 250, 251),
                sidebar: Color::from_rgb8(243, 244, 246),
                card: Color::from_rgb8(255, 255, 255),
                card_alt: Color::from_rgb8(245, 246, 248),
                border: Color::from_rgb8(226, 229, 234),
                text: Color::from_rgb8(17, 24, 39),
                text_muted: Color::from_rgb8(107, 114, 128),
                accent: Color::from_rgb8(21, 128, 61),
                accent_hover: Color::from_rgb8(22, 101, 52),
                info: Color::from_rgb8(75, 85, 99),
                warn: Color::from_rgb8(180, 83, 9),
                danger: Color::from_rgb8(185, 28, 28),
                danger_hover: Color::from_rgb8(153, 27, 27),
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
            radius: 8.0.into(),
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
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn tag_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.card_alt)),
        text_color: Some(p.text_muted),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: 4.0.into(),
        },
        ..Default::default()
    }
}

pub fn badge_style(bg: Color, text: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        text_color: Some(text),
        border: Border {
            color: Color::from_rgba(text.r, text.g, text.b, 0.25),
            width: 1.0,
            radius: 4.0.into(),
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
                radius: 6.0.into(),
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
                radius: 6.0.into(),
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
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn nav_button(p: Palette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, text_color, border_color) = if active {
            (p.card_alt, p.text, p.border)
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            (
                Color::from_rgba(p.text.r, p.text.g, p.text.b, 0.05),
                p.text,
                Color::TRANSPARENT,
            )
        } else {
            (Color::TRANSPARENT, p.text_muted, Color::TRANSPARENT)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn input_style(p: Palette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let border_color = match status {
            text_input::Status::Focused { .. } => p.accent,
            text_input::Status::Hovered => p.text_muted,
            _ => p.border,
        };
        text_input::Style {
            background: Background::Color(p.card_alt),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 6.0.into(),
            },
            icon: p.text_muted,
            placeholder: p.text_muted,
            value: p.text,
            selection: Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.30),
        }
    }
}
