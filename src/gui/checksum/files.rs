use sha2::{digest::DynDigest, Digest};
use std::os::windows::fs::OpenOptionsExt;
use std::{
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

const LIMIT: u64 = 8 * 1024 * 1024;
pub const ALGORITHMS: [&str; 5] = ["SHA256", "SHA512", "SHA384", "SHA1", "MD5"];

pub fn algorithm(hash: &str) -> Option<&'static str> {
    if !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match hash.len() {
        32 => Some("MD5"),
        40 => Some("SHA1"),
        64 => Some("SHA256"),
        96 => Some("SHA384"),
        128 => Some("SHA512"),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub expected: Option<String>,
    pub actual: Option<Result<String, String>>,
}

impl Entry {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            expected: None,
            actual: None,
        }
    }
    pub fn method(&self, default: &'static str) -> &'static str {
        self.expected
            .as_deref()
            .and_then(algorithm)
            .unwrap_or(default)
    }
    pub fn mismatch(&self) -> bool {
        matches!((&self.expected,&self.actual),(Some(want),Some(Ok(got))) if !want.eq_ignore_ascii_case(got))
    }
}

pub fn load(path: &Path) -> Result<Vec<Entry>, String> {
    let mut data = Vec::new();
    File::open(path)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > LIMIT {
        return Err("List exceeds 8 MB.".into());
    }
    let input = std::str::from_utf8(&data).map_err(|_| "Choose a UTF-8 checksum list.")?;
    parse(path.parent().ok_or("Missing list folder")?, input)
}

fn parse(base: &Path, input: &str) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    for (i, line) in input.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.trim_start();
        if line.is_empty() || line.starts_with([';', '#']) {
            continue;
        }
        let invalid = || format!("Invalid checksum on line {}.", i + 1);
        let (hash, name) = line.split_once([' ', '\t']).ok_or_else(invalid)?;
        algorithm(hash).ok_or_else(invalid)?;
        let name = name.strip_prefix([' ', '*']).unwrap_or(name);
        if name.trim().is_empty() || name.contains([':', '\0']) || Path::new(name).has_root() {
            return Err(format!("Expected a relative filename on line {}.", i + 1));
        }
        let mut entry = Entry::new(base.join(name));
        entry.expected = Some(hash.into());
        entries.push(entry);
        if entries.len() > 10000 {
            return Err("Maximum 10,000 files per list.".into());
        }
    }
    if entries.is_empty() {
        return Err("No checksums found.".into());
    }
    Ok(entries)
}

pub fn save(path: &Path, entries: &[Entry]) -> Result<(), String> {
    let mut output = String::new();
    let base = path.parent().ok_or("Missing output folder")?;
    for entry in entries {
        let hash = entry
            .actual
            .as_ref()
            .ok_or("Calculate all hashes first.")?
            .as_ref()
            .map_err(Clone::clone)?;
        let relative = pathdiff::diff_paths(&entry.path, base)
            .filter(|p| !p.has_root())
            .ok_or("Save on the same drive as all files.")?;
        let name = relative
            .to_str()
            .ok_or("Filename cannot be saved as UTF-8.")?;
        output.push_str(&format!("{hash} *{name}\r\n"));
        if output.len() as u64 > LIMIT {
            return Err("List exceeds 8 MB.".into());
        }
    }
    File::create_new(path)
        .and_then(|mut f| f.write_all(output.as_bytes()))
        .map_err(|e| format!("Could not create list. Choose a new filename. {e}"))
}

pub fn hash(
    path: &Path,
    method: &str,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u8),
) -> io::Result<String> {
    let mut digest: Box<dyn DynDigest> = match method {
        "SHA256" => Box::new(sha2::Sha256::new()),
        "SHA384" => Box::new(sha2::Sha384::new()),
        "SHA512" => Box::new(sha2::Sha512::new()),
        "SHA1" => Box::new(sha1::Sha1::new()),
        "MD5" => Box::new(md5::Md5::new()),
        _ => return Err(io::Error::other("Unsupported algorithm")),
    };
    // FILE_SHARE_READ keeps writers from changing the file mid-check.
    let mut file = File::options().read(true).share_mode(1).open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::other("Select a regular file."));
    }
    let mut buffer = vec![0; 1024 * 1024];
    let mut total = 0u64;
    let mut last = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
        total += n as u64;
        let percent = (total.saturating_mul(100) / meta.len().max(1)).min(100) as u8;
        if percent != last {
            progress(percent);
            last = percent;
        }
    }
    Ok(digest
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}
