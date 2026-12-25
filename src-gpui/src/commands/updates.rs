use argus_app::commands as app_commands;

use super::HostShellPort;
use super::settings::settings_view;
use crate::native_runtime::Host;
use crate::settings::{SettingsView, UpdateChannel, UpdateRoute};
use crate::updater::{self, UpdateStatus};

pub fn update_status(app: &Host) -> UpdateStatus {
    updater::status(app)
}

/// Reads anew what the launcher noted.
pub fn check_update(app: &Host) -> UpdateStatus {
    updater::check(app);
    updater::status(app)
}

/// The launcher installs updates: its Apps page is opened.
pub fn install_update(app: &Host) -> Result<(), updater::InstallError> {
    updater::open_release_page(&updater::status(app).version.unwrap_or_default())
        .map_err(updater::InstallError::failed)
}

pub fn set_update_settings(
    app: &Host,
    check: bool,
    channel: UpdateChannel,
    route: UpdateRoute,
    proxy: String,
) -> Result<SettingsView, String> {
    let proxy = if proxy.trim().is_empty() {
        String::new()
    } else {
        updater::normalize_proxy(&proxy)?
    };
    let store = app.settings();
    store
        .update(|s| {
            s.update_check = check;
            s.update_channel = channel;
            s.update_route = route;
            s.update_proxy = proxy;
        })
        .map_err(|e| argus_core::os_message::io_error(&e))?;
    Ok(settings_view(app))
}

pub fn open_release_page(version: String) -> Result<(), String> {
    updater::open_release_page(&version)
}

pub fn open_sensor_driver_page() -> Result<(), String> {
    app_commands::open_sensor_driver_page(&HostShellPort(None))
}

/// Opens the source repository, where releases and issues are too.
pub fn open_repository() -> Result<(), String> {
    app_commands::open_repository(&HostShellPort(None), updater::REPO)
}

/// Opens the newest release: where a portable copy is sent for the installer.
pub fn open_download_page() -> Result<(), String> {
    app_commands::open_latest_release(&HostShellPort(None), updater::REPO)
}

/// Opens one of the project's pages named by `argus_app::commands::project_page`.
pub fn open_project_page(page: String) -> Result<(), String> {
    app_commands::open_project_page(&HostShellPort(None), updater::REPO, page)
}

/// Opens the guide's section on resolving an error, in the interface's
/// language where the guide has it.
pub fn open_help(help: crate::help::Help) -> Result<(), String> {
    use argus_app::ports::ShellPort as _;
    HostShellPort(None).open_url(&help.url(updater::REPO, argus_core::i18n::locale()))
}

/// Opens the newest release on GitHub, with the installer among its files.
pub fn open_latest_release() -> Result<(), String> {
    app_commands::open_latest_release(&HostShellPort(None), updater::REPO)
}
