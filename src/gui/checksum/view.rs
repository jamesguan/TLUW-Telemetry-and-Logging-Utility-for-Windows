use super::{Action, State, ALGORITHMS};
use crate::gui::theme::{self, ThemePaint};
use iced::{
    widget::{
        button, column, container, pick_list, progress_bar, row, rule, text, text_input, Column,
        Row, Space,
    },
    Color, Element, Font, Length,
};

const PAGE: usize = 20;
fn control(label: &'static str, action: Action, enabled: bool) -> Element<'static, Action> {
    button(text(label).size(14))
        .padding([9, 14])
        .style(theme::btn_secondary)
        .on_press_maybe(enabled.then_some(action))
        .into()
}
fn panel<'a>(body: Column<'a, Action>, paint: &ThemePaint) -> Element<'a, Action> {
    let bg = paint.card;
    let stroke = paint.card_stroke;
    container(body.spacing(12).width(Length::Fill))
        .padding(16)
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: iced::Border {
                radius: 12.into(),
                width: 1.,
                color: stroke,
            },
            ..Default::default()
        })
        .into()
}
impl State {
    pub fn view(&self, dark: bool) -> Element<'_, Action> {
        use Action::*;
        let paint = ThemePaint::get(dark);
        let muted = if dark {
            Color::from_rgb8(172, 187, 205)
        } else {
            paint.text_muted
        };
        let red = if dark {
            Color::from_rgb8(255, 152, 145)
        } else {
            Color::from_rgb8(177, 42, 47)
        };
        let green = if dark {
            Color::from_rgb8(98, 222, 191)
        } else {
            Color::from_rgb8(0, 110, 90)
        };
        let count = self.entries.len();
        let running = self.job.is_some();
        let idle = !running && !self.dialog && self.last_drop.is_none();
        let mut actions = Row::new()
            .spacing(8)
            .push(
                button(text("Choose files").size(14))
                    .padding([9, 14])
                    .style(theme::btn_primary)
                    .on_press_maybe(idle.then_some(Choose(false))),
            )
            .push(control("Open list", Choose(true), idle));
        if count > 0 {
            actions = actions.push(control("Clear", Clear, idle));
        }
        let mut form = column![
            text("Choose what to check")
                .font(crate::gui::navigation::bold())
                .size(18),
            text("Drop files here or open a checksum list to verify a batch.")
                .size(14)
                .color(muted),
            actions.wrap()
        ];
        if let Some(path) = &self.list {
            form = form.push(
                text(format!("List   ·   {}", path.display()))
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .size(13)
                    .color(muted),
            );
        } else if count == 1 {
            let mut field = text_input(
                "Paste an expected hash to verify (optional)",
                &self.expected,
            )
            .size(14)
            .padding(10);
            if idle {
                field = field.on_input(Expected)
            }
            form = form.push(field);
            if self.invalid() {
                form = form.push(
                    text("Enter 32, 40, 64, 96 or 128 hexadecimal characters.")
                        .size(13)
                        .color(red),
                );
            }
        }
        if count > 0 {
            let mut controls = Row::new().spacing(10).align_y(iced::Alignment::Center);
            if !self.verifying() && idle {
                controls = controls.push(
                    pick_list(ALGORITHMS, Some(self.method), Method)
                        .text_size(14)
                        .padding(9),
                );
            }
            if running {
                controls =
                    controls.push(button("Cancel").style(theme::btn_danger).on_press(Cancel));
            } else {
                controls = controls.push(
                    button(
                        text(if self.verifying() {
                            "Verify"
                        } else {
                            "Calculate"
                        })
                        .size(14),
                    )
                    .padding([10, 20])
                    .style(theme::btn_primary)
                    .on_press_maybe((idle && !self.invalid()).then_some(Run)),
                );
            }
            if self.can_save() {
                controls = controls.push(control("Save list", Save, idle));
            }
            form = form.push(controls.wrap());
        }
        if running {
            let percent = (100. * self.done as f32 + self.percent as f32) / count as f32;
            form = form.push(progress_bar(0.0..=100., percent).girth(6)).push(
                text(format!(
                    "Checking file {} of {count}   ·   {percent:.0}%",
                    (self.done + 1).min(count)
                ))
                .size(14),
            );
        }
        if !self.notice.is_empty() {
            form = form.push(
                text(&self.notice)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .size(14)
                    .color(if self.error { red } else { paint.text_strong }),
            );
        }
        let mut body = column![panel(form, &paint)].spacing(14);
        if count > 0 {
            let start = self.page * PAGE;
            let mut heading = Row::new()
                .align_y(iced::Alignment::Center)
                .spacing(6)
                .push(
                    text(format!("{count} file{}", if count == 1 { "" } else { "s" }))
                        .size(17)
                        .font(crate::gui::navigation::bold()),
                )
                .push(Space::new().width(Length::Fill));
            if count > PAGE {
                heading = heading
                    .push(text(format!("{} / {}", self.page + 1, count.div_ceil(PAGE))).size(13))
                    .push(control(
                        "Back",
                        Page(self.page.saturating_sub(1)),
                        start > 0,
                    ))
                    .push(control("Next", Page(self.page + 1), start + PAGE < count));
            }
            let mut results = column![heading];
            for (i, e) in self.entries.iter().enumerate().skip(start).take(PAGE) {
                let (status, color) = match &e.actual {
                    Some(Err(msg)) => (msg.as_str(), red),
                    Some(Ok(_)) if e.mismatch() => ("Mismatch", red),
                    Some(Ok(_)) if e.expected.is_some() => ("Match", green),
                    Some(Ok(_)) => ("Hashed", green),
                    None if running && i == self.done => ("Checking", paint.text_strong),
                    None if running => ("Pending", muted),
                    None => ("Ready", muted),
                };
                let mut item = column![
                    text(e.path.display().to_string())
                        .size(14)
                        .wrapping(text::Wrapping::WordOrGlyph),
                    row![
                        text(e.method(self.method)).size(13).color(muted),
                        text(status).size(14).color(color)
                    ]
                    .spacing(12)
                ]
                .spacing(6);
                if let Some(want) = &e.expected {
                    item = item.push(
                        text(format!("Expected\n{want}"))
                            .wrapping(text::Wrapping::Glyph)
                            .font(Font::MONOSPACE)
                            .size(13)
                            .color(muted),
                    );
                }
                if let Some(Ok(hash)) = &e.actual {
                    item = item
                        .push(
                            text(format!("Calculated\n{hash}"))
                                .wrapping(text::Wrapping::Glyph)
                                .font(Font::MONOSPACE)
                                .size(13),
                        )
                        .push(
                            button(text("Copy hash").size(12))
                                .style(theme::btn_secondary)
                                .on_press(Copy(i)),
                        );
                }
                results = results.push(rule::horizontal(1)).push(item);
            }
            body = body.push(panel(results, &paint));
        } else {
            let help = column![
                text("Verify a download").size(17).font(crate::gui::navigation::bold()),
                text("Choose one file and paste the publisher’s checksum. The algorithm is detected automatically.").size(14).color(muted),
                rule::horizontal(1),
                text("Create a checksum list").size(17).font(crate::gui::navigation::bold()),
                text("Select files, choose an algorithm and calculate their hashes. Save the list to check those files again later.").size(14).color(muted),
                text("SHA256   ·   SHA512   ·   SHA384   ·   SHA1   ·   MD5").size(13).color(green)
            ];
            body = body.push(panel(help, &paint));
        }
        body.push(
            text("A match confirms file integrity. It does not rule out malware.")
                .size(13)
                .color(muted),
        )
        .into()
    }
}
