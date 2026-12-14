use super::{message::Message, App};
use iced::{
    widget::{button, column, container, pick_list, row, scrollable, text, Space},
    Alignment, Color, Element, Length,
};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Overview,
    Telemetry,
    Cleanup,
    Nvidia,
    Checksums,
    Hosts,
    Shortcuts,
    Settings,
}
use Page::*;
const ALL: [Page; 8] = [
    Overview, Telemetry, Cleanup, Nvidia, Checksums, Hosts, Shortcuts, Settings,
];

impl Page {
    pub fn label(self) -> &'static str {
        match self {
            Overview => "Overview",
            Telemetry => "Telemetry",
            Cleanup => "Cleanup",
            Nvidia => "NVIDIA",
            Checksums => "Checksums",
            Hosts => "Hosts file",
            Shortcuts => "System shortcuts",
            Settings => "Settings",
        }
    }
}
impl fmt::Display for Page {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

pub fn bold() -> iced::Font {
    iced::Font {
        weight: iced::font::Weight::Semibold,
        ..iced::Font::DEFAULT
    }
}

const INK: Color = Color::from_rgb8(19, 32, 51);
const MINT: Color = Color::from_rgb8(104, 234, 204);
const LIGHT: Color = Color::from_rgb8(199, 211, 229);
const MUTED: Color = Color::from_rgb8(147, 168, 193);

fn icon(page: Option<Page>, color: Color, size: f32) -> Element<'static, Message> {
    let glyph = match page {
        None => "\u{ea18}",
        Some(Overview) => "\u{e80f}",
        Some(Telemetry) => "\u{e9d9}",
        Some(Cleanup) => "\u{e74d}",
        Some(Nvidia) => "\u{e7f4}",
        Some(Checksums) => "\u{e73a}",
        Some(Hosts) => "\u{e774}",
        Some(Shortcuts) => "\u{e8a7}",
        Some(Settings) => "\u{e713}",
    };
    text(glyph)
        .font(iced::Font::with_name("Segoe MDL2 Assets"))
        .size(size)
        .color(color)
        .into()
}

fn link(page: Page, active: bool) -> Element<'static, Message> {
    let fg = if active { MINT } else { LIGHT };
    button(
        row![
            icon(Some(page), fg, 20.),
            text(page.label()).size(15).color(fg)
        ]
        .align_y(Alignment::Center)
        .spacing(13),
    )
    .width(Length::Fill)
    .padding([11, 14])
    .on_press(Message::Navigate(page))
    .style(move |_, s| {
        let bg = if active {
            Color::from_rgb8(26, 67, 75)
        } else if matches!(s, button::Status::Hovered | button::Status::Pressed) {
            Color::from_rgb8(34, 52, 77)
        } else {
            INK
        };
        button::Style {
            background: Some(bg.into()),
            border: iced::Border {
                radius: 9.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    })
    .into()
}

pub fn layout<'a>(app: &App, content: Element<'a, Message>) -> Element<'a, Message> {
    if app.compact {
        return column![
            container(
                row![
                    icon(None, MINT, 26.),
                    text("TLUW").font(bold()).color(Color::WHITE).size(19),
                    Space::new().width(Length::Fill),
                    pick_list(ALL, Some(app.page), Message::Navigate)
                        .padding(8)
                        .text_size(14)
                ]
                .align_y(Alignment::Center)
                .spacing(9)
            )
            .padding([10, 16])
            .width(Length::Fill)
            .style(|_| container::Style::from(INK)),
            content
        ]
        .into();
    }
    let group = |label: &'static str| {
        container(text(label).size(11).font(bold()).color(MUTED))
            .padding(iced::Padding::new(12.).bottom(5))
    };
    let mut menu = column![container(
        row![
            icon(None, MINT, 34.),
            column![
                text("TLUW").font(bold()).size(21).color(Color::WHITE),
                text("Telemetry & logging").size(12).color(LIGHT)
            ]
            .spacing(2)
        ]
        .align_y(Alignment::Center)
        .spacing(10)
    )
    .padding([16, 10])]
    .spacing(4);
    for page in ALL {
        match page {
            Overview => menu = menu.push(group("WORKSPACE")),
            Checksums => menu = menu.push(group("WINDOWS TOOLS")),
            Settings => menu = menu.push(group("PREFERENCES")),
            _ => {}
        }
        menu = menu.push(link(page, page == app.page));
    }
    let sidebar = container(column![
        scrollable(menu).height(Length::Fill),
        container(
            column![
                text(if app.elevated {
                    "Administrator"
                } else {
                    "Standard user"
                })
                .color(LIGHT)
                .size(14)
                .font(bold()),
                text(concat!("Version ", env!("CARGO_PKG_VERSION")))
                    .size(12)
                    .color(MUTED)
            ]
            .spacing(4)
        )
        .padding([14, 12])
    ])
    .padding(12)
    .width(216)
    .height(Length::Fill)
    .style(|_| container::Style::from(INK));
    row![sidebar, content].height(Length::Fill).into()
}
