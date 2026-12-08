use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};
use oxidemc_core::config::ThemeMode;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub sidebar: Color,
    pub card: Color,
    pub card_alt: Color,
    pub surface_hover: Color,
    pub console_bg: Color,
    pub border: Color,
    pub border_subtle: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_soft: Color,
    pub info: Color,
    pub warn: Color,
    pub danger: Color,
    pub danger_hover: Color,
    pub on_accent: Color,
    pub shadow_color: Color,
}

impl Palette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            // Obsidian Graphite — calm, layered, high-legibility dark surface system
            ThemeMode::Dark => Self {
                bg: Color::from_rgb8(13, 14, 17),
                sidebar: Color::from_rgb8(17, 18, 22),
                card: Color::from_rgb8(21, 23, 28),
                card_alt: Color::from_rgb8(27, 30, 37),
                surface_hover: Color::from_rgb8(34, 38, 47),
                console_bg: Color::from_rgb8(11, 12, 15),
                border: Color::from_rgb8(45, 50, 61),
                border_subtle: Color::from_rgb8(33, 37, 45),
                text: Color::from_rgb8(238, 240, 245),
                text_secondary: Color::from_rgb8(184, 190, 203),
                text_muted: Color::from_rgb8(124, 131, 146),
                accent: Color::from_rgb8(22, 163, 74),
                accent_hover: Color::from_rgb8(28, 182, 85),
                accent_soft: Color::from_rgba(22.0 / 255.0, 163.0 / 255.0, 74.0 / 255.0, 0.14),
                info: Color::from_rgb8(156, 168, 186),
                warn: Color::from_rgb8(217, 146, 26),
                danger: Color::from_rgb8(220, 62, 62),
                danger_hover: Color::from_rgb8(192, 42, 42),
                on_accent: Color::from_rgb8(255, 255, 255),
                shadow_color: Color::from_rgba(0.0, 0.0, 0.0, 0.28),
            },
            // Porcelain Neutral — crisp daylight surfaces with gentle elevation
            ThemeMode::Light => Self {
                bg: Color::from_rgb8(246, 247, 249),
                sidebar: Color::from_rgb8(239, 241, 245),
                card: Color::from_rgb8(255, 255, 255),
                card_alt: Color::from_rgb8(244, 245, 248),
                surface_hover: Color::from_rgb8(234, 237, 242),
                console_bg: Color::from_rgb8(249, 250, 252),
                border: Color::from_rgb8(216, 220, 228),
                border_subtle: Color::from_rgb8(228, 231, 237),
                text: Color::from_rgb8(17, 20, 28),
                text_secondary: Color::from_rgb8(64, 71, 86),
                text_muted: Color::from_rgb8(105, 112, 126),
                accent: Color::from_rgb8(21, 128, 61),
                accent_hover: Color::from_rgb8(22, 101, 52),
                accent_soft: Color::from_rgba(21.0 / 255.0, 128.0 / 255.0, 61.0 / 255.0, 0.11),
                info: Color::from_rgb8(75, 85, 99),
                warn: Color::from_rgb8(180, 95, 14),
                danger: Color::from_rgb8(190, 34, 34),
                danger_hover: Color::from_rgb8(158, 24, 24),
                on_accent: Color::from_rgb8(255, 255, 255),
                shadow_color: Color::from_rgba(15.0 / 255.0, 23.0 / 255.0, 42.0 / 255.0, 0.06),
            },
        }
    }
}

/// Custom iced Theme matching OxideMC's exact surface & emerald accent tokens so every native widget
/// (`toggler`, `slider`, `pick_list`, `progress_bar`, `scrollable`, `text_editor`) harmonizes cleanly.
pub fn iced_theme(mode: ThemeMode) -> Theme {
    let p = Palette::for_mode(mode);
    let name = match mode {
        ThemeMode::Dark => "OxideMC Obsidian",
        ThemeMode::Light => "OxideMC Porcelain",
    };
    Theme::custom(
        name.to_string(),
        iced::theme::Palette {
            background: p.bg,
            text: p.text,
            primary: p.accent,
            success: p.accent,
            warning: p.warn,
            danger: p.danger,
        },
    )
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
            color: p.border_subtle,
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
            color: p.border_subtle,
            width: 1.0,
            radius: 10.0.into(),
        },
        shadow: Shadow {
            color: p.shadow_color,
            offset: Vector::new(0.0, 2.0),
            blur_radius: 10.0,
        },
        ..Default::default()
    }
}

pub fn subtle_box(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.card_alt)),
        text_color: Some(p.text),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn console_well(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.console_bg)),
        text_color: Some(p.text),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn segmented_bar(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.card_alt)),
        text_color: Some(p.text),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn tag_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.card_alt)),
        text_color: Some(p.text_muted),
        border: Border {
            color: p.border_subtle,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn badge_style(bg: Color, text: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        text_color: Some(text),
        border: Border {
            color: Color::from_rgba(text.r, text.g, text.b, 0.22),
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn banner_style(p: Palette, accent: Color, bg: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        text_color: Some(p.text),
        border: Border {
            color: Color::from_rgba(accent.r, accent.g, accent.b, 0.30),
            width: 1.0,
            radius: 9.0.into(),
        },
        shadow: Shadow {
            color: p.shadow_color,
            offset: Vector::new(0.0, 2.0),
            blur_radius: 8.0,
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
                radius: 7.0.into(),
            },
            shadow: Shadow {
                color: Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.20),
                offset: Vector::new(0.0, 1.5),
                blur_radius: 6.0,
            },
            ..Default::default()
        }
    }
}

pub fn secondary_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, border_color) = match status {
            button::Status::Hovered | button::Status::Pressed => (p.surface_hover, p.border),
            button::Status::Disabled => (p.card_alt, p.border_subtle),
            _ => (p.card_alt, p.border_subtle),
        };
        let text_color = if matches!(status, button::Status::Disabled) {
            p.text_muted
        } else {
            p.text
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 7.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn ghost_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, text_color, border_color) = match status {
            button::Status::Hovered | button::Status::Pressed => {
                (p.surface_hover, p.text, p.border_subtle)
            }
            _ => (Color::TRANSPARENT, p.text_secondary, Color::TRANSPARENT),
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 7.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn ghost_danger_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, text_color, border_color) = match status {
            button::Status::Hovered | button::Status::Pressed => (
                Color::from_rgba(p.danger.r, p.danger.g, p.danger.b, 0.16),
                p.danger,
                Color::from_rgba(p.danger.r, p.danger.g, p.danger.b, 0.35),
            ),
            _ => (Color::TRANSPARENT, p.text_muted, p.border_subtle),
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 7.0.into(),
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
                radius: 7.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn nav_button(p: Palette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, text_color, border_color) = if active {
            (p.card_alt, p.text, p.border_subtle)
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            (
                Color::from_rgba(p.text.r, p.text.g, p.text.b, 0.045),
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
                radius: 7.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn segmented_tab_button(
    p: Palette,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, text_color, border_color, shadow) = if active {
            (
                p.card,
                p.text,
                p.border_subtle,
                Shadow {
                    color: p.shadow_color,
                    offset: Vector::new(0.0, 1.0),
                    blur_radius: 4.0,
                },
            )
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            (
                Color::from_rgba(p.text.r, p.text.g, p.text.b, 0.04),
                p.text,
                Color::TRANSPARENT,
                Shadow::default(),
            )
        } else {
            (
                Color::TRANSPARENT,
                p.text_muted,
                Color::TRANSPARENT,
                Shadow::default(),
            )
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 6.0.into(),
            },
            shadow,
            ..Default::default()
        }
    }
}

pub fn instance_item_button(
    p: Palette,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, border_color) = if selected {
            (
                p.card_alt,
                Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.45),
            )
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            (p.surface_hover, p.border_subtle)
        } else {
            (Color::TRANSPARENT, p.border_subtle)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: p.text,
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 9.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn input_style(p: Palette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let (bg, border_color) = match status {
            text_input::Status::Focused { .. } => (p.card, p.accent),
            text_input::Status::Hovered => (p.card_alt, p.border),
            _ => (p.card_alt, p.border_subtle),
        };
        text_input::Style {
            background: Background::Color(bg),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 7.0.into(),
            },
            icon: p.text_muted,
            placeholder: p.text_muted,
            value: p.text,
            selection: Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.28),
        }
    }
}
