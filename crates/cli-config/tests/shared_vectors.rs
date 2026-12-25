//! The shared config vectors of `packages/core/spec/vectors/config`, which the JVM, PHP and Python
//! readers prove themselves on too.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test code: a failed lookup is the failed test"
)]

mod support;

use std::fmt::Write as _;

use seampact_cli_config::ReadAppConfigOutcome;
use serde::Deserialize;
use support::{read_config, read_text, refused};

const USE_FORMS: &str = include_str!("../../../packages/core/spec/vectors/config/use-forms.json");
const OUT_DIRECTORIES: &str =
    include_str!("../../../packages/core/spec/vectors/config/out-directories.json");

#[derive(Debug, Deserialize)]
struct UseForms {
    accepted: Vec<UseForm>,
    refused: Vec<UseForm>,
}

#[derive(Debug, Deserialize)]
struct UseForm {
    #[serde(rename = "use")]
    written_use: String,
}

#[derive(Debug, Deserialize)]
struct OutDirectories {
    cases: Vec<OutDirectoryCase>,
}

#[derive(Debug, Deserialize)]
struct OutDirectoryCase {
    case: String,
    outs: Vec<String>,
    codes: Vec<String>,
}

fn entry_with_use(written_use: &str) -> String {
    format!("targets:\n  - {{ id: server, use: '{written_use}', api: a }}\n")
}

#[test]
fn every_accepted_use_form_is_read() {
    let forms: UseForms = serde_json::from_str(USE_FORMS).expect("use-forms.json parses");

    for form in forms.accepted {
        read_config(read_text(&entry_with_use(&form.written_use)));
    }
}

#[test]
fn every_refused_use_form_is_refused_with_the_pypi_rule() {
    let forms: UseForms = serde_json::from_str(USE_FORMS).expect("use-forms.json parses");

    for form in forms.refused {
        let written_use = &form.written_use;
        let problems = refused(read_text(&entry_with_use(written_use)));
        let location = problems[0].location.as_deref().unwrap_or_default();

        assert_eq!(problems[0].code, "config.schema", "{written_use}");
        assert!(
            problems[0]
                .message
                .contains("'pypi:' then its PEP 503 normalised name"),
            "{written_use}: {}",
            problems[0].message
        );
        assert!(
            location.contains(":2:19 targets[0].use"),
            "{written_use}: {location}"
        );
    }
}

#[test]
fn two_out_directories_are_refused_exactly_when_the_vectors_say() {
    let vectors: OutDirectories =
        serde_json::from_str(OUT_DIRECTORIES).expect("out-directories.json parses");

    for vector in vectors.cases {
        let mut text = "targets:\n".to_owned();

        for (index, out) in vector.outs.iter().enumerate() {
            writeln!(
                text,
                "  - {{ id: entry{index}, use: x, api: a, out: '{out}' }}"
            )
            .expect("a String");
        }

        let codes: Vec<String> = match read_text(&text) {
            ReadAppConfigOutcome::Read(_) => Vec::new(),
            ReadAppConfigOutcome::Refused(problems) => {
                problems.into_iter().map(|problem| problem.code).collect()
            }
        };

        assert_eq!(codes, vector.codes, "{}: {:?}", vector.case, vector.outs);
    }
}
