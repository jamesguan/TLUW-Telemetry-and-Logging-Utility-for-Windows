//! View rendering for the iced GUI.

use super::navigation::{bold, Page};
use crate::cleanup_history::{self, DayTotals};
use crate::cleanup_schedule::{self, CleanupInterval};
use crate::disclaimer;
use crate::log_cleanup;
use crate::prefs::{self, ThemePref};
use crate::system_links;
use crate::telemetry::SettingState;
use crate::temp_cleanup;
use iced::time::Instant;
use iced::widget::{
    button, checkbox, column, container, opaque, row, rule, scrollable, stack, table, text,
    toggler, Button, Column, Row, Space,
};
use iced::{alignment, Alignment, Animation, Color, Element, Length, Theme};

use super::message::Message;
use super::theme::{
    self, disclaimer_color, elevated_warn, off_color, on_color, status_err_color, ThemePaint,
};
use super::App;

const SECTION_PAD: u16 = 18;

fn primary_btn<'a>(label: impl Into<Element<'a, Message>>, msg: Message) -> Button<'a, Message> {
    button(label).style(theme::btn_primary).on_press(msg)
}

fn secondary_btn<'a>(label: impl Into<Element<'a, Message>>, msg: Message) -> Button<'a, Message> {
    button(label).style(theme::btn_secondary).on_press(msg)
}

fn danger_btn<'a>(label: impl Into<Element<'a, Message>>, msg: Message) -> Button<'a, Message> {
    button(label).style(theme::btn_danger).on_press(msg)
}

fn secondary_btn_idle<'a>(label: impl Into<Element<'a, Message>>) -> Button<'a, Message> {
    button(label).style(theme::btn_secondary)
}

fn section<'a>(content: Column<'a, Message>) -> Element<'a, Message> {
    section_with_flash(content, 0.0)
}

fn section_with_flash<'a>(content: Column<'a, Message>, flash: f32) -> Element<'a, Message> {
    let flash = flash.clamp(0.0, 1.0);
    container(content.spacing(11).width(Length::Fill))
        .width(Length::Fill)
        .padding(SECTION_PAD)
        .style(move |theme: &Theme| {
            let (bg, stroke, width) = match theme {
                Theme::Dark => (
                    Color::from_rgb(0.125, 0.145, 0.17),
                    Color::from_rgb(0.2, 0.23, 0.27),
                    1.0,
                ),
                _ => (Color::WHITE, Color::from_rgb(0.82, 0.85, 0.88), 1.0),
            };
            let (border_color, border_width) = if flash > 0.01 {
                let accent = Color::from_rgb(0.28, 0.72, 0.45);
                (
                    Color {
                        r: stroke.r + (accent.r - stroke.r) * flash,
                        g: stroke.g + (accent.g - stroke.g) * flash,
                        b: stroke.b + (accent.b - stroke.b) * flash,
                        a: 1.0,
                    },
                    1.0 + 2.0 * flash,
                )
            } else {
                (stroke, width)
            };
            container::Style {
                background: Some(iced::Background::Color(bg)),
                border: iced::Border {
                    color: border_color,
                    width: border_width,
                    radius: 12.0.into(),
                },
                ..Default::default()
            }
        })
        .into()
}

fn small_btn<'a>(label: &'a str, msg: Message) -> Element<'a, Message> {
    secondary_btn(text(label).size(13), msg)
        .padding([7, 12])
        .into()
}

fn wrap_row<'a>(items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    Row::with_children(items)
        .spacing(6)
        .width(Length::Fill)
        .wrap()
        .into()
}

#[derive(Clone)]
struct VerifyRow {
    setting: String,
    state: String,
    collecting: bool,
    value: String,
}

fn verify_table<'a>(rows: Vec<VerifyRow>, dark: bool) -> Element<'a, Message> {
    table(
        [
            table::column(text("Setting").size(11), |r: VerifyRow| {
                text(r.setting).size(11).font(iced::Font::MONOSPACE)
            })
            .width(Length::FillPortion(3)),
            table::column(text("State").size(11), |r: VerifyRow| {
                let color = if r.collecting {
                    on_color(dark)
                } else {
                    off_color(dark)
                };
                text(r.state).size(11).color(color)
            })
            .width(Length::FillPortion(1))
            .align_x(alignment::Horizontal::Center),
            table::column(text("Value").size(11), |r: VerifyRow| {
                text(r.value).size(11)
            })
            .width(Length::FillPortion(5)),
        ],
        rows,
    )
    .width(Length::Fill)
    .padding_x(6)
    .padding_y(5)
    .separator_x(0)
    .separator_y(1)
    .into()
}

/// Collapsible section with height animation (ease-out), similar to web accordions.
fn accordion<'a>(
    title: &'a str,
    subtitle: Option<Element<'a, Message>>,
    open: bool,
    anim: &Animation<bool>,
    now: Instant,
    max_body_h: f32,
    toggle: Message,
    body: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let t = anim.interpolate(0.0_f32, 1.0_f32, now);
    let animating = anim.is_animating(now);
    let chevron = if open || t > 0.5 { "▴" } else { "▾" };
    let header = button(
        row![
            text(title).size(13),
            Space::new().width(Length::Fill),
            text(chevron).size(13),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .style(button::text)
    .padding(0)
    .width(Length::Fill)
    .on_press(toggle);

    let mut col = Column::new().spacing(6).width(Length::Fill).push(header);
    if let Some(sub) = subtitle {
        col = col.push(sub);
    }

    if let Some(body) = body {
        if t > 0.01 || open || animating {
            let panel = if t >= 0.995 && open && !animating {
                container(body).width(Length::Fill)
            } else {
                container(body)
                    .width(Length::Fill)
                    .height(Length::Fixed((max_body_h * t).max(0.5)))
                    .clip(true)
            };
            col = col.push(panel);
        }
    }
    col.into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    if app.show_disclaimer {
        let mut layers = vec![disclaimer_view(app)];
        if app.confirm.is_some() {
            layers.push(opaque(confirm_overlay(app)));
        }
        return stack(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    }

    let paint = ThemePaint::get(app.is_dark());
    let pad = if app.compact { 14 } else { 26 };
    let mut top = row![text(app.page.label())
        .size(27)
        .font(bold())
        .width(Length::Fill)]
    .align_y(Alignment::Center);
    if app.page == Page::Overview {
        if !app.compact {
            top = top.push(nvidia_badge(app)).push(Space::new().width(18));
        }
        top = top.push(
            secondary_btn(text("Refresh").size(14), Message::RefreshDashboard).padding([8, 16]),
        );
    }
    let page: Element<'_, Message> = match app.page {
        Page::Overview => dashboard(app),
        Page::Telemetry => {
            let mut body = column![primary_actions(app)].spacing(12);
            for (idx, state) in app.settings.iter().enumerate() {
                body = body.push(setting_card(app, idx, state));
            }
            body.push(verify_panel(app)).into()
        }
        Page::Cleanup => column![clear_logs_section(app), temp_section(app)]
            .spacing(16)
            .into(),
        Page::Nvidia => section(column![nvidia_section(app)]),
        Page::Checksums => app.checksums.view(app.is_dark()).map(Message::Checksum),
        Page::Hosts => app.hosts.view(app.is_dark()),
        Page::Shortcuts => links_section(app),
        Page::Settings => column![
            section(column![settings_body(app)]),
            section(column![
                text(crate::identity::PRODUCT_NAME).font(bold()).size(15),
                text(format!(
                    "Version {}   ·   {}",
                    env!("CARGO_PKG_VERSION"),
                    if app.elevated {
                        "Administrator"
                    } else {
                        "Standard user"
                    }
                ))
                .size(13),
                text(disclaimer::SHORT).size(13),
                wrap_row(vec![
                    small_btn("View disclaimer", Message::ShowDisclaimer),
                    small_btn("Minimize to tray", Message::MinimizeToTray),
                    small_btn("Quit app", Message::Quit)
                ])
            ])
        ]
        .spacing(16)
        .into(),
    };
    let content = column![
        container(top)
            .padding(iced::Padding::new(pad as f32).bottom(15))
            .width(Length::Fill),
        scrollable(
            container(page)
                .width(Length::Fill)
                .padding(iced::Padding::new(pad as f32).top(0))
        )
        .id("page")
        .height(Length::Fill)
        .width(Length::Fill),
        footer(app)
    ]
    .height(Length::Fill)
    .width(Length::Fill);
    let body = super::navigation::layout(app, content.into());
    let mut layers = vec![container(body)
        .style(move |_| container::Style::from(paint.panel))
        .into()];
    if app.confirm.is_some() {
        layers.push(opaque(confirm_overlay(app)));
    }
    stack(layers)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn primary_actions(app: &App) -> Element<'_, Message> {
    let mut buttons = vec![primary_btn("Verify status", Message::Verify).into()];
    if app.elevated {
        buttons.push(secondary_btn("Block all", Message::TurnAllOff).into());
        buttons.push(secondary_btn("Allow all", Message::TurnAllOn).into());
    } else {
        buttons.push(primary_btn("Restart as administrator", Message::RestartElevated).into());
    }
    section(column![
        text("Windows data collection").size(18).font(bold()),
        text("An enabled switch allows collection. Bulk actions affect only the Windows settings on this page.").size(14),
        wrap_row(buttons)
    ])
}

fn footer(app: &App) -> Element<'_, Message> {
    let p = ThemePaint::get(app.is_dark());
    let color = if app.status_ok {
        p.text_muted
    } else {
        status_err_color()
    };
    let mut bar =
        row![
            container(scrollable(text(&app.status).size(13).color(color)).width(Length::Fill))
                .max_height(50)
                .width(Length::Fill)
        ]
        .align_y(Alignment::Center)
        .spacing(10);
    if !app.compact {
        bar = bar
            .push(
                button(text("Minimize to tray").size(13))
                    .style(button::text)
                    .on_press(Message::MinimizeToTray),
            )
            .push(
                button(text("Quit").size(13))
                    .style(button::text)
                    .on_press(Message::Quit),
            );
    }
    container(bar)
        .width(Length::Fill)
        .padding([7, 16])
        .style(move |_| container::Style::from(p.card))
        .into()
}

fn disclaimer_view(_app: &App) -> Element<'_, Message> {
    let already = disclaimer::is_accepted();
    let actions: Element<Message> = if already {
        row![
            Space::new().width(Length::Fill),
            secondary_btn("Close", Message::CloseDisclaimer),
        ]
        .width(Length::Fill)
        .into()
    } else {
        row![
            Space::new().width(Length::Fill),
            danger_btn("Quit", Message::Quit),
            primary_btn(
                "I understand and accept — continue",
                Message::AcceptDisclaimer
            ),
        ]
        .spacing(8)
        .width(Length::Fill)
        .into()
    };

    container(
        column![
            text("Disclaimer & liability waiver").size(24).font(bold()),
            text(disclaimer::SHORT).size(13).color(disclaimer_color()),
            scrollable(text(disclaimer::FULL).size(14))
                .height(Length::Fill)
                .width(Length::Fill),
            actions,
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(24),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn confirm_overlay(app: &App) -> Element<'_, Message> {
    let Some(prompt) = app.confirm.as_ref() else {
        return Space::new().width(Length::Fill).height(Length::Fill).into();
    };

    let action = if prompt.danger {
        danger_btn(
            text(prompt.action_label.as_str()).size(13),
            Message::ConfirmAccept,
        )
    } else {
        primary_btn(
            text(prompt.action_label.as_str()).size(13),
            Message::ConfirmAccept,
        )
    };

    container(
        container(
            column![
                text(&prompt.title).size(18),
                text(&prompt.body)
                    .size(13)
                    .color(ThemePaint::get(app.is_dark()).text_muted),
                rule::horizontal(1),
                row![
                    Space::new().width(Length::Fill),
                    secondary_btn("Cancel", Message::ConfirmCancel),
                    action,
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            ]
            .spacing(12)
            .width(Length::Fill)
            .padding(20),
        )
        .width(Length::Fixed(460.0))
        .style(|theme: &Theme| container::Style {
            background: Some(iced::Background::Color(match theme {
                Theme::Dark => Color::from_rgb(0.14, 0.16, 0.19),
                _ => Color::WHITE,
            })),
            border: iced::Border {
                color: match theme {
                    Theme::Dark => Color::from_rgb(0.28, 0.32, 0.36),
                    _ => Color::from_rgb(0.78, 0.80, 0.84),
                },
                width: 1.0,
                radius: theme::BUTTON_RADIUS.into(),
            },
            ..Default::default()
        }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .style(|_| container::Style {
        background: Some(iced::Background::Color(Color::from_rgba(
            0.0, 0.0, 0.0, 0.5,
        ))),
        ..Default::default()
    })
    .into()
}

fn settings_body(app: &App) -> Element<'_, Message> {
    let mut theme_items: Vec<Element<Message>> = Vec::new();
    for pref in ThemePref::ALL {
        let selected = app.theme_pref == pref;
        let label = if pref == ThemePref::System {
            if prefs::system_apps_dark() {
                "System (dark)".to_string()
            } else {
                "System (light)".to_string()
            }
        } else {
            pref.label().to_string()
        };
        let btn = if selected {
            secondary_btn_idle(text(label).size(14))
                .style(|t, _| theme::btn_primary(t, button::Status::Active))
        } else {
            secondary_btn(text(label).size(14), Message::SetTheme(pref))
        };
        theme_items.push(btn.into());
    }

    let startup = row![
        checkbox(app.integration.run_at_startup).on_toggle(Message::SetStartup),
        text("Open TLUW when I sign in").size(14),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let post = row![
        checkbox(app.integration.post_update).on_toggle(Message::SetPostUpdate),
        text("Re-apply lockdown after Windows Update (scheduled task)").size(14),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let cfg = &app.cleanup_schedule.config;
    let mut interval_items: Vec<Element<Message>> = Vec::new();
    for iv in CleanupInterval::ALL {
        let selected = cfg.interval == iv;
        let btn = if selected {
            secondary_btn_idle(text(iv.label()).size(14))
                .style(|t, _| theme::btn_primary(t, button::Status::Active))
        } else {
            secondary_btn(text(iv.label()).size(14), Message::SetCleanupInterval(iv))
        };
        interval_items.push(btn.into());
    }

    let schedule_status = if app.cleanup_schedule.task_registered && cfg.is_active() {
        format!("Task registered · {}", cfg.summary_line())
    } else if cfg.is_active() {
        "Prefs saved — task not registered yet (needs Administrator).".to_string()
    } else {
        "Cleanup schedule is off.".to_string()
    };

    let mut col = column![
        text("Appearance").size(17).font(bold()),
        text("Use the system theme, or lock light/dark for this app.")
            .size(14)
            .color(ThemePaint::get(app.is_dark()).text_muted),
        wrap_row(theme_items),
        rule::horizontal(1),
        text("Automation").size(17).font(bold()),
        text(
            "Optional: open the app at logon, and re-run lockdown after Windows Update \
             (Event ID 19) with a logon backup."
        )
        .size(14)
        .color(ThemePaint::get(app.is_dark()).text_muted),
        startup,
        post,
    ]
    .spacing(6);

    if !app.elevated {
        col = col.push(
            text("Post-update and cleanup tasks require Administrator.")
                .size(14)
                .color(elevated_warn()),
        );
    }

    col = col.push(rule::horizontal(1));
    col = col.push(text("Scheduled cleanup").size(17).font(bold()));
    col = col.push(
        text(
            "Clear selected logs and/or temp on an interval, at logon (startup), \
             or at session end (logoff). Uses Windows Task Scheduler.",
        )
        .size(14)
        .color(ThemePaint::get(app.is_dark()).text_muted),
    );
    col = col.push(
        text(schedule_status)
            .size(13)
            .color(ThemePaint::get(app.is_dark()).text_muted),
    );
    col = col.push(text("What to clear").size(14));
    col = col.push(
        row![
            checkbox(cfg.clear_safe_logs).on_toggle(Message::SetCleanupClearSafe),
            text("Safe logs").size(14),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    col = col.push(
        row![
            checkbox(cfg.clear_all_logs).on_toggle(Message::SetCleanupClearAll),
            text("All logs (includes Diagnosis / Security)").size(14),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    col = col.push(
        row![
            checkbox(cfg.clear_temp).on_toggle(Message::SetCleanupClearTemp),
            text("Temp folders").size(14),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    col = col.push(text("When").size(14));
    col = col.push(
        text("Interval")
            .size(13)
            .color(ThemePaint::get(app.is_dark()).text_muted),
    );
    col = col.push(wrap_row(interval_items));
    if let Some(next) = cleanup_schedule::describe_next_interval(cfg.interval) {
        col = col.push(text(next).size(14).color(Color::from_rgb(0.35, 0.55, 0.40)));
        if let Some(sched) = app.cleanup_schedule.scheduler_next.as_ref() {
            col = col.push(
                text(format!("Task Scheduler next run: {sched}"))
                    .size(13)
                    .color(ThemePaint::get(app.is_dark()).text_muted),
            );
        }
        col = col.push(
            text("Scheduled runs clear without asking for confirmation.")
                .size(13)
                .color(ThemePaint::get(app.is_dark()).text_muted),
        );
    }
    col = col.push(
        row![
            checkbox(cfg.on_logon).on_toggle(Message::SetCleanupOnLogon),
            text("At user logon (startup)").size(14),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    col = col.push(
        row![
            checkbox(cfg.on_session_end).on_toggle(Message::SetCleanupOnSessionEnd),
            text("At session end / logoff (best-effort)").size(14),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    col = col.push(
        text(
            "True power-off shutdown is not reliably hookable for a user-scoped task; \
             session end is the practical substitute.",
        )
        .size(13)
        .color(ThemePaint::get(app.is_dark()).text_muted),
    );
    if cfg.is_active() || app.cleanup_schedule.task_registered {
        col = col.push(secondary_btn(
            text("Disable cleanup schedule").size(14),
            Message::DisableCleanupSchedule,
        ));
    }

    col = col.push(rule::horizontal(1));
    col = col.push(text("System tray").size(17).font(bold()));
    col = col.push(
        text(
            "Closing the window (X) always hides to the tray. Quit exits the app completely. \
             Prefer keeping the tray icon enabled so you can reopen quickly.",
        )
        .size(14)
        .color(ThemePaint::get(app.is_dark()).text_muted),
    );
    col = col.push(
        row![
            checkbox(app.tray_enabled).on_toggle(Message::SetTrayEnabled),
            text("Show system tray icon while the window is open").size(14),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    if app.tray_enabled {
        col = col.push(
            text("Tray menu: Open dashboard · Disable telemetry · Clear safe logs · Quit")
                .size(13)
                .color(ThemePaint::get(app.is_dark()).text_muted),
        );
    }

    col.into()
}

fn activity<'a>(days: &'a [DayTotals], p: &ThemePaint, compact: bool) -> Element<'a, Message> {
    use iced::widget::tooltip;
    let max = days.iter().map(DayTotals::total_bytes).max().unwrap_or(0);
    if max == 0 {
        return text("Cleanup history will appear after you free space.")
            .size(14)
            .color(p.text_muted)
            .into();
    }
    let dark = p.dark;
    let mut bars = Row::new()
        .width(Length::Fill)
        .spacing(if compact { 4 } else { 10 });
    for (i, d) in days.iter().enumerate() {
        let part = |value: u64, color: Color| {
            container(Space::new())
                .width(Length::Fill)
                .height(value as f32 / max as f32 * 92.)
                .style(move |_| container::Style::from(color))
        };
        let label = if !compact || i % 3 == 1 {
            if compact {
                d.date.get(8..).unwrap_or("")
            } else {
                d.date.get(5..).unwrap_or("")
            }
        } else {
            ""
        };
        let bar = column![
            container(column![
                Space::new().height(Length::Fill),
                part(d.temp_bytes, Color::from_rgb8(93, 141, 211)),
                part(d.logs_bytes, Color::from_rgb8(23, 181, 154)),
            ])
            .width(Length::Fill)
            .height(92)
            .style(move |_| container::Style::from(if dark {
                Color::from_rgb8(44, 55, 71)
            } else {
                Color::from_rgb8(239, 244, 249)
            })),
            text(label)
                .size(if compact { 10 } else { 11 })
                .color(p.text_muted)
                .wrapping(text::Wrapping::None)
        ]
        .spacing(6)
        .width(Length::Fill)
        .align_x(Alignment::Center);
        let tip = format!(
            "{}   ·   {} total\nLogs   {}\nTemporary files   {}",
            d.date,
            cleanup_history::format_size(d.total_bytes()),
            cleanup_history::format_size(d.logs_bytes),
            cleanup_history::format_size(d.temp_bytes)
        );
        bars = bars.push(
            tooltip(bar, text(tip).size(13), tooltip::Position::Top)
                .style(container::rounded_box)
                .padding(10),
        );
    }
    bars.into()
}

fn dashboard(app: &App) -> Element<'_, Message> {
    let p = ThemePaint::get(app.is_dark());
    let off = app.settings.iter().filter(|s| !s.active).count();
    let total = app.settings.len();
    let on = total - off;
    let (logs, temp) = app.lifetime;
    let stamp = crate::win_cmd::local_stamp();
    let today = app
        .cleanup_days
        .last()
        .filter(|day| stamp.starts_with(&day.date))
        .cloned()
        .unwrap_or_default();
    let metric = |label: &'static str, value: String, detail: String| {
        container(
            column![
                text(label).size(14).color(p.text_muted),
                text(value)
                    .font(bold())
                    .size(if app.compact { 22 } else { 28 })
                    .color(p.text_strong),
                text(detail).size(13).color(p.text_muted)
            ]
            .spacing(5),
        )
        .width(Length::Fill)
    };
    let mut segments = Row::new().width(Length::Fill).spacing(5);
    for i in 0..total {
        let color = if i < off {
            Color::from_rgb8(23, 181, 154)
        } else {
            p.track
        };
        segments = segments.push(container(Space::new()).height(9).width(Length::Fill).style(
            move |_| container::Style {
                background: Some(color.into()),
                border: iced::Border {
                    radius: 3.into(),
                    ..Default::default()
                },
                ..Default::default()
            },
        ));
    }
    let summary = section(column![
        text("Windows telemetry").size(18).font(bold()),
        row![
            text(format!("{off} of {total} blocked"))
                .size(24)
                .font(bold()),
            Space::new().width(Length::Fill),
            text(format!("{on} allowed")).size(14).color(p.text_muted)
        ]
        .align_y(Alignment::Center),
        segments,
        wrap_row(vec![
            primary_btn(
                text("Manage telemetry").size(14),
                Message::Navigate(Page::Telemetry)
            )
            .padding([9, 14])
            .into(),
            secondary_btn(text("Verify status").size(14), Message::Verify)
                .padding([9, 14])
                .into()
        ]),
    ]);
    let card = |title: &'static str, detail: &'static str, page: Page| {
        button(
            row![
                column![
                    text(title).font(bold()).size(16),
                    text(detail).size(13).color(p.text_muted)
                ]
                .spacing(4)
                .width(Length::Fill),
                text("→").size(20)
            ]
            .align_y(Alignment::Center)
            .spacing(8),
        )
        .padding(16)
        .width(Length::Fill)
        .style(theme::btn_secondary)
        .on_press(Message::Navigate(page))
    };
    let checks = card(
        "Verify a file",
        "Compare hashes or check a list",
        Page::Checksums,
    );
    let hosts = card(
        "Review hosts file",
        "Inspect local DNS overrides",
        Page::Hosts,
    );
    let tools: Element<'_, Message> = if app.compact {
        column![checks, hosts].spacing(10).into()
    } else {
        row![checks, hosts].spacing(14).into()
    };
    let chart = section(column![
        row![
            text("Storage cleanup")
                .size(18)
                .font(bold())
                .width(Length::Fill),
            small_btn("Open cleanup", Message::Navigate(Page::Cleanup))
        ]
        .align_y(Alignment::Center),
        row![
            metric(
                "Freed today",
                cleanup_history::format_size(today.total_bytes()),
                format!(
                    "{} logs  ·  {} temp",
                    cleanup_history::format_size(today.logs_bytes),
                    cleanup_history::format_size(today.temp_bytes)
                )
            ),
            metric(
                "Freed all time",
                cleanup_history::format_size(logs.saturating_add(temp)),
                format!(
                    "{} logs  ·  {} temp",
                    cleanup_history::format_size(logs),
                    cleanup_history::format_size(temp)
                )
            )
        ]
        .spacing(12),
        rule::horizontal(1),
        text("Recent cleanup activity   ·   Hover for details")
            .size(13)
            .color(p.text_muted),
        activity(&app.cleanup_days, &p, app.compact),
        wrap_row(vec![
            text("● Logs     ").size(13).color(off_color(p.dark)).into(),
            text("● Temporary files")
                .size(13)
                .color(Color::from_rgb8(80, 137, 200))
                .into(),
        ])
    ]);
    column![summary, tools, chart].spacing(16).into()
}

fn details_button<'a>(
    hidden: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    small_btn(
        if hidden {
            "Show details"
        } else {
            "Hide details"
        },
        on_toggle(!hidden),
    )
}

fn verify_panel(app: &App) -> Element<'_, Message> {
    let theme = ThemePaint::get(app.is_dark());
    let flash = app.verify_flash();
    let stamp = if app.verify_stamp.is_empty() {
        "live status".to_string()
    } else {
        format!("as of {}", app.verify_stamp)
    };

    let mut col = column![
        wrap_row(vec![
            text("Verified values").size(14).into(),
            text(stamp).size(11).color(theme.text_muted).into(),
            small_btn("Re-check", Message::Verify),
            details_button(app.hide_verify, Message::HideVerify),
        ]),
        text(
            "Live values Windows reports for each field this app can change. \
             Verify status refreshes this table from the system (read-only).",
        )
        .size(12)
        .color(theme.text_muted),
    ]
    .spacing(6)
    .width(Length::Fill);

    if !app.hide_verify {
        let rows: Vec<VerifyRow> = app
            .settings
            .iter()
            .map(|s| VerifyRow {
                setting: s.id.cli_name().to_string(),
                state: if s.active { "ON" } else { "OFF" }.to_string(),
                collecting: s.active,
                value: s.note.clone(),
            })
            .collect();

        if rows.is_empty() {
            col = col.push(
                text("No settings loaded yet.")
                    .size(11)
                    .color(theme.text_muted),
            );
        } else {
            col = col.push(verify_table(rows, theme.dark));
        }
    }

    section_with_flash(col, flash)
}

fn setting_card<'a>(app: &'a App, idx: usize, state: &'a SettingState) -> Element<'a, Message> {
    let id = state.id;
    let active = state.active;
    let p = ThemePaint::get(app.is_dark());
    let mut head = row![
        text(id.title()).size(16).font(bold()).width(Length::Fill),
        text(if active { "Allowed" } else { "Blocked" })
            .size(14)
            .color(if active {
                on_color(p.dark)
            } else {
                off_color(p.dark)
            })
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    if app.elevated {
        head = head.push(
            toggler(active)
                .size(21)
                .on_toggle(move |active| Message::ToggleSetting { id, active }),
        );
    }
    let open = app.expanded[idx];
    let details = column![
        text(id.explanation()).size(14),
        text(id.detail()).size(13).color(p.text_muted),
        text(format!("Command-line name   {}", id.cli_name()))
            .size(13)
            .color(p.text_muted),
        small_btn("Verify this setting", Message::VerifyOne(id)),
    ]
    .spacing(8);
    section_with_flash(
        column![
            head,
            text(&state.note).size(13).color(p.text_muted),
            accordion(
                if open {
                    "Hide details"
                } else {
                    "What does this control?"
                },
                None,
                open,
                &app.setting_anims[idx],
                app.anim_now,
                144.,
                Message::ToggleExpand(idx),
                Some(details.into())
            )
        ],
        app.verify_flash(),
    )
}

fn location<'a>(
    label: &'static str,
    details: Option<String>,
    open: Message,
    clear: Option<Message>,
    danger: bool,
) -> Element<'a, Message> {
    let mut info = column![text(label).size(14).font(bold())]
        .spacing(4)
        .width(Length::Fill);
    if let Some(detail) = details {
        info = info.push(text(detail).size(13))
    }
    let mut row = row![info, small_btn("Open", open)]
        .align_y(Alignment::Center)
        .spacing(8);
    if let Some(action) = clear {
        row = row.push(
            button(text("Clear").size(13))
                .style(if danger {
                    theme::btn_danger
                } else {
                    theme::btn_secondary
                })
                .on_press(action),
        );
    }
    column![rule::horizontal(1), row].spacing(10).into()
}

fn clear_logs_section(app: &App) -> Element<'_, Message> {
    let mut body = column![
        text("Windows logs").size(18).font(bold()),
        text(
            "Open a location to inspect it. Clearing requires confirmation and skips locked files."
        )
        .size(14),
        wrap_row(vec![
            small_btn("Refresh sizes", Message::RefreshLogStatus),
            details_button(app.hide_log_details, Message::HideLogDetails)
        ]),
    ];
    if !app.elevated {
        body = body.push(
            text("Restart as administrator to clear logs.")
                .size(14)
                .color(elevated_warn()),
        )
    }
    if !app.last_clear_report.is_empty() {
        body = body.push(text(&app.last_clear_report).size(13))
    }
    for action in log_cleanup::ALL {
        if !app
            .clear_available
            .iter()
            .find(|(id, _)| *id == action.id)
            .map(|(_, v)| *v)
            .unwrap_or_else(|| action.is_available())
        {
            continue;
        }
        let detail = app
            .log_status
            .get(action.id)
            .filter(|_| !app.hide_log_details)
            .map(|s| {
                format!(
                    "{} items   ·   {}",
                    s.files,
                    log_cleanup::format_bytes(s.bytes)
                )
            });
        body = body.push(location(
            action.title,
            detail,
            Message::OpenLog(action.id),
            app.elevated.then_some(Message::RequestClearLog(action.id)),
            action.dangerous,
        ));
    }
    if app.elevated {
        body = body.push(rule::horizontal(1)).push(wrap_row(vec![
            secondary_btn("Clear safe logs", Message::RequestClearAllSafe).into(),
            danger_btn("Clear all logs", Message::RequestClearAllLogs).into(),
        ]));
    }
    section(body)
}

fn temp_section(app: &App) -> Element<'_, Message> {
    let mut body = column![
        text("Temporary files").size(18).font(bold()),
        wrap_row(vec![
            small_btn("Refresh sizes", Message::RefreshTempStatus),
            details_button(app.hide_temp_details, Message::HideTempDetails)
        ])
    ];
    if !app.last_temp_report.is_empty() {
        body = body.push(text(&app.last_temp_report).size(13))
    }
    let mut allow_all = true;
    for target in temp_cleanup::ALL {
        if !app
            .temp_available
            .iter()
            .find(|(id, _)| *id == target.id)
            .map(|(_, v)| *v)
            .unwrap_or_else(|| target.is_available())
        {
            continue;
        }
        let detail = app
            .temp_status
            .get(target.id)
            .filter(|_| !app.hide_temp_details)
            .map(|s| {
                format!(
                    "{} files   ·   {}",
                    s.files,
                    log_cleanup::format_bytes(s.bytes)
                )
            });
        let can_clear = app.elevated || !target.needs_admin;
        allow_all &= can_clear;
        body = body.push(location(
            target.title,
            detail,
            Message::OpenTemp(target.id),
            can_clear.then_some(Message::RequestClearTemp(target.id)),
            false,
        ));
    }
    if allow_all {
        body = body.push(rule::horizontal(1)).push(secondary_btn(
            "Clear all temporary files",
            Message::RequestClearTempAll,
        ));
    }
    section(body)
}

fn nvidia_badge(app: &App) -> Element<'_, Message> {
    let (label, color) = match app.nvidia.allowed {
        Ok(true) => ("NvTopps logging ON", on_color(app.is_dark())),
        Ok(false) => ("NvTopps logging OFF", off_color(app.is_dark())),
        Err(_) => ("NvTopps unavailable", elevated_warn()),
    };
    text(label).size(13).color(color).into()
}

fn nvidia_section(app: &App) -> Element<'_, Message> {
    use crate::nvidia::Startup;
    let status = &app.nvidia;
    let mut controls = vec![
        nvidia_badge(app),
        small_btn("Verify status", Message::RefreshNvidia),
    ];
    if let Ok(on) = status.allowed {
        if app.elevated {
            controls.push(toggler(on).size(18).on_toggle(Message::SetNvtopps).into());
            controls.push(small_btn(
                if on {
                    "Disable logging"
                } else {
                    "Restore default"
                },
                Message::SetNvtopps(!on),
            ));
        }
    }
    let mut col = column![
        text("Application logging").font(bold()).size(18),
        wrap_row(controls)
    ]
    .spacing(12);
    if !app.elevated {
        col = col.push(small_btn(
            "Restart as Administrator",
            Message::RestartElevated,
        ));
    }
    if let Err(reason) = &status.allowed {
        col = col.push(text(reason).size(14));
    } else {
        col = col.push(text(crate::nvidia::WARNING).size(14));
    }
    col = col.push(text(crate::nvidia::LOG).size(14).wrapping(text::Wrapping::WordOrGlyph))
        .push(text(&status.log).size(14).wrapping(text::Wrapping::WordOrGlyph))
        .push(text("Updates every 5 seconds. ON/OFF shows the plugin setting. Check writes in Resource Monitor → Disk.").size(14))
        .push(rule::horizontal(1))
        .push(text("Optional NVIDIA services").font(bold()).size(18))
        .push(text("Display Container LS stays enabled. Note each startup mode before disabling.").size(14));
    for &(service, mode, state) in &status.services {
        let runtime = match state {
            "Running" => text("ON · Running").color(on_color(app.is_dark())),
            "Stopped" => text("OFF · Stopped").color(off_color(app.is_dark())),
            _ => text(state),
        };
        let mut items = vec![
            text(service.title()).font(bold()).size(16).into(),
            runtime.size(14).into(),
            text(mode.label()).size(14).into(),
        ];
        if app.elevated {
            for &target in mode.choices() {
                let label = match target {
                    Startup::Disabled => "Disable",
                    Startup::Automatic => "Start automatically",
                    Startup::Manual => "Set manual",
                    _ => continue,
                };
                items.push(small_btn(label, Message::SetService(service, target)));
            }
        }
        col = col
            .push(rule::horizontal(1))
            .push(wrap_row(items))
            .push(text(service.impact()).size(14));
    }
    col.push(rule::horizontal(1))
        .push(text("Check idle writes for NVDisplay.Container.exe, nvcontainer.exe and FvContainer.System.exe.").size(14))
        .push(wrap_row(vec![
            small_btn("Resource Monitor", Message::OpenLink("resource-monitor")),
            small_btn("Services", Message::OpenLink("services")),
            small_btn("Installed apps", Message::OpenLink("installed-apps")),
        ])).padding(6).into()
}
fn links_section(app: &App) -> Element<'_, Message> {
    let p = ThemePaint::get(app.is_dark());
    let mut body = column![
        iced::widget::text_input("Search tools and folders", &app.link_query)
            .padding(12)
            .size(15)
            .on_input(Message::SearchLinks),
        small_btn("Refresh availability", Message::RefreshLinks)
    ];
    let query = app.link_query.trim().to_lowercase();
    let mut found = false;
    for link in system_links::ALL {
        if !(link.title.to_lowercase().contains(&query)
            || link.description.to_lowercase().contains(&query))
        {
            continue;
        }
        found = true;
        let available = app
            .link_available
            .iter()
            .find(|(id, _)| *id == link.id)
            .map(|(_, v)| *v)
            .unwrap_or_else(|| link.is_available());
        body = body.push(rule::horizontal(1)).push(
            row![
                column![
                    text(link.title).size(15).font(bold()),
                    text(link.description)
                        .size(13)
                        .color(p.text_muted)
                        .wrapping(text::Wrapping::WordOrGlyph)
                ]
                .width(Length::Fill)
                .spacing(4),
                button(text(if available { "Open" } else { "Unavailable" }).size(13))
                    .padding([7, 12])
                    .style(theme::btn_secondary)
                    .on_press_maybe(available.then_some(Message::OpenLink(link.id)))
            ]
            .spacing(14)
            .align_y(Alignment::Center),
        );
    }
    if !found {
        body = body.push(text("No matching shortcuts. Try a different name.").size(14));
    }
    section(body)
}
