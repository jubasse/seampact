//! The command line of `cargo xtask ci`.

use std::process::ExitCode;

use camino::Utf8Path;

use super::plan::{self, PlanRequest};
use super::{app, binary, checks, oracle_words, runtime, rust_tests, typescript};

/// The revision a plan compares with the base unless `--head` names another.
const DEFAULT_HEAD: &str = "HEAD";

/// Runs `ci <arguments>`; `None` when the arguments name no command of it.
pub fn run(workspace_root: &Utf8Path, arguments: &[String]) -> Option<anyhow::Result<ExitCode>> {
    match arguments.split_first() {
        Some((command, rest)) if command == "plan" => {
            let request = plan_request(rest)?;

            Some(plan::run_plan(workspace_root, &request).map(|()| ExitCode::SUCCESS))
        }
        Some((command, rest)) if command == "checks" => {
            Some(Ok(checks::run_checks(workspace_root, rest)))
        }
        Some((command, rest)) if command == "test" => {
            Some(rust_tests::run_tests(workspace_root, rest))
        }
        Some((command, rest)) if command == "oracle" => {
            Some(oracle_words::run_oracle_words(workspace_root, rest))
        }
        Some((command, rest)) if command == "binary" => match rest {
            [out_flag, out] if out_flag == "--out" && !out.is_empty() => Some(
                binary::write_binary(workspace_root, Utf8Path::new(out))
                    .map(|()| ExitCode::SUCCESS),
            ),
            _ => None,
        },
        Some((command, rest)) if command == "app" => {
            let request = app::app_request(rest)?;

            Some(app::run_app(workspace_root, &request))
        }
        Some((command, rest)) if command == "typescript" => {
            Some(typescript::run_typescript(workspace_root, rest))
        }
        Some((command, rest)) if command == "runtime" => {
            Some(runtime::run_runtime(workspace_root, rest))
        }
        _ => None,
    }
}

/// The request of `plan (--base <revision> [--head <revision>] | --all)`, or `None` when the
/// arguments are not that.
fn plan_request(arguments: &[String]) -> Option<PlanRequest> {
    let (base, head) = match arguments {
        [all_flag] if all_flag == "--all" => return Some(PlanRequest::Everything),
        [base_flag, base] if base_flag == "--base" => (base, DEFAULT_HEAD),
        [base_flag, base, head_flag, head] if base_flag == "--base" && head_flag == "--head" => {
            (base, head.as_str())
        }
        _ => return None,
    };

    if base.is_empty() {
        return None;
    }

    Some(PlanRequest::Range {
        base: base.clone(),
        head: head.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn a_plan_needs_a_base_and_compares_head_by_default() {
        let range = |base: &str, head: &str| {
            Some(PlanRequest::Range {
                base: base.to_owned(),
                head: head.to_owned(),
            })
        };

        assert_eq!(plan_request(&arguments("--base abc")), range("abc", "HEAD"));
        assert_eq!(
            plan_request(&arguments("--base abc --head def")),
            range("abc", "def")
        );
        assert_eq!(
            plan_request(&arguments("--all")),
            Some(PlanRequest::Everything)
        );

        for refused in [
            "",
            "--base",
            "--head def",
            "--base abc --head",
            "--all --base abc",
        ] {
            assert!(plan_request(&arguments(refused)).is_none(), "{refused}");
        }
    }
}
