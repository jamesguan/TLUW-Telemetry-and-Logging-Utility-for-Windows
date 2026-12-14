//! Opt-in NVIDIA application logging controls, independent of Windows bulk policy.
use crate::{telemetry, win_cmd};
use std::io::{self, ErrorKind};
use winreg::{enums::*, RegKey};

const PARAMETERS: &str =
    r"SYSTEM\CurrentControlSet\Services\NVDisplay.ContainerLocalSystem\Parameters";
const PLUGIN: &str = r"LocalSystem\NvTopps";
const OVERRIDE: &str = "LocalSystem_nvtopps";
const VALUE: &str = "DisableLoad";
pub const LOG: &str = r"C:\ProgramData\NVIDIA Corporation\nvtopps\nct\nvlog.nvlgstg";
pub const WARNING: &str = "Unofficial workaround. Off blocks plugin loading. On removes the override. Both restart NVIDIA Display Container LS and may interrupt NVIDIA features. Driver updates may reset the setting.";

#[derive(Debug)]
pub struct Status {
    pub allowed: Result<bool, String>,
    pub log: String,
    pub services: Vec<(Service, Startup, &'static str)>,
}

fn optional<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn allowed(plugin: bool, value: Option<u32>) -> Result<bool, String> {
    match value {
        Some(1) => Ok(false),
        Some(0) | None if plugin => Ok(true),
        Some(0) | None => Err("NvTopps plugin not detected".into()),
        Some(n) => Err(format!("Unexpected DisableLoad={n}, leaving unchanged")),
    }
}

fn override_value(params: &RegKey) -> io::Result<Option<u32>> {
    match optional(params.open_subkey(OVERRIDE))? {
        Some(key) => optional(key.get_value(VALUE)),
        None => Ok(None),
    }
}
fn parameters() -> Result<RegKey, String> {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(PARAMETERS)
        .map_err(|e| {
            if e.kind() == ErrorKind::NotFound {
                "NVIDIA Display Container parameters not found".into()
            } else {
                e.to_string()
            }
        })
}

fn configuration(params: &RegKey) -> Result<bool, String> {
    let plugin = optional(params.open_subkey(PLUGIN)).map_err(|e| e.to_string())?;
    let value = override_value(params).map_err(|e| format!("Cannot read DisableLoad: {e}"))?;
    allowed(plugin.is_some(), value)
}

pub fn status() -> Status {
    let log = match std::fs::metadata(LOG) {
        Ok(m) => {
            let age = m
                .modified()
                .ok()
                .and_then(|t| t.elapsed().ok())
                .map(|d| format!(" · last modified {}s before refresh", d.as_secs()))
                .unwrap_or_default();
            format!("{} bytes{age}", m.len())
        }
        Err(e) if e.kind() == ErrorKind::NotFound => "file not found".into(),
        Err(e) => e.to_string(),
    };
    let services = Service::ALL
        .into_iter()
        .map(|service| {
            let mode = service.startup();
            let state = if mode == Startup::Missing {
                "Unavailable"
            } else {
                service.runtime()
            };
            (service, mode, state)
        })
        .collect();
    Status {
        allowed: parameters().and_then(|p| configuration(&p)),
        log,
        services,
    }
}

impl Status {
    pub fn label(&self) -> &str {
        match &self.allowed {
            Ok(true) => "Logging ON · plugin allowed",
            Ok(false) => "Logging OFF · plugin blocked (DisableLoad=1)",
            Err(reason) => reason,
        }
    }
}

fn powershell(script: &str) -> Result<(), String> {
    let root = std::env::var("SystemRoot").map_err(|e| e.to_string())?;
    let output = win_cmd::command(&format!(
        r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe"
    ))
    .args(["-NoProfile", "-NonInteractive", "-Command", script])
    .output()
    .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "{} {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

fn desired_override(on: bool) -> Option<u32> {
    (!on).then_some(1)
}

pub fn set_logging(on: bool) -> Result<String, String> {
    if !telemetry::is_elevated() {
        return Err("Administrator required".into());
    }
    let params = parameters()?;
    if configuration(&params)? == on {
        return Ok("Already configured. No change or restart.".into());
    }
    let desired = desired_override(on);
    match desired {
        None => params
            .open_subkey_with_flags(OVERRIDE, KEY_SET_VALUE)
            .and_then(|key| key.delete_value(VALUE)),
        Some(value) => params
            .create_subkey_with_flags(OVERRIDE, KEY_SET_VALUE)
            .and_then(|(key, _)| key.set_value(VALUE, &value)),
    }
    .map_err(|e| format!("Cannot update NvTopps DisableLoad: {e}"))?;
    powershell("Restart-Service -Name NVDisplay.ContainerLocalSystem -Force -ErrorAction Stop").map_err(|e| format!("Registry changed but Display Container restart failed. Restart the service or reboot. {e}"))?;
    match override_value(&params) {
        Ok(actual) if actual == desired => {
            Ok("NvTopps configuration verified. Display Container restarted.".into())
        }
        Err(reason) => Err(format!(
            "Registry updated and service restarted. Verification unavailable: {reason}"
        )),
        _ => Err("NvTopps configuration changed unexpectedly after restart".into()),
    }
}

/// Only optional services can be selected. Display Container LS is deliberately excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    Telemetry,
    FrameView,
    LocalSystem,
    Network,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Startup {
    Automatic,
    Manual,
    Disabled,
    Missing,
    Unknown,
}

impl Startup {
    pub fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::Manual => "Manual",
            Self::Disabled => "Disabled",
            Self::Missing => "Not installed",
            Self::Unknown => "Unknown",
        }
    }
    pub fn choices(self) -> &'static [Self] {
        match self {
            Self::Automatic | Self::Manual => &[Self::Disabled],
            Self::Disabled => &[Self::Manual, Self::Automatic],
            _ => &[],
        }
    }
}

impl Service {
    pub const ALL: [Self; 4] = [
        Self::Telemetry,
        Self::LocalSystem,
        Self::FrameView,
        Self::Network,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::Telemetry => "NvTelemetryContainer",
            Self::FrameView => "FvSvc",
            Self::LocalSystem => "NvContainerLocalSystem",
            Self::Network => "NvContainerNetworkService",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Telemetry => "Telemetry Container",
            Self::FrameView => "FrameView SDK",
            Self::LocalSystem => "LocalSystem Container",
            Self::Network => "NetworkService Container",
        }
    }
    pub fn impact(self) -> &'static str {
        match self {
            Self::Telemetry => "Controls the standalone telemetry service only.",
            Self::FrameView => "Disabling can interrupt performance monitoring and overlays.",
            Self::LocalSystem => "Can host the NVIDIA App telemetry plugin. Disabling stops the entire container and can break NVIDIA App features.",
            Self::Network => "Disabling can interrupt NVIDIA online features.",
        }
    }
    fn runtime(self) -> &'static str {
        use windows_sys::Win32::System::Services::*;
        let name = std::ffi::CString::new(self.id()).unwrap();
        // Read-only handles. Close each successful open even when the query fails.
        unsafe {
            let scm = OpenSCManagerA(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
            if scm.is_null() {
                return "State unknown";
            }
            let svc = OpenServiceA(scm, name.as_ptr().cast(), SERVICE_QUERY_STATUS);
            CloseServiceHandle(scm);
            if svc.is_null() {
                return "State unknown";
            }
            let mut state = SERVICE_STATUS::default();
            let ok = QueryServiceStatus(svc, &mut state);
            CloseServiceHandle(svc);
            if ok == 0 {
                return "State unknown";
            }
            match state.dwCurrentState {
                SERVICE_RUNNING => "Running",
                SERVICE_STOPPED => "Stopped",
                SERVICE_PAUSED => "Paused",
                _ => "Changing",
            }
        }
    }

    fn startup(self) -> Startup {
        match RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(format!(r"SYSTEM\CurrentControlSet\Services\{}", self.id()))
            .and_then(|key| key.get_value::<u32, _>("Start"))
        {
            Ok(2) => Startup::Automatic,
            Ok(3) => Startup::Manual,
            Ok(4) => Startup::Disabled,
            Err(e) if e.kind() == ErrorKind::NotFound => Startup::Missing,
            _ => Startup::Unknown,
        }
    }

    fn command(self, current: Startup, target: Startup) -> Result<String, String> {
        if !current.choices().contains(&target) {
            return Err(
                "Service unavailable or startup mode changed. Refresh and try again.".into(),
            );
        }
        let id = self.id();
        let mut script = format!(
            "$ErrorActionPreference='Stop'; Set-Service -Name {id} -StartupType {}; ",
            target.label()
        );
        match target {
            Startup::Disabled => script.push_str(&format!("Stop-Service -Name {id}; if ((Get-Service -Name {id}).Status -ne 'Stopped') {{throw 'Service still running'}}")),
            Startup::Automatic => script.push_str(&format!("Start-Service -Name {id}")),
            _ => {}
        }
        Ok(script)
    }

    pub fn set_startup(self, target: Startup) -> Result<String, String> {
        if !telemetry::is_elevated() {
            return Err("Administrator required".into());
        }
        let script = self.command(self.startup(), target)?;
        let result = powershell(&script);
        let actual = self.startup();
        let summary = format!("{} startup is {}.", self.title(), actual.label());
        if let Err(e) = result {
            return Err(format!(
                "{summary} Action failed. Check Services. {}",
                e.lines().next().unwrap_or("")
            ));
        }
        if actual != target {
            return Err(format!("Could not verify change. {summary}"));
        }
        Ok(summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_services_only_and_no_force_stop() {
        for service in Service::ALL {
            let script = service
                .command(Startup::Automatic, Startup::Disabled)
                .unwrap();
            assert!(script.contains("Stop-Service"));
            assert!(!script.contains("NVDisplay") && !script.contains("-Force"));
            assert!(service
                .command(Startup::Missing, Startup::Disabled)
                .is_err());
            assert!(service
                .command(Startup::Unknown, Startup::Automatic)
                .is_err());
            let manual = service.command(Startup::Disabled, Startup::Manual).unwrap();
            assert!(!manual.contains("Start-Service"));
            assert!(service
                .command(Startup::Disabled, Startup::Automatic)
                .unwrap()
                .contains("Start-Service"));
        }
    }

    #[test]
    fn disable_then_restore_removes_the_value() {
        assert_eq!(desired_override(false), Some(1));
        assert_eq!(desired_override(true), None);
        for on in [false, true] {
            assert_eq!(allowed(true, desired_override(on)), Ok(on));
        }
    }

    #[test]
    fn plugin_defaults_and_override() {
        assert_eq!(allowed(true, None), Ok(true));
        assert_eq!(allowed(true, Some(0)), Ok(true));
        assert_eq!(allowed(true, Some(1)), Ok(false));
        assert!(allowed(true, Some(2)).is_err());
    }

    #[test]
    fn missing_plugin_only_permits_undo() {
        assert!(allowed(false, None).is_err());
        assert_eq!(allowed(false, Some(1)), Ok(false));
    }

    #[test]
    fn access_denied_is_not_absence() {
        assert!(optional::<()>(Err(ErrorKind::PermissionDenied.into())).is_err());
        assert_eq!(
            optional::<()>(Err(ErrorKind::NotFound.into())).unwrap(),
            None
        );
    }
}
