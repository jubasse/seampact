//! The locations of a source named from the project root instead of from the source directory.

use indexmap::IndexMap;
use seampact_cli_config::display_file_in;
use seampact_span::Location;

/// `locations` with each file shown under `directory_name`, the source directory as
/// `display_directory` names it.
#[must_use]
pub fn project_locations(
    locations: &IndexMap<String, Location>,
    directory_name: &str,
) -> IndexMap<String, Location> {
    locations
        .iter()
        .map(|(key, location)| {
            (
                key.clone(),
                Location {
                    file: display_file_in(directory_name, &location.file),
                    ..location.clone()
                },
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_file_shows_under_the_source_directory() {
        let locations = IndexMap::from([(
            "layer#/a".to_owned(),
            Location {
                file: "api.yaml".to_owned(),
                line: 3,
                column: 1,
                end_line: 3,
                end_column: 4,
            },
        )]);

        let named = project_locations(&locations, "contract");

        assert_eq!(
            named.get("layer#/a").map(|location| location.file.as_str()),
            Some("contract/api.yaml")
        );
        assert_eq!(project_locations(&locations, "."), locations);
    }
}
