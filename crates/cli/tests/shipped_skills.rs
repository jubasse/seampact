//! The skills and the AGENTS block the docs ship stay true: sized for a small context, naming commands
//! and error codes that exist, and YAML that the compiler accepts.

use std::fs;

use camino::{Utf8Path, Utf8PathBuf};
use saphyr::{LoadableYamlNode, Mapping, Yaml, YamlEmitter};
use seampact_cli::EXIT_SUCCESS;

mod common;

use common::{TestResult, empty_directory, run};

const BYTES_PER_TOKEN: usize = 4;
const SKILL_TOKENS: std::ops::RangeInclusive<usize> = 500..=900;
const AGENTS_BLOCK_MAX_LINES: usize = 30;
const COMMAND_PREFIXES: [&str; 3] = ["npx seampact ", "{{seampact}} ", "seampact "];
const ROUTE_SNIPPET_HEAD: &str = "# contract/api.yaml, under surfaces.app.routes";
const FILE_SUFFIXES: [&str; 8] = ["yaml", "yml", "md", "json", "ts", "toml", "xml", "txt"];

struct Skill {
    name: String,
    text: String,
}

fn repository_path(relative: &str) -> Utf8PathBuf {
    Utf8Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn skills() -> Result<Vec<Skill>, std::io::Error> {
    let mut skills = Vec::new();

    for entry in repository_path("skills").read_dir_utf8()? {
        let entry = entry?;

        if entry.path().is_dir() {
            skills.push(Skill {
                name: entry.file_name().to_owned(),
                text: fs::read_to_string(entry.path().join("SKILL.md"))?,
            });
        }
    }

    skills.sort_by(|left, right| left.name.cmp(&right.name));

    Ok(skills)
}

/// The text of every fence that opens with `opening`.
fn fenced<'text>(text: &'text str, opening: &str) -> Vec<&'text str> {
    text.split(opening)
        .skip(1)
        .filter_map(|after| after.split_once("```").map(|(body, _)| body))
        .collect()
}

fn agents_block() -> Result<String, Box<dyn std::error::Error>> {
    let page = fs::read_to_string(repository_path("docs/getting-started/06-ai-agents.md"))?;
    let block = fenced(&page, "## The block\n\n```text\n")
        .first()
        .ok_or("the agent page has no AGENTS block")?
        .to_string();

    Ok(block)
}

fn shipped_texts() -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut texts: Vec<String> = skills()?.into_iter().map(|skill| skill.text).collect();

    texts.push(agents_block()?);

    Ok(texts)
}

/// The inline code spans of each line of `text`.
fn inline_spans(text: &str) -> Vec<&str> {
    text.lines()
        .flat_map(|line| {
            let parts: Vec<&str> = line.split('`').collect();
            let closed = parts.len().saturating_sub(1);

            parts.into_iter().take(closed).skip(1).step_by(2)
        })
        .filter(|span| !span.is_empty())
        .collect()
}

fn frontmatter(text: &str) -> Option<&str> {
    let (frontmatter, _) = text.strip_prefix("---\n")?.split_once("\n---\n")?;

    Some(frontmatter)
}

fn yaml_of(text: &str) -> Result<Yaml<'_>, Box<dyn std::error::Error>> {
    let document = Yaml::load_from_str(text)?
        .into_iter()
        .next()
        .ok_or("an empty YAML document")?;

    Ok(document)
}

#[test]
fn the_repository_ships_four_skills_of_500_to_900_tokens_with_a_name_and_a_description()
-> TestResult {
    let skills = skills()?;
    let names: Vec<&str> = skills.iter().map(|skill| skill.name.as_str()).collect();

    assert_eq!(
        names,
        [
            "seampact-change-contract",
            "seampact-fix-error",
            "seampact-implement-handler",
            "seampact-setup",
        ]
    );

    for skill in &skills {
        let head = frontmatter(&skill.text).ok_or("no frontmatter")?;
        let members = yaml_of(head)?;
        let member = |key: &str| members.as_mapping_get(key).and_then(Yaml::as_str);
        let tokens = skill.text.len().div_ceil(BYTES_PER_TOKEN);

        assert_eq!(member("name"), Some(skill.name.as_str()));
        assert!(
            member("description").is_some_and(|description| description.len() > 100),
            "{}",
            skill.name
        );
        assert!(
            SKILL_TOKENS.contains(&tokens),
            "{}: {tokens} tokens",
            skill.name
        );
    }

    Ok(())
}

#[test]
fn every_reference_a_skill_names_exists_in_its_folder() -> TestResult {
    for skill in skills()? {
        for span in inline_spans(&skill.text) {
            if span.starts_with("references/") && Utf8Path::new(span).extension() == Some("md") {
                let file = repository_path("skills").join(&skill.name).join(span);

                assert!(file.is_file(), "{}: {span}", skill.name);
            }
        }
    }

    Ok(())
}

#[test]
fn the_agents_block_names_every_skill_and_stays_short() -> TestResult {
    let block = agents_block()?;

    assert!(block.contains("## seampact"));
    assert!(block.trim_end().lines().count() < AGENTS_BLOCK_MAX_LINES);

    for skill in skills()? {
        assert!(
            block.contains(&format!("`{}`", skill.name)),
            "{}",
            skill.name
        );
    }

    Ok(())
}

/// A command and what follows it in a span: `npx seampact diff --against x`, or `diff --against x`.
fn command_of(span: &str) -> (bool, &str, &str) {
    let after_prefix = COMMAND_PREFIXES
        .iter()
        .find_map(|prefix| span.strip_prefix(prefix));
    let words = after_prefix.unwrap_or(span);
    let end = words
        .find(|character: char| !(character.is_alphanumeric() || character == '_'))
        .unwrap_or(words.len());
    let (command, rest) = words.split_at(end);

    (after_prefix.is_some(), command, rest)
}

#[test]
fn every_command_and_flag_a_skill_names_is_in_the_cli_usage() -> TestResult {
    let (_guard, directory) = empty_directory()?;
    let (_, io) = run(&directory, &["help"])?;
    let usage_line_of = |command: &str| {
        let head = format!("  {command} ");

        io.stdout.lines().find(|line| line.starts_with(&head))
    };
    let (mut prefixed_count, mut unprefixed_count) = (0, 0);

    for text in shipped_texts()? {
        for span in inline_spans(&text) {
            let (is_prefixed, command, rest) = command_of(span);

            if command.is_empty() {
                continue;
            }

            if is_prefixed {
                prefixed_count += 1;
            } else if rest.starts_with(" --") && usage_line_of(command).is_some() {
                unprefixed_count += 1;
            } else {
                continue;
            }

            let usage_line = usage_line_of(command)
                .ok_or_else(|| format!("'{span}' names no command of the usage"))?;

            for flag in rest.split_whitespace() {
                let flag = flag.trim_start_matches('[');

                if let Some(name) = flag.strip_prefix("--") {
                    let name: String = name
                        .chars()
                        .take_while(|character| character.is_alphanumeric() || *character == '-')
                        .collect();

                    assert!(usage_line.contains(&format!("--{name}")), "{span}");
                }
            }
        }
    }

    assert!(prefixed_count > 5, "{prefixed_count} prefixed commands");
    assert!(unprefixed_count > 0);

    Ok(())
}

/// Whether `token` has the shape of an error code, such as `check.generated.drift`.
fn is_error_code(token: &str) -> bool {
    let segments: Vec<&str> = token.split('.').collect();
    let written_as_a_code = segments.len() > 1
        && segments.iter().enumerate().all(|(index, segment)| {
            !segment.is_empty()
                && segment.chars().all(|character| {
                    if index == 0 {
                        character.is_ascii_lowercase()
                    } else {
                        character.is_ascii_alphabetic() || "<>".contains(character)
                    }
                })
        });
    let file_name = segments
        .last()
        .is_some_and(|suffix| FILE_SUFFIXES.contains(suffix));

    written_as_a_code && !file_name && !token.starts_with("request.")
}

#[test]
fn every_error_code_a_skill_names_is_in_the_troubleshooting_pages() -> TestResult {
    let mut troubleshooting = String::new();

    for entry in repository_path("docs/troubleshooting").read_dir_utf8()? {
        let path = entry?.into_path();

        if path.extension() == Some("md") {
            troubleshooting.push_str(&fs::read_to_string(path)?);
        }
    }

    let mut codes = Vec::new();

    for text in shipped_texts()? {
        for prose in text.split("```").step_by(2) {
            codes.extend(
                inline_spans(prose)
                    .into_iter()
                    .filter(|token| is_error_code(token))
                    .map(str::to_owned),
            );
        }
    }

    assert!(codes.iter().any(|code| code == "check.generated.drift"));

    for code in codes {
        assert!(troubleshooting.contains(&format!("`{code}`")), "{code}");
    }

    Ok(())
}

/// The starter contract with `snippet` merged in: a route under the app surface, else top-level blocks.
fn with_snippet(contract: &str, snippet: &str) -> Result<String, Box<dyn std::error::Error>> {
    let mut merged = yaml_of(contract)?;
    let added: Mapping = yaml_of(snippet)?
        .into_mapping()
        .ok_or("a skill YAML snippet is not a mapping")?;
    let block = if snippet.starts_with(ROUTE_SNIPPET_HEAD) {
        merged
            .as_mapping_get_mut("surfaces")
            .and_then(|surfaces| surfaces.as_mapping_get_mut("app"))
            .and_then(|app| app.as_mapping_get_mut("routes"))
    } else {
        Some(&mut merged)
    };

    block
        .and_then(Yaml::as_mapping_mut)
        .ok_or("the starter contract has no mapping to merge into")?
        .extend(added);

    let mut text = String::new();

    YamlEmitter::new(&mut text).dump(&merged)?;

    Ok(text)
}

#[test]
fn every_yaml_snippet_of_a_skill_compiles_inside_the_starter_contract() -> TestResult {
    let skills = skills()?;
    let snippets: Vec<&str> = skills
        .iter()
        .flat_map(|skill| fenced(&skill.text, "```yaml\n"))
        .collect();

    assert!(snippets.len() >= 2);

    for snippet in snippets {
        let (_guard, project) = empty_directory()?;
        let (exit, io) = run(&project, &["init"])?;

        assert_eq!(exit, EXIT_SUCCESS, "{}", io.stderr);

        let contract_file = project.join("contract/api.yaml");
        let contract = fs::read_to_string(&contract_file)?;

        fs::write(&contract_file, with_snippet(&contract, snippet)?)?;

        let (exit, io) = run(&project, &["compile"])?;

        assert_eq!(io.stderr, "", "{snippet}");
        assert_eq!(exit, EXIT_SUCCESS, "{snippet}");
    }

    Ok(())
}
