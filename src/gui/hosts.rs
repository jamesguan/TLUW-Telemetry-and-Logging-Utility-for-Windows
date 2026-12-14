use super::{message::Message, theme::ThemePaint};
#[cfg(test)]
mod tests;
use iced::{
    widget::{button, column, container, row, rule, text, Column},
    Color, Element, Font, Length, Task,
};
use std::{collections::BTreeMap, fs::File, io::Read, net::IpAddr, process::Command, sync::Arc};

const PATH: &str = r"C:\Windows\System32\drivers\etc\hosts";
const MAX_BYTES: u64 = 16 * 1024 * 1024;
const DISPLAY: usize = 50;
type Mappings = BTreeMap<(String, IpAddr), usize>;

#[derive(Default, Debug)]
struct Findings {
    count: usize,
    lines: Vec<String>,
}
impl Findings {
    fn add(&mut self, line: usize, reason: impl std::fmt::Display) {
        self.count += 1;
        if self.lines.len() < DISPLAY {
            self.lines.push(format!("Line {line}  ·  {reason}"));
        }
    }
}

#[derive(Default, Debug)]
pub struct Report {
    mappings: Mappings,
    errors: Findings,
    priority: Findings,
    review: Findings,
    changes: Option<Findings>,
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 253
        && name.parse::<IpAddr>().is_err()
        && name.split('.').all(|s| {
            !s.is_empty()
                && s.len() <= 63
                && !s.starts_with('-')
                && !s.ends_with('-')
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}

fn sensitive(name: &str) -> bool {
    [
        "windowsupdate.com",
        "windowsupdate.microsoft.com",
        "update.microsoft.com",
        "defender.microsoft.com",
        "wdcp.microsoft.com",
        "wdcpalt.microsoft.com",
        "login.live.com",
        "login.microsoftonline.com",
        "account.microsoft.com",
        "accounts.google.com",
        "appleid.apple.com",
        "account.apple.com",
        "paypal.com",
    ]
    .iter()
    .any(|suffix| name == *suffix || name.strip_suffix(suffix).is_some_and(|p| p.ends_with('.')))
}

fn analyze(input: &str, previous: Option<&Report>) -> Result<Report, String> {
    let mut out = Report::default();
    let mut first = BTreeMap::new();
    for (i, raw) in input.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = i + 1;
        let content = raw.split('#').next().unwrap_or_default();
        let mut fields = content.split([' ', '\t']).filter(|s| !s.is_empty());
        let Some(address) = fields.next() else {
            continue;
        };
        let Ok(ip) = address.parse::<IpAddr>() else {
            out.errors
                .add(line, "Expected an IPv4 or IPv6 address first.");
            continue;
        };
        let mut fields = fields.peekable();
        if fields.peek().is_none() {
            out.errors.add(line, "Missing hostname after the address.");
        }
        for field in fields {
            let name = field
                .strip_suffix('.')
                .unwrap_or(field)
                .to_ascii_lowercase();
            if !valid_name(&name) {
                out.errors.add(line,format!("Invalid or unsupported hostname {:?}. Use a plain hostname without a URL or wildcard.",field.chars().take(80).collect::<String>()));
                continue;
            }
            if out.mappings.len() >= 250_000 {
                return Err("More than 250,000 mappings. Scan stopped without a verdict.".into());
            }
            if let Some(original) = out.mappings.get(&(name.clone(), ip)) {
                out.review
                    .add(line, format!("{name} → {ip} duplicates line {original}."));
                continue;
            }
            out.mappings.insert((name.clone(), ip), line);
            // A hostname may have one IPv4 and one IPv6 mapping without a conflict.
            let (other, original) = *first
                .entry((name.clone(), ip.is_ipv4()))
                .or_insert((ip, line));
            if other != ip {
                out.priority.add(line,format!("{name} → {ip} conflicts with {other} on line {original}. Check both addresses."));
            }
            let effective = match ip {
                IpAddr::V6(v) => v.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(ip),
                _ => ip,
            };
            if name == "localhost" || name.ends_with(".localhost") {
                if !effective.is_loopback() {
                    out.priority
                        .add(line, format!("{name} → {ip} points outside loopback."))
                }
            } else if sensitive(&name) {
                out.priority.add(line,format!("{name} → {ip} overrides a sign-in, payment or Windows service. Verify the change with your administrator."));
            } else if effective.is_unspecified() || effective.is_loopback() {
                out.review.add(line,format!("{name} → {ip} may block access or send traffic to this PC. Check your blocklist or development setup."));
            } else {
                out.review.add(
                    line,
                    format!(
                        "{name} → {ip} overrides DNS. Confirm this is the intended destination."
                    ),
                );
            }
        }
    }
    if let Some(old) = previous {
        let mut changes = Findings::default();
        for (key, &line) in &out.mappings {
            if !old.mappings.contains_key(key) {
                changes.add(line, format!("Added {} → {}", key.0, key.1))
            }
        }
        for (key, &line) in &old.mappings {
            if !out.mappings.contains_key(key) {
                changes.add(
                    line,
                    format!("Removed {} → {} (previous file)", key.0, key.1),
                )
            }
        }
        out.changes = Some(changes);
    }
    Ok(out)
}

fn scan(previous: Option<&Report>) -> Result<Arc<Report>, String> {
    let mut data = Vec::new();
    File::open(PATH)
        .and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut data))
        .map_err(|e| format!("Cannot read hosts file. {e}"))?;
    if data.len() as u64 > MAX_BYTES {
        return Err("Hosts file exceeds the 16 MiB scan limit.".into());
    }
    if data.contains(&0) {
        return Err("Unexpected null bytes. Check for UTF-16 or binary data.".into());
    }
    // Legacy Windows comments may contain non-UTF-8 characters.
    analyze(&String::from_utf8_lossy(&data), previous).map(Arc::new)
}

#[derive(Default)]
pub struct State {
    report: Option<Arc<Report>>,
    scanning: bool,
    error: Option<String>,
    editor: Option<String>,
}

impl State {
    pub fn validate(&mut self) -> Task<Message> {
        if self.scanning {
            return Task::none();
        }
        self.scanning = true;
        self.error = None;
        self.editor = None;
        let previous = self.report.clone();
        Task::perform(
            async move { scan(previous.as_deref()) },
            Message::HostsResult,
        )
    }
    pub fn finish(&mut self, result: Result<Arc<Report>, String>) {
        self.scanning = false;
        match result {
            Ok(report) => self.report = Some(report),
            Err(msg) => self.error = Some(msg),
        }
    }
    pub fn open(&mut self) {
        self.editor = Some(
            match File::open(PATH).and_then(|_| {
                Command::new(r"C:\Windows\System32\notepad.exe")
                    .arg(PATH)
                    .spawn()
            }) {
                Ok(_) => "After saving in Notepad, validate again to refresh the results.".into(),
                Err(e) => format!("Could not open the hosts file. {e}"),
            },
        );
    }

    pub fn view(&self, dark: bool) -> Element<'_, Message> {
        let paint = ThemePaint::get(dark);
        let red = if dark {
            Color::from_rgb8(255, 152, 145)
        } else {
            Color::from_rgb8(177, 42, 47)
        };
        let amber = if dark {
            Color::from_rgb8(255, 205, 125)
        } else {
            Color::from_rgb8(140, 82, 0)
        };
        let mut body = column![
            text("Local hostname overrides")
                .font(super::navigation::bold())
                .size(18),
            text(PATH)
                .size(14)
                .font(Font::MONOSPACE)
                .wrapping(text::Wrapping::WordOrGlyph),
            text(
                "Validation reads this file locally. It never edits the file or contacts a server."
            )
            .size(14),
            row![
                button(
                    text(if self.scanning {
                        "Checking…"
                    } else {
                        "Validate config"
                    })
                    .size(14)
                )
                .padding([10, 14])
                .style(super::theme::btn_primary)
                .on_press_maybe((!self.scanning).then_some(Message::ValidateHosts)),
                button(text("Open in Notepad").size(14))
                    .padding([10, 14])
                    .style(super::theme::btn_secondary)
                    .on_press(Message::OpenHosts)
            ]
            .spacing(8)
            .wrap(),
        ]
        .spacing(12);
        if let Some(msg) = &self.editor {
            body = body.push(text(msg).size(14))
        }
        if let Some(error) = &self.error {
            body = body.push(text(error).color(red))
        } else if !self.scanning {
            if let Some(r) = &self.report {
                body = body.push(rule::horizontal(1));
                if r.mappings.is_empty() && r.errors.count == 0 {
                    body = body.push(
                        text("No active overrides")
                            .font(super::navigation::bold())
                            .size(18)
                            .color(super::theme::off_color(dark)),
                    );
                    body = body.push(
                        text("The file is empty or contains only comments and blank lines.")
                            .size(14),
                    );
                } else {
                    body=body.push(text(format!("{} mappings   ·   {} errors   ·   {} priority flags   ·   {} to review",r.mappings.len(),r.errors.count,r.priority.count,r.review.count)).size(15));
                }
                body = section(body, "Syntax errors", &r.errors, red);
                body = section(body, "Check first", &r.priority, red);
                if let Some(diff) = &r.changes {
                    if diff.count == 0 {
                        body =
                            body.push(text("No mapping changes since the previous scan.").size(14))
                    } else {
                        body = section(
                            body,
                            "Changes since the previous scan",
                            diff,
                            paint.text_strong,
                        )
                    }
                } else {
                    body=body.push(text("This scan is the baseline for this session. Validate again to compare mappings.").size(14));
                }
                body = section(body, "Review overrides", &r.review, amber);
                if r.priority.count + r.review.count > 0 {
                    body=body.push(text("Development tools, VPNs and blocklists can add legitimate entries. Review flags before making changes.").size(13));
                }
            }
        }
        container(
            container(body.width(Length::Fill))
                .padding(16)
                .style(move |_| container::Style {
                    background: Some(paint.card.into()),
                    border: iced::Border {
                        radius: 12.into(),
                        width: 1.,
                        color: paint.card_stroke,
                    },
                    ..Default::default()
                }),
        )
        .width(Length::Fill)
        .into()
    }
}

fn section<'a>(
    mut body: Column<'a, Message>,
    label: &'static str,
    items: &'a Findings,
    color: Color,
) -> Column<'a, Message> {
    if items.count > 0 {
        body = body.push(rule::horizontal(1)).push(
            text(format!("{label} ({})", items.count))
                .size(17)
                .color(color),
        );
        for item in &items.lines {
            body = body.push(text(item).size(14).wrapping(text::Wrapping::WordOrGlyph))
        }
        if items.count > DISPLAY {
            body = body.push(
                text(format!(
                    "Showing the first {DISPLAY} findings in this group."
                ))
                .size(13),
            )
        }
    }
    body
}
