use iced::alignment::Vertical;
use iced::border::Radius;
use iced::widget::{
    button, center, column, container, mouse_area, opaque, pick_list, row, rule, space, stack,
    text, text_input, toggler, tooltip,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Theme};
use iced_aw::{Badge, Card, NumberInput};
use std::ops::RangeInclusive;

use crate::prober::HostStatus;
use crate::ui::icons::{colored_icon, icon, muted_icon, IconKind};
use crate::ui::theme::{self, VerColors};

#[derive(Debug, Clone)]
pub struct ToastItem {
    pub id: u64,
    pub message: String,
    pub is_error: bool,
}

/// Group of settings inside a styled `iced_aw::Card`.
pub fn settings_card<'a, Message: Clone + 'a>(
    title: &'a str,
    subtitle: Option<&'a str>,
    rows: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let head: Element<'a, Message> = if let Some(sub) = subtitle {
        column![
            text(title).size(14),
            text(sub).size(12).style(|t: &Theme| text::Style {
                color: Some(VerColors::from_theme(t).text_muted),
            })
        ]
        .spacing(2)
        .into()
    } else {
        text(title).size(14).into()
    };

    let mut body = column![].spacing(10);
    let len = rows.len();
    for (idx, item) in rows.into_iter().enumerate() {
        body = body.push(item);
        if idx + 1 < len {
            body = body.push(rule::horizontal(1));
        }
    }

    Card::new(head, body)
        .width(Length::Fill)
        .padding_head(Padding::from([10, 14]))
        .padding_body(Padding::from([12, 14]))
        .style(theme::settings_card_style)
        .into()
}

pub fn label_with_subtitle<'a, Message: 'a>(
    label: &'a str,
    subtitle: Option<&'a str>,
) -> Element<'a, Message> {
    let mut col = column![text(label).size(13)].spacing(2);
    if let Some(sub) = subtitle {
        col = col.push(text(sub).size(11).style(|t: &Theme| text::Style {
            color: Some(VerColors::from_theme(t).text_muted),
        }));
    }
    col.width(Length::FillPortion(2)).into()
}

pub fn entry_row<'a, Message: Clone + 'a>(
    label: &'a str,
    subtitle: Option<&'a str>,
    placeholder: &'a str,
    value: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    row![
        label_with_subtitle(label, subtitle),
        text_input(placeholder, value)
            .on_input(on_input)
            .padding([7, 10])
            .size(13)
            .width(Length::FillPortion(3))
            .style(theme::input_style),
    ]
    .spacing(12)
    .align_y(Vertical::Center)
    .into()
}

pub fn password_row<'a, Message: Clone + 'static>(
    label: &'a str,
    subtitle: Option<&'a str>,
    placeholder: &'a str,
    value: &'a str,
    visible: bool,
    on_input: impl Fn(String) -> Message + 'a,
    on_toggle_visible: Message,
) -> Element<'a, Message> {
    let eye_btn = button(muted_icon(
        if visible {
            IconKind::EyeOff
        } else {
            IconKind::Eye
        },
        16.0,
    ))
    .on_press(on_toggle_visible)
    .padding([6, 8])
    .style(theme::secondary_button);

    row![
        label_with_subtitle(label, subtitle),
        row![
            text_input(placeholder, value)
                .secure(!visible)
                .on_input(on_input)
                .padding([7, 10])
                .size(13)
                .width(Length::Fill)
                .style(theme::input_style),
            eye_btn
        ]
        .spacing(6)
        .align_y(Vertical::Center)
        .width(Length::FillPortion(3)),
    ]
    .spacing(12)
    .align_y(Vertical::Center)
    .into()
}

pub fn file_picker_row<'a, Message: Clone + 'a>(
    label: &'a str,
    subtitle: Option<&'a str>,
    placeholder: &'a str,
    value: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
    on_browse: Message,
) -> Element<'a, Message> {
    let browse = button(
        row![icon(IconKind::Folder, 14.0), text("Browse").size(12)]
            .spacing(5)
            .align_y(Vertical::Center),
    )
    .on_press(on_browse)
    .padding([6, 10])
    .style(theme::secondary_button);

    row![
        label_with_subtitle(label, subtitle),
        row![
            text_input(placeholder, value)
                .on_input(on_input)
                .padding([7, 10])
                .size(13)
                .width(Length::Fill)
                .style(theme::input_style),
            browse
        ]
        .spacing(6)
        .align_y(Vertical::Center)
        .width(Length::FillPortion(3)),
    ]
    .spacing(12)
    .align_y(Vertical::Center)
    .into()
}

pub fn switch_row<'a, Message: Clone + 'a>(
    label: &'a str,
    subtitle: Option<&'a str>,
    is_checked: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    row![
        label_with_subtitle(label, subtitle),
        space::horizontal(),
        toggler(is_checked).on_toggle(on_toggle).size(20.0),
    ]
    .spacing(12)
    .align_y(Vertical::Center)
    .into()
}

pub fn combo_row<'a, T, Message>(
    label: &'a str,
    subtitle: Option<&'a str>,
    options: &'a [T],
    selected: Option<T>,
    on_selected: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message>
where
    T: ToString + PartialEq + Clone + 'a,
    Message: Clone + 'a,
{
    row![
        label_with_subtitle(label, subtitle),
        pick_list(options, selected, on_selected)
            .padding([6, 10])
            .text_size(13)
            .width(Length::FillPortion(3))
            .style(theme::pick_list_style),
    ]
    .spacing(12)
    .align_y(Vertical::Center)
    .into()
}

pub fn number_row_u16<'a, Message: Clone + 'a>(
    label: &'a str,
    subtitle: Option<&'a str>,
    value: u16,
    bounds: RangeInclusive<u16>,
    on_change: impl Fn(u16) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    row![
        label_with_subtitle(label, subtitle),
        container(
            NumberInput::new(&value, bounds, on_change)
                .width(Length::Fixed(130.0))
                .style(theme::number_input_style)
                .input_style(theme::input_style)
        )
        .width(Length::FillPortion(3)),
    ]
    .spacing(12)
    .align_y(Vertical::Center)
    .into()
}

pub fn number_row_u8<'a, Message: Clone + 'a>(
    label: &'a str,
    subtitle: Option<&'a str>,
    value: u8,
    bounds: RangeInclusive<u8>,
    on_change: impl Fn(u8) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    row![
        label_with_subtitle(label, subtitle),
        container(
            NumberInput::new(&value, bounds, on_change)
                .width(Length::Fixed(130.0))
                .style(theme::number_input_style)
                .input_style(theme::input_style)
        )
        .width(Length::FillPortion(3)),
    ]
    .spacing(12)
    .align_y(Vertical::Center)
    .into()
}

/// Colored reachability dot with hover tooltip showing status & latency.
pub fn status_dot<'a, Message: 'a>(status: &HostStatus) -> Element<'a, Message> {
    let tip = status.description();
    let status = status.clone();
    let dot = container(space().width(Length::Fixed(9.0)).height(Length::Fixed(9.0))).style(
        move |theme: &Theme| {
            let c = VerColors::from_theme(theme);
            let color = match status {
                HostStatus::Online { .. } => c.success,
                HostStatus::Offline { .. } => c.danger,
                HostStatus::Probing => c.warning,
                HostStatus::Unknown => c.text_muted,
            };
            container::Style {
                background: Some(Background::Color(color)),
                border: Border {
                    radius: Radius::new(999.0),
                    ..Default::default()
                },
                ..Default::default()
            }
        },
    );
    tooltip(dot, text(tip).size(11), tooltip::Position::Left)
        .gap(6)
        .padding(6)
        .style(theme::surface_card_container)
        .into()
}

pub fn active_badge<'a, Message: Clone + 'a>() -> Element<'a, Message> {
    Badge::new(text("Active").size(10))
        .padding(3)
        .style(theme::active_badge_style)
        .into()
}

pub fn failed_badge<'a, Message: Clone + 'a>() -> Element<'a, Message> {
    Badge::new(text("Failed").size(10))
        .padding(3)
        .style(theme::failed_badge_style)
        .into()
}

pub fn protocol_pill<'a, Message: Clone + 'a>(label: &'a str) -> Element<'a, Message> {
    Badge::new(text(label).size(10))
        .padding(3)
        .style(theme::protocol_badge_style)
        .into()
}

pub fn toolbar_icon_button<'a, Message: Clone + 'static>(
    kind: IconKind,
    tip: &'static str,
    on_press: Message,
) -> Element<'a, Message> {
    let btn = button(icon(kind, 16.0))
        .on_press(on_press)
        .padding([7, 9])
        .style(theme::ghost_button);
    tooltip(btn, text(tip).size(12), tooltip::Position::Bottom)
        .gap(4)
        .padding(6)
        .style(theme::surface_card_container)
        .into()
}

pub fn info_banner<'a, Message: Clone + 'static>(
    message: &str,
    is_error: bool,
    on_dismiss: Option<Message>,
) -> Element<'a, Message> {
    let mut r = row![
        colored_icon(
            IconKind::Info,
            16.0,
            if is_error {
                Color::from_rgb8(0xE0, 0x1B, 0x24)
            } else {
                Color::from_rgb8(0xE5, 0xA5, 0x0A)
            }
        ),
        text(message.to_string()).size(12).width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Vertical::Center);

    if let Some(msg) = on_dismiss {
        r = r.push(
            button(icon(IconKind::Close, 13.0))
                .on_press(msg)
                .padding(4)
                .style(theme::ghost_button),
        );
    }

    container(r)
        .width(Length::Fill)
        .padding([8, 12])
        .style(theme::banner_container(is_error))
        .into()
}

/// Modal card centered over a dimmed backdrop; clicking outside dismisses.
pub fn modal_overlay<'a, Message: Clone + 'static>(
    title: &'a str,
    body: Element<'a, Message>,
    footer: Option<Element<'a, Message>>,
    max_width: f32,
    on_close: Message,
) -> Element<'a, Message> {
    let mut card = Card::new(text(title).size(15), body)
        .width(Length::Fixed(max_width))
        .max_width(max_width)
        .padding_head(Padding::from([12, 16]))
        .padding_body(Padding::from([14, 16]))
        .on_close(on_close.clone())
        .style(theme::modal_card_style);

    if let Some(foot) = footer {
        card = card.foot(foot).padding_foot(Padding::from([10, 16]));
    }

    let backdrop = opaque(
        mouse_area(
            container(space().width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(theme::backdrop_container),
        )
        .on_press(on_close),
    );

    let centered_modal = center(opaque(card))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(24);

    stack![backdrop, centered_modal]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Floating toast stack anchored at the bottom-right of the window.
pub fn toast_stack<'a, Message: Clone + 'static>(
    toasts: &'a [ToastItem],
    on_dismiss: impl Fn(u64) -> Message + 'a,
) -> Element<'a, Message> {
    let mut list = column![].spacing(8).align_x(Alignment::End);
    for toast in toasts {
        let pill = container(
            row![
                text(&toast.message).size(13),
                button(colored_icon(IconKind::Close, 12.0, Color::WHITE))
                    .on_press(on_dismiss(toast.id))
                    .padding(3)
                    .style(theme::ghost_button),
            ]
            .spacing(10)
            .align_y(Vertical::Center),
        )
        .padding([9, 14])
        .style(theme::toast_container(toast.is_error));

        list = list.push(pill);
    }

    container(list)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(Vertical::Bottom)
        .padding(18)
        .into()
}
