//! The properties file that turns springdoc's own document off under `frameworkDocs: off`.

use seampact_target::{FrameworkDocs, GeneratedFile};

const SPRINGDOC_API_DOCS_ENABLED: &str = "springdoc.api-docs.enabled";

/// The properties file the app imports to switch springdoc's document off; none under `keep`.
#[must_use]
pub(crate) fn framework_docs_file(
    api_id: &str,
    framework_docs: FrameworkDocs,
) -> Option<GeneratedFile> {
    match framework_docs {
        FrameworkDocs::Keep => None,
        FrameworkDocs::Off => Some(GeneratedFile {
            path: format!("seampact-{api_id}.properties"),
            contents: format!("{SPRINGDOC_API_DOCS_ENABLED}=false\n"),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_writes_the_properties_file_of_the_api_and_keep_writes_none() {
        assert_eq!(
            framework_docs_file("tasks", FrameworkDocs::Off),
            Some(GeneratedFile {
                path: "seampact-tasks.properties".to_owned(),
                contents: "springdoc.api-docs.enabled=false\n".to_owned(),
            })
        );
        assert_eq!(framework_docs_file("tasks", FrameworkDocs::Keep), None);
    }
}
