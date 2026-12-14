mod files;
#[cfg(test)]
mod tests;
mod view;
use files::{Entry, ALGORITHMS};
use iced::Task;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    time::{Duration, Instant},
};

#[derive(Debug, Clone)]
pub enum Action {
    Choose(bool),
    Picked(Vec<PathBuf>, bool),
    DropFile(PathBuf),
    Method(&'static str),
    Expected(String),
    Run,
    Cancel,
    Copy(usize),
    Save,
    Saved(Result<String, String>),
    Page(usize),
    Clear,
}
enum Event {
    Progress(u8),
    Result(Result<String, String>),
    Finished,
}
struct Job {
    rx: Receiver<Event>,
    stop: Arc<AtomicBool>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed)
    }
}

pub struct State {
    entries: Vec<Entry>,
    method: &'static str,
    list: Option<PathBuf>,
    expected: String,
    job: Option<Job>,
    done: usize,
    percent: u8,
    page: usize,
    notice: String,
    error: bool,
    dialog: bool,
    drops: Vec<PathBuf>,
    last_drop: Option<Instant>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            entries: vec![],
            method: ALGORITHMS[0],
            list: None,
            expected: String::new(),
            job: None,
            done: 0,
            percent: 0,
            page: 0,
            notice: String::new(),
            error: false,
            dialog: false,
            drops: vec![],
            last_drop: None,
        }
    }
}

impl State {
    fn reset_results(&mut self) {
        self.done = 0;
        self.percent = 0;
        self.page = 0;
        self.notice.clear();
        self.error = false;
        for e in &mut self.entries {
            e.actual = None
        }
    }
    fn warn(&mut self, msg: impl Into<String>) {
        self.notice = msg.into();
        self.error = true;
    }
    fn select(&mut self, paths: Vec<PathBuf>, list: bool) {
        if paths.is_empty() {
            return;
        }
        if paths.len() > 10000 || paths.iter().any(|p| p.is_dir()) {
            return self.warn("Select up to 10,000 individual files.");
        }
        if list {
            match files::load(&paths[0]) {
                Ok(entries) => {
                    self.entries = entries;
                    self.list = paths.into_iter().next();
                }
                Err(err) => return self.warn(err),
            }
        } else {
            self.list = None;
            self.entries = paths.into_iter().map(Entry::new).collect();
        }
        self.expected.clear();
        self.reset_results();
    }
    fn invalid(&self) -> bool {
        !self.expected.is_empty() && files::algorithm(&self.expected).is_none()
    }
    fn verifying(&self) -> bool {
        self.list.is_some() || !self.expected.is_empty()
    }
    fn can_save(&self) -> bool {
        self.list.is_none()
            && !self.entries.is_empty()
            && self
                .entries
                .iter()
                .all(|e| matches!(e.actual, Some(Ok(_))) && !e.mismatch())
    }

    fn run(&mut self) {
        if self.entries.is_empty() || self.invalid() {
            return;
        }
        self.reset_results();
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        self.job = Some(Job {
            rx,
            stop: stop.clone(),
        });
        let work: Vec<_> = self
            .entries
            .iter()
            .map(|e| (e.path.clone(), e.method(self.method)))
            .collect();
        std::thread::spawn(move || {
            for (path, method) in work {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let result = files::hash(&path, method, &stop, |p| {
                    let _ = tx.send(Event::Progress(p));
                })
                .map_err(|e| {
                    if e.kind() == std::io::ErrorKind::NotFound {
                        "Missing".into()
                    } else {
                        e.to_string()
                    }
                });
                if stop.load(Ordering::Relaxed) || tx.send(Event::Result(result)).is_err() {
                    break;
                }
            }
            let _ = tx.send(Event::Finished);
        });
    }

    pub fn poll(&mut self) {
        // Windows sends a separate event for each file in a drop.
        if self
            .last_drop
            .is_some_and(|t| t.elapsed() >= Duration::from_millis(100))
        {
            self.last_drop = None;
            let paths = std::mem::take(&mut self.drops);
            let list = paths.len() == 1
                && paths[0]
                    .extension()
                    .is_some_and(|ext| ALGORITHMS.iter().any(|a| ext.eq_ignore_ascii_case(a)));
            self.select(paths, list);
        }
        while let Some(job) = &self.job {
            match job.rx.try_recv() {
                Ok(Event::Progress(p)) => self.percent = p,
                Ok(Event::Result(result)) => {
                    self.entries[self.done].actual = Some(result);
                    self.done += 1;
                    self.percent = 0;
                }
                Ok(Event::Finished) => {
                    self.job = None;
                    let bad = self.entries.iter().filter(|e| e.mismatch()).count();
                    let errors = self
                        .entries
                        .iter()
                        .filter(|e| matches!(e.actual, Some(Err(_))))
                        .count();
                    let good = self.done - bad - errors;
                    self.error = bad + errors > 0;
                    let status = if self.done == self.entries.len() {
                        "Finished"
                    } else {
                        "Cancelled"
                    };
                    self.notice = if self.verifying() {
                        format!("{status}   ·   {good} matched   ·   {bad} mismatched   ·   {errors} errors")
                    } else {
                        format!("{status}   ·   {good} hashed   ·   {errors} errors")
                    };
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    self.job = None;
                    self.warn("Checksum worker stopped unexpectedly.")
                }
            }
        }
    }

    pub fn update(&mut self, action: Action) -> Task<Action> {
        use Action::*;
        match action {
            Copy(i) => {
                if let Some(Ok(hash)) = self.entries.get(i).and_then(|e| e.actual.as_ref()) {
                    return iced::clipboard::write(hash.clone());
                }
            }
            Page(i) => self.page = i,
            Cancel => {
                if let Some(job) = &self.job {
                    job.stop.store(true, Ordering::Relaxed)
                }
            }
            Picked(paths, list) => {
                self.dialog = false;
                self.select(paths, list);
            }
            Saved(result) => {
                self.dialog = false;
                match result {
                    Ok(msg) if !msg.is_empty() => {
                        self.notice = msg;
                        self.error = false
                    }
                    Err(err) => self.warn(err),
                    _ => {}
                }
            }
            _ if self.job.is_some() || self.dialog => {}
            DropFile(path) => {
                self.drops.push(path);
                self.last_drop = Some(Instant::now());
            }
            _ if self.last_drop.is_some() => {}
            Clear => *self = Self::default(),
            Choose(list) => {
                self.dialog = true;
                return Task::perform(
                    async move {
                        let dialog = rfd::AsyncFileDialog::new();
                        if list {
                            dialog
                                .add_filter(
                                    "Checksum lists",
                                    &["md5", "sha1", "sha256", "sha384", "sha512", "txt"],
                                )
                                .add_filter("All files", &["*"])
                                .pick_file()
                                .await
                                .into_iter()
                                .map(|f| f.path().to_owned())
                                .collect()
                        } else {
                            dialog
                                .pick_files()
                                .await
                                .unwrap_or_default()
                                .into_iter()
                                .map(|f| f.path().to_owned())
                                .collect()
                        }
                    },
                    move |paths| Picked(paths, list),
                );
            }
            Method(method) => {
                self.method = method;
                self.reset_results();
            }
            Expected(value) if self.entries.len() == 1 && self.list.is_none() => {
                self.expected = value.trim().to_owned();
                self.entries[0].expected =
                    (!self.expected.is_empty()).then(|| self.expected.clone());
                self.reset_results();
            }
            Expected(_) => {}
            Run => self.run(),
            Save if self.can_save() => {
                self.dialog = true;
                let entries = self.entries.clone();
                let ext = entries[0].method(self.method).to_ascii_lowercase();
                return Task::perform(
                    async move {
                        let Some(file) = rfd::AsyncFileDialog::new()
                            .add_filter("Checksum list", &[ext.as_str()])
                            .set_file_name(format!("checksums.{ext}"))
                            .save_file()
                            .await
                        else {
                            return Ok(String::new());
                        };
                        files::save(file.path(), &entries)?;
                        Ok(format!("Saved {}", file.path().display()))
                    },
                    Saved,
                );
            }
            Save => {}
        }
        Task::none()
    }
}
