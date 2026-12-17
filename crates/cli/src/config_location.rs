//! Where a command finds the app config and how it names it in messages.

use camino::{Utf8Path, Utf8PathBuf};
use seampact_cli_config::{display_path, project_directory};
use seampact_paths::node_path;

/// The file name of an app config, read from the working directory when `--config` is absent.
pub(crate) const APP_CONFIG_FILE_NAME: &str = "seampact.config.yaml";

/// The app config file and the name problems show for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConfigLocation {
    pub(crate) file: Utf8PathBuf,
    pub(crate) display_name: String,
}

/// The location a command reads: as [`config_location`], except that a config file that does
/// not exist is named from `cwd`, the path the user typed, as the TypeScript CLI does.
pub(crate) fn command_config_location(
    cwd: &Utf8Path,
    config_option: Option<&str>,
) -> ConfigLocation {
    let location = config_location(cwd, config_option);

    if location.file.is_file() {
        return location;
    }

    ConfigLocation {
        display_name: display_path(cwd, &location.file),
        file: location.file,
    }
}

/// The app config named by `--config`, else the default file, resolved against `cwd`; problems
/// name it from its own directory, the project root.
pub(crate) fn config_location(cwd: &Utf8Path, config_option: Option<&str>) -> ConfigLocation {
    let file = node_path::resolve(cwd, config_option.unwrap_or(APP_CONFIG_FILE_NAME));

    ConfigLocation {
        display_name: display_path(&project_directory(&file), &file),
        file,
    }
}
