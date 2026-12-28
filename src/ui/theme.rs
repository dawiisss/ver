use iced::border::Radius;
use iced::theme::Palette;
use iced::widget::{button, container, pick_list, text, text_editor, text_input};
use iced::{font, Background, Border, Color, Font, Shadow, Theme, Vector};
use iced_aw::style::{badge, card, number_input};

/// Semantic colors derived from the active VER theme.
#[derive(Debug, Clone, Copy)]
pub struct VerColors {
    pub is_dark: bool,
    pub bg: Color,
    pub sidebar_bg: Color,
    pub surface: Color,
    pub surface_elevated: Color,
    pub border: Color,
    pub border_subtle: Color,
    pub text: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
}

impl VerColors {
    pub fn from_theme(theme: &Theme) -> Self {
        let is_dark = theme.extended_palette().is_dark;
        if is_dark {
            Self::dark()
        } else {
            Self::light()
        }
    }

    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg: iced::color!(0x141720),
            sidebar_bg: iced::color!(0x191d28),
            surface: iced::color!(0x202531),
            surface_elevated: iced::color!(0x282e3e),
            border: iced::color!(0x394154),
            border_subtle: iced::color!(0x303749),
            text: iced::color!(0xf2f5ff),
            text_muted: iced::color!(0xaab5cb),
            accent: iced::color!(0x4765d9),
            accent_soft: iced::color!(0x283759),
            success: iced::color!(0x59dab0),
            warning: iced::color!(0xf9c676),
            danger: iced::color!(0xff7882),
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg: iced::color!(0xf5f7fc),
            sidebar_bg: iced::color!(0xeff2f9),
            surface: iced::color!(0xffffff),
            surface_elevated: iced::color!(0xf5f7fc),
            border: iced::color!(0xcdd4e2),
            border_subtle: iced::color!(0xe4e8f1),
            text: iced::color!(0x182238),
            text_muted: iced::color!(0x53627b),
            accent: iced::color!(0x3657cc),
            accent_soft: iced::color!(0xe1e9ff),
            success: iced::color!(0x107859),
            warning: iced::color!(0x965d00),
            danger: iced::color!(0xb62a43),
        }
    }
}

pub const SEMIBOLD: Font = Font {
    weight: font::Weight::Semibold,
    ..Font::DEFAULT
};

pub fn accent_text(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(VerColors::from_theme(theme).highlight()),
    }
}

impl VerColors {
    pub fn highlight(self) -> Color {
        if self.is_dark {
            iced::color!(0xa6bdff)
        } else {
            self.accent
        }
    }
}

pub fn detect_system_dark() -> bool {
    matches!(dark_light::detect(), Ok(dark_light::Mode::Dark))
}

pub fn resolve_theme(theme_str: &str, system_dark: bool) -> Theme {
    let is_dark = match theme_str {
        "dark" => true,
        "light" => false,
        _ => system_dark,
    };
    let c = if is_dark {
        VerColors::dark()
    } else {
        VerColors::light()
    };
    let name = if is_dark { "VER Dark" } else { "VER Light" };
    Theme::custom(
        name.to_string(),
        Palette {
            background: c.bg,
            text: c.text,
            primary: c.accent,
            success: c.success,
            warning: c.warning,
            danger: c.danger,
        },
    )
}

pub fn sidebar_container(theme: &Theme) -> container::Style {
    let c = VerColors::from_theme(theme);
    container::Style {
        background: Some(Background::Color(c.sidebar_bg)),
        ..Default::default()
    }
}

pub fn toolbar_container(theme: &Theme) -> container::Style {
    let c = VerColors::from_theme(theme);
    container::Style {
        background: Some(Background::Color(c.surface)),
        ..Default::default()
    }
}

pub fn surface_card_container(theme: &Theme) -> container::Style {
    let c = VerColors::from_theme(theme);
    container::Style {
        background: Some(Background::Color(c.surface)),
        border: Border {
            color: c.border,
            width: 1.0,
            radius: Radius::new(10.0),
        },
        ..Default::default()
    }
}

pub fn terminal_box_container(theme: &Theme) -> container::Style {
    let c = VerColors::from_theme(theme);
    container::Style {
        background: Some(Background::Color(if c.is_dark {
            Color::from_rgb8(0x14, 0x15, 0x19)
        } else {
            Color::from_rgb8(0x1D, 0x20, 0x26)
        })),
        text_color: Some(Color::from_rgb8(0xE6, 0xEB, 0xF5)),
        border: Border {
            color: c.border,
            width: 1.0,
            radius: Radius::new(8.0),
        },
        ..Default::default()
    }
}

pub(super) fn muted_text(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(VerColors::from_theme(theme).text_muted),
    }
}

pub fn settings_card_style(theme: &Theme, _status: iced_aw::style::Status) -> card::Style {
    let c = VerColors::from_theme(theme);
    card::Style {
        background: Background::Color(c.surface),
        border_radius: 10.0,
        border_width: 1.0,
        border_color: c.border,
        head_background: Background::Color(c.surface_elevated),
        head_text_color: c.text,
        body_background: Background::Color(c.surface),
        body_text_color: c.text,
        foot_background: Background::Color(c.surface_elevated),
        foot_text_color: c.text_muted,
        close_color: c.text_muted,
    }
}

pub fn modal_card_style(theme: &Theme, status: iced_aw::style::Status) -> card::Style {
    let base = settings_card_style(theme, status);
    card::Style {
        border_radius: 12.0,
        foot_text_color: base.body_text_color,
        ..base
    }
}

fn status_badge(color: Color, alpha: f32) -> badge::Style {
    badge::Style {
        background: Background::Color(Color { a: alpha, ..color }),
        border_radius: Some(999.0),
        border_width: 1.0,
        border_color: Some(color),
        text_color: color,
    }
}

pub fn active_badge_style(theme: &Theme, _status: iced_aw::style::Status) -> badge::Style {
    let c = VerColors::from_theme(theme);
    status_badge(c.success, if c.is_dark { 0.22 } else { 0.16 })
}

pub fn failed_badge_style(theme: &Theme, _status: iced_aw::style::Status) -> badge::Style {
    let c = VerColors::from_theme(theme);
    status_badge(c.danger, if c.is_dark { 0.24 } else { 0.14 })
}

pub fn window_frame_container(theme: &Theme) -> container::Style {
    let c = VerColors::from_theme(theme);
    container::Style {
        background: Some(Background::Color(c.bg)),
        border: Border {
            color: c.border,
            width: 1.0,
            radius: Radius::new(0.0),
        },
        ..Default::default()
    }
}

pub fn window_close_button(theme: &Theme, status: button::Status) -> button::Style {
    let c = VerColors::from_theme(theme);
    match status {
        button::Status::Hovered | button::Status::Pressed => button::Style {
            background: Some(Background::Color(c.danger)),
            text_color: Color::WHITE,
            border: Border {
                radius: Radius::new(7.0),
                ..Default::default()
            },
            ..Default::default()
        },
        _ => ghost_button(theme, status),
    }
}

pub fn protocol_badge_style(theme: &Theme, _status: iced_aw::style::Status) -> badge::Style {
    let c = VerColors::from_theme(theme);
    badge::Style {
        background: Background::Color(c.accent_soft),
        border_radius: Some(6.0),
        border_width: 0.0,
        border_color: None,
        text_color: c.highlight(),
    }
}

pub fn sidebar_row_button(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme: &Theme, status: button::Status| {
        let c = VerColors::from_theme(theme);
        let bg = if selected {
            c.accent_soft
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => c.surface_elevated,
                _ => Color::TRANSPARENT,
            }
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: c.text,
            border: Border {
                color: if selected {
                    c.accent
                } else {
                    Color::TRANSPARENT
                },
                width: if selected { 1.0 } else { 0.0 },
                radius: Radius::new(8.0),
            },
            ..Default::default()
        }
    }
}

pub fn ghost_button(theme: &Theme, status: button::Status) -> button::Style {
    let c = VerColors::from_theme(theme);
    let bg = match status {
        button::Status::Hovered => c.surface_elevated,
        button::Status::Pressed => c.border_subtle,
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: match status {
            button::Status::Disabled => c.text_muted,
            _ => c.text,
        },
        border: Border {
            radius: Radius::new(7.0),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn secondary_button(theme: &Theme, status: button::Status) -> button::Style {
    let c = VerColors::from_theme(theme);
    let bg = match status {
        button::Status::Hovered => c.border_subtle,
        button::Status::Pressed => c.border,
        _ => c.surface_elevated,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: match status {
            button::Status::Disabled => c.text_muted,
            _ => c.text,
        },
        border: Border {
            color: c.border,
            width: 1.0,
            radius: Radius::new(7.0),
        },
        ..Default::default()
    }
}

fn filled_button(bg: Color) -> button::Style {
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: Color::WHITE,
        border: Border {
            radius: Radius::new(7.0),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn primary_button(theme: &Theme, status: button::Status) -> button::Style {
    let c = VerColors::from_theme(theme);
    let bg = match status {
        button::Status::Disabled => Color::from_rgba(c.accent.r, c.accent.g, c.accent.b, 0.45),
        button::Status::Hovered => Color {
            r: (c.accent.r + 0.06).min(1.0),
            g: (c.accent.g + 0.06).min(1.0),
            b: (c.accent.b + 0.06).min(1.0),
            a: 1.0,
        },
        button::Status::Pressed => Color {
            r: (c.accent.r * 0.88).max(0.0),
            g: (c.accent.g * 0.88).max(0.0),
            b: (c.accent.b * 0.88).max(0.0),
            a: 1.0,
        },
        _ => c.accent,
    };
    filled_button(bg)
}

pub fn danger_button(theme: &Theme, status: button::Status) -> button::Style {
    let mut c = VerColors::from_theme(theme);
    if c.is_dark {
        c.danger = iced::color!(0xbc3248);
    }
    let bg = match status {
        button::Status::Disabled => Color::from_rgba(c.danger.r, c.danger.g, c.danger.b, 0.45),
        button::Status::Hovered => Color {
            r: (c.danger.r + 0.06).min(1.0),
            g: (c.danger.g + 0.04).min(1.0),
            b: (c.danger.b + 0.04).min(1.0),
            a: 1.0,
        },
        _ => c.danger,
    };
    filled_button(bg)
}

pub fn backdrop_container(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.55))),
        ..Default::default()
    }
}

pub fn toast_container(is_error: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme: &Theme| {
        let c = VerColors::from_theme(theme);
        container::Style {
            background: Some(Background::Color(if is_error {
                iced::color!(0xaf2640)
            } else if c.is_dark {
                Color::from_rgb8(0x39, 0x3A, 0x44)
            } else {
                Color::from_rgb8(0x28, 0x2C, 0x34)
            })),
            text_color: Some(Color::WHITE),
            border: Border {
                color: if is_error { c.danger } else { c.border },
                width: 1.0,
                radius: Radius::new(8.0),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.35),
                offset: Vector::new(0.0, 4.0),
                blur_radius: 12.0,
            },
            ..Default::default()
        }
    }
}

pub fn banner_container(is_error: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme: &Theme| {
        let c = VerColors::from_theme(theme);
        let accent = if is_error { c.danger } else { c.warning };
        container::Style {
            background: Some(Background::Color(Color::from_rgba(
                accent.r,
                accent.g,
                accent.b,
                if c.is_dark { 0.2 } else { 0.14 },
            ))),
            text_color: Some(c.text),
            border: Border {
                color: accent,
                width: 1.0,
                radius: Radius::new(8.0),
            },
            ..Default::default()
        }
    }
}

pub fn input_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let c = VerColors::from_theme(theme);
    let border_color = match status {
        text_input::Status::Focused { .. } => c.highlight(),
        text_input::Status::Hovered => c.text_muted,
        _ => c.border,
    };
    text_input::Style {
        background: Background::Color(if c.is_dark {
            c.sidebar_bg
        } else {
            Color::WHITE
        }),
        border: Border {
            color: border_color,
            width: if matches!(status, text_input::Status::Focused { .. }) {
                1.5
            } else {
                1.0
            },
            radius: Radius::new(6.0),
        },
        icon: c.text_muted,
        placeholder: c.text_muted,
        value: c.text,
        selection: if c.is_dark {
            iced::color!(0x3e5585)
        } else {
            iced::color!(0xbed1ff)
        },
    }
}

pub fn pick_list_style(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let c = VerColors::from_theme(theme);
    let border_color = match status {
        pick_list::Status::Opened { .. } => c.accent,
        pick_list::Status::Hovered => c.text_muted,
        pick_list::Status::Active => c.border,
    };
    pick_list::Style {
        text_color: c.text,
        placeholder_color: c.text_muted,
        handle_color: c.text_muted,
        background: Background::Color(if c.is_dark {
            c.sidebar_bg
        } else {
            Color::WHITE
        }),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: Radius::new(6.0),
        },
    }
}

pub fn number_input_style(theme: &Theme, status: iced_aw::style::Status) -> number_input::Style {
    let c = VerColors::from_theme(theme);
    let bg = match status {
        iced_aw::style::Status::Hovered | iced_aw::style::Status::Pressed => c.border_subtle,
        _ => c.surface_elevated,
    };
    number_input::Style {
        button_background: Some(Background::Color(bg)),
        icon_color: c.text,
    }
}

pub fn tab_button(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let c = VerColors::from_theme(theme);
        let mut style = ghost_button(theme, status);
        if selected {
            style.background = Some(Background::Color(c.accent_soft));
            style.text_color = c.highlight();
        } else if status == button::Status::Active {
            style.text_color = c.text_muted;
        }
        style
    }
}

pub fn dirty_save_button(theme: &Theme, status: button::Status) -> button::Style {
    let c = VerColors::from_theme(theme);
    let bg = match status {
        button::Status::Hovered => Color::from_rgba(c.accent.r, c.accent.g, c.accent.b, 0.28),
        button::Status::Pressed => Color::from_rgba(c.accent.r, c.accent.g, c.accent.b, 0.36),
        _ => c.accent_soft,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: c.text,
        border: Border {
            color: c.accent,
            width: 1.5,
            radius: Radius::new(7.0),
        },
        ..Default::default()
    }
}

pub fn filter_chip_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let c = VerColors::from_theme(theme);
        if active {
            button::Style {
                background: Some(Background::Color(c.accent_soft)),
                text_color: c.highlight(),
                border: Border {
                    color: c.accent,
                    width: 1.0,
                    radius: Radius::new(999.0),
                },
                ..Default::default()
            }
        } else {
            let bg = match status {
                button::Status::Hovered => c.surface_elevated,
                button::Status::Pressed => c.border_subtle,
                _ => Color::TRANSPARENT,
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: c.text_muted,
                border: Border {
                    color: c.border_subtle,
                    width: 1.0,
                    radius: Radius::new(999.0),
                },
                ..Default::default()
            }
        }
    }
}

pub fn tag_pill_container(theme: &Theme) -> container::Style {
    let c = VerColors::from_theme(theme);
    container::Style {
        background: Some(Background::Color(c.surface_elevated)),
        text_color: Some(c.text_muted),
        border: Border {
            color: c.border_subtle,
            width: 1.0,
            radius: Radius::new(999.0),
        },
        ..Default::default()
    }
}

pub fn context_menu_container(theme: &Theme) -> container::Style {
    let c = VerColors::from_theme(theme);
    container::Style {
        background: Some(Background::Color(c.surface)),
        text_color: Some(c.text),
        border: Border {
            color: c.border,
            width: 1.0,
            radius: Radius::new(10.0),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, if c.is_dark { 0.45 } else { 0.18 }),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 18.0,
        },
        ..Default::default()
    }
}

pub fn text_editor_style(theme: &Theme, status: text_editor::Status) -> text_editor::Style {
    let c = VerColors::from_theme(theme);
    let border_color = match status {
        text_editor::Status::Focused { .. } => c.highlight(),
        text_editor::Status::Hovered => c.text_muted,
        _ => c.border,
    };
    text_editor::Style {
        background: Background::Color(if c.is_dark {
            c.sidebar_bg
        } else {
            Color::WHITE
        }),
        border: Border {
            color: border_color,
            width: if matches!(status, text_editor::Status::Focused { .. }) {
                1.5
            } else {
                1.0
            },
            radius: Radius::new(6.0),
        },
        placeholder: c.text_muted,
        value: c.text,
        selection: if c.is_dark {
            iced::color!(0x3e5585)
        } else {
            iced::color!(0xbed1ff)
        },
    }
}
