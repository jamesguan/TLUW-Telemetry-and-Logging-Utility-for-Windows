//! UI messages for the iced GUI.

use crate::prefs::ThemePref;
use crate::cleanup_schedule::CleanupInterval;
use crate::telemetry::SettingId;
use iced::time::Instant;
use iced::window;

#[derive(Debug, Clone)]
pub enum Message {
    Navigate(super::navigation::Page),
    Compact(bool),
    SearchLinks(String),
    ValidateHosts,
    OpenHosts,
    HostsResult(Result<std::sync::Arc<super::hosts::Report>, String>),
    Checksum(super::checksum::Action),
    PollTray,
    AnimTick(Instant),
    WindowClose,
    WindowOpened(window::Id),
    HwndResolved(isize),
    Verify,
    TurnAllOff,
    TurnAllOn,
    RestartElevated,
    SetService(crate::nvidia::Service, crate::nvidia::Startup),
    SetTheme(ThemePref),
    SetStartup(bool),
    SetPostUpdate(bool),
    SetTrayEnabled(bool),
    SetCleanupClearSafe(bool),
    SetCleanupClearAll(bool),
    SetCleanupClearTemp(bool),
    SetCleanupOnLogon(bool),
    SetCleanupOnSessionEnd(bool),
    SetCleanupInterval(CleanupInterval),
    DisableCleanupSchedule,
    MinimizeToTray,
    Quit,
    ShowDisclaimer,
    AcceptDisclaimer,
    CloseDisclaimer,
    RefreshDashboard,
    RefreshLogStatus,
    RefreshTempStatus,
    RefreshLinks,
    /// User flipped a setting switch to `active` (ON = collecting).
    ToggleSetting { id: SettingId, active: bool },
    VerifyOne(SettingId),
    SetNvtopps(bool),
    RefreshNvidia,
    PollNvidia,
    ToggleExpand(usize),
    HideVerify(bool),
    HideLogDetails(bool),
    HideTempDetails(bool),
    OpenLog(&'static str),
    /// Ask to clear one log target (opens confirm modal).
    RequestClearLog(&'static str),
    RequestClearAllSafe,
    RequestClearAllLogs,
    OpenTemp(&'static str),
    RequestClearTemp(&'static str),
    RequestClearTempAll,
    OpenLink(&'static str),
    ConfirmAccept,
    ConfirmCancel,
}
