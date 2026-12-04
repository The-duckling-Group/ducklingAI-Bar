use iced::widget::{button, container, progress_bar, scrollable, text_input};
use iced::{Border, Color, Shadow, Theme, Vector};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSchemeMode {
    Dark,
    Light,
}

impl ColorSchemeMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }
}

/// Detect the active ducklingOS / KDE Plasma color scheme from `~/.config/kdeglobals`.
/// Matches `ducklingSettings` convention (`MacTahoeLight` -> Light, otherwise Obsidian Dark).
pub async fn detect_color_scheme() -> ColorSchemeMode {
    let Some(config_dir) = dirs::config_dir() else {
        return ColorSchemeMode::Dark;
    };
    let kdeglobals = config_dir.join("kdeglobals");
    if let Ok(content) = tokio::fs::read_to_string(kdeglobals).await {
        if content.contains("MacTahoeLight") {
            return ColorSchemeMode::Light;
        }
    }
    ColorSchemeMode::Dark
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub shell_bg: Color,
    pub surface: Color,
    pub control: Color,
    pub control_hover: Color,
    pub code_bg: Color,
    pub code_header_bg: Color,
    pub hairline: Color,
    pub border_focus: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_fg: Color,
    pub secondary_accent: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    // Syntax highlighting tokens
    pub syn_keyword: Color,
    pub syn_string: Color,
    pub syn_number: Color,
    pub syn_comment: Color,
    pub syn_type: Color,
    pub syn_function: Color,
}

impl Palette {
    pub fn for_mode(mode: ColorSchemeMode) -> Self {
        match mode {
            ColorSchemeMode::Dark => Self {
                // ducklingOS Obsidian palette with subtle translucency
                shell_bg: Color::from_rgba(0.086, 0.043, 0.141, 0.94), // #160b24
                surface: Color::from_rgba(0.118, 0.063, 0.188, 0.92),  // #1e1030
                control: Color::from_rgb(0.157, 0.086, 0.243),         // #28163e
                control_hover: Color::from_rgb(0.227, 0.133, 0.329),   // #3a2254
                code_bg: Color::from_rgba(0.055, 0.027, 0.094, 0.96),  // #0e0718
                code_header_bg: Color::from_rgb(0.106, 0.055, 0.169),  // #1b0e2b
                hairline: Color::from_rgba(0.655, 0.545, 0.980, 0.14),
                border_focus: Color::from_rgba(0.961, 0.878, 0.259, 0.55),
                accent: Color::from_rgb(0.961, 0.878, 0.259),       // #f5e042
                accent_hover: Color::from_rgb(0.980, 0.914, 0.420), // #fae96b
                accent_fg: Color::from_rgb(0.086, 0.043, 0.141),
                secondary_accent: Color::from_rgb(0.655, 0.545, 0.980), // #a78bfa
                text_primary: Color::from_rgb(0.925, 0.937, 0.961),     // #eceff5
                text_secondary: Color::from_rgb(0.769, 0.745, 0.839),   // #c4bed6
                text_muted: Color::from_rgb(0.518, 0.451, 0.620),       // #84739e
                success: Color::from_rgb(0.290, 0.871, 0.502),          // #4ade80
                warning: Color::from_rgb(0.984, 0.749, 0.141),          // #fbbf24
                danger: Color::from_rgb(0.973, 0.443, 0.443),           // #f87171
                syn_keyword: Color::from_rgb(0.769, 0.569, 0.988),      // Lavender-pink
                syn_string: Color::from_rgb(0.525, 0.937, 0.675),       // Mint green
                syn_number: Color::from_rgb(0.961, 0.878, 0.259),       // ducklingOS yellow
                syn_comment: Color::from_rgb(0.478, 0.420, 0.569),      // Muted violet
                syn_type: Color::from_rgb(0.494, 0.847, 0.980),         // Sky cyan
                syn_function: Color::from_rgb(0.988, 0.725, 0.459),     // Warm amber
            },
            ColorSchemeMode::Light => Self {
                shell_bg: Color::from_rgba(0.973, 0.969, 0.992, 0.95), // #f8f7fc
                surface: Color::from_rgba(1.000, 1.000, 1.000, 0.96),  // #ffffff
                control: Color::from_rgb(0.933, 0.922, 0.969),         // #eeebf7
                control_hover: Color::from_rgb(0.878, 0.855, 0.941),   // #e0daf0
                code_bg: Color::from_rgb(0.949, 0.941, 0.976),         // #f2f0f9
                code_header_bg: Color::from_rgb(0.906, 0.894, 0.949),  // #e7e4f2
                hairline: Color::from_rgba(0.298, 0.180, 0.557, 0.12),
                border_focus: Color::from_rgba(0.427, 0.157, 0.851, 0.50),
                accent: Color::from_rgb(0.427, 0.157, 0.851),       // #6d28d9
                accent_hover: Color::from_rgb(0.357, 0.129, 0.714), // #5b21b6
                accent_fg: Color::WHITE,
                secondary_accent: Color::from_rgb(0.486, 0.227, 0.929), // #7c3aed
                text_primary: Color::from_rgb(0.094, 0.071, 0.169),     // #18122b
                text_secondary: Color::from_rgb(0.286, 0.251, 0.388),   // #494063
                text_muted: Color::from_rgb(0.451, 0.412, 0.545),       // #73698b
                success: Color::from_rgb(0.086, 0.639, 0.290),          // #16a34a
                warning: Color::from_rgb(0.851, 0.467, 0.024),          // #d97706
                danger: Color::from_rgb(0.863, 0.149, 0.149),           // #dc2626
                syn_keyword: Color::from_rgb(0.486, 0.227, 0.929),
                syn_string: Color::from_rgb(0.024, 0.502, 0.290),
                syn_number: Color::from_rgb(0.757, 0.357, 0.024),
                syn_comment: Color::from_rgb(0.518, 0.486, 0.596),
                syn_type: Color::from_rgb(0.012, 0.412, 0.631),
                syn_function: Color::from_rgb(0.686, 0.220, 0.396),
            },
        }
    }
}

pub fn iced_theme(mode: ColorSchemeMode) -> Theme {
    let p = Palette::for_mode(mode);
    Theme::custom(
        if mode.is_dark() {
            "ducklingAI Obsidian"
        } else {
            "ducklingAI Light"
        }
        .to_string(),
        iced::theme::Palette {
            background: Color::TRANSPARENT,
            text: p.text_primary,
            primary: p.accent,
            success: p.success,
            danger: p.danger,
        },
    )
}

#[derive(Debug, Clone, Copy)]
pub enum StatusKind {
    Ready,
    Loading,
    Warning,
    Error,
}

pub fn floating_shell(mode: ColorSchemeMode) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let p = Palette::for_mode(mode);
        container::Style {
            background: Some(p.shell_bg.into()),
            border: Border {
                color: p.hairline,
                width: 1.0,
                radius: 16.0.into(),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, if mode.is_dark() { 0.55 } else { 0.18 }),
                offset: Vector::new(0.0, 12.0),
                blur_radius: 32.0,
            },
            text_color: Some(p.text_primary),
        }
    }
}

pub fn surface_card(mode: ColorSchemeMode) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let p = Palette::for_mode(mode);
        container::Style {
            background: Some(p.surface.into()),
            border: Border {
                color: p.hairline,
                width: 1.0,
                radius: 12.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn code_block_container(mode: ColorSchemeMode) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let p = Palette::for_mode(mode);
        container::Style {
            background: Some(p.code_bg.into()),
            border: Border {
                color: p.hairline,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn code_header_container(mode: ColorSchemeMode) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let p = Palette::for_mode(mode);
        container::Style {
            background: Some(p.code_header_bg.into()),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: iced::border::Radius {
                    top_left: 10.0,
                    top_right: 10.0,
                    bottom_left: 0.0,
                    bottom_right: 0.0,
                },
            },
            ..Default::default()
        }
    }
}

pub fn prompt_pill(mode: ColorSchemeMode) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let p = Palette::for_mode(mode);
        container::Style {
            background: Some(p.control.into()),
            border: Border {
                color: p.hairline,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn hairline_divider(mode: ColorSchemeMode) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let p = Palette::for_mode(mode);
        container::Style {
            background: Some(p.hairline.into()),
            ..Default::default()
        }
    }
}

pub fn status_pill(mode: ColorSchemeMode, kind: StatusKind) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let p = Palette::for_mode(mode);
        let base = match kind {
            StatusKind::Ready => p.success,
            StatusKind::Loading => p.secondary_accent,
            StatusKind::Warning => p.warning,
            StatusKind::Error => p.danger,
        };
        container::Style {
            background: Some(Color::from_rgba(base.r, base.g, base.b, 0.12).into()),
            border: Border {
                color: Color::from_rgba(base.r, base.g, base.b, 0.35),
                width: 1.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn banner_error(mode: ColorSchemeMode) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let p = Palette::for_mode(mode);
        container::Style {
            background: Some(Color::from_rgba(p.danger.r, p.danger.g, p.danger.b, 0.10).into()),
            border: Border {
                color: Color::from_rgba(p.danger.r, p.danger.g, p.danger.b, 0.35),
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn primary_button(mode: ColorSchemeMode) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let p = Palette::for_mode(mode);
        let bg = match status {
            button::Status::Hovered => p.accent_hover,
            button::Status::Disabled => p.control,
            _ => p.accent,
        };
        let text_color = match status {
            button::Status::Disabled => p.text_muted,
            _ => p.accent_fg,
        };
        button::Style {
            background: Some(bg.into()),
            text_color,
            border: Border {
                radius: 8.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn secondary_button(mode: ColorSchemeMode) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let p = Palette::for_mode(mode);
        let bg = match status {
            button::Status::Hovered => p.control_hover,
            button::Status::Disabled => p.surface,
            _ => p.control,
        };
        button::Style {
            background: Some(bg.into()),
            text_color: if matches!(status, button::Status::Disabled) {
                p.text_muted
            } else {
                p.text_primary
            },
            border: Border {
                color: p.hairline,
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn ghost_button(mode: ColorSchemeMode) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let p = Palette::for_mode(mode);
        let bg = match status {
            button::Status::Hovered => Color::from_rgba(
                p.control_hover.r,
                p.control_hover.g,
                p.control_hover.b,
                0.55,
            ),
            _ => Color::TRANSPARENT,
        };
        button::Style {
            background: Some(bg.into()),
            text_color: match status {
                button::Status::Hovered => p.text_primary,
                button::Status::Disabled => p.text_muted,
                _ => p.text_secondary,
            },
            border: Border {
                radius: 7.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn command_input(
    mode: ColorSchemeMode,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_theme, status| {
        let p = Palette::for_mode(mode);
        let border_color = match status {
            text_input::Status::Focused => p.border_focus,
            text_input::Status::Hovered => Color::from_rgba(
                p.secondary_accent.r,
                p.secondary_accent.g,
                p.secondary_accent.b,
                0.30,
            ),
            _ => p.hairline,
        };
        text_input::Style {
            background: p.surface.into(),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 10.0.into(),
            },
            icon: p.text_muted,
            placeholder: p.text_muted,
            value: p.text_primary,
            selection: Color::from_rgba(p.accent.r, p.accent.g, p.accent.b, 0.28),
        }
    }
}

pub fn progress_style(mode: ColorSchemeMode) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_theme| {
        let p = Palette::for_mode(mode);
        progress_bar::Style {
            background: p.control.into(),
            bar: p.accent.into(),
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
        }
    }
}

pub fn bar_scrollable(
    mode: ColorSchemeMode,
) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |_theme, status| {
        let p = Palette::for_mode(mode);
        let scroller_color = match status {
            scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. } => {
                p.text_muted
            }
            _ => p.hairline,
        };
        scrollable::Style {
            container: container::Style::default(),
            vertical_rail: scrollable::Rail {
                background: None,
                border: Border::default(),
                scroller: scrollable::Scroller {
                    color: scroller_color,
                    border: Border {
                        radius: 999.0.into(),
                        ..Default::default()
                    },
                },
            },
            horizontal_rail: scrollable::Rail {
                background: None,
                border: Border::default(),
                scroller: scrollable::Scroller {
                    color: scroller_color,
                    border: Border {
                        radius: 999.0.into(),
                        ..Default::default()
                    },
                },
            },
            gap: None,
        }
    }
}
