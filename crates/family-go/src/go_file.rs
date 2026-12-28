//! A Go file: its package and its imports, around its declarations.

use std::collections::BTreeSet;

use crate::go_literal::string_literal;
use crate::go_value::indented_text;
use crate::go_writer::GoWriter;

/// The packages a file imports. Go refuses an import nothing uses, so each one is added by what writes its name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GoImports {
    standard: BTreeSet<String>,
    others: BTreeSet<String>,
}

impl GoImports {
    /// Imports the package `path` of the standard library.
    pub fn standard(&mut self, path: &str) {
        self.standard.insert(path.to_owned());
    }

    /// Imports the package `path` of a module: a runtime, a framework or the app itself, whose path may look like one
    /// of the standard library.
    pub fn module(&mut self, path: &str) {
        self.others.insert(path.to_owned());
    }

    /// The import declaration, the standard library first; none without import.
    fn declaration(&self) -> Option<String> {
        let groups: Vec<Vec<String>> = [&self.standard, &self.others]
            .into_iter()
            .filter(|group| !group.is_empty())
            .map(|group| group.iter().map(|path| string_literal(path)).collect())
            .collect();

        match groups.as_slice() {
            [] => None,
            [group] if group.len() == 1 => Some(format!("import {}", group.concat())),
            _ => {
                let lines: Vec<String> = groups.iter().map(|group| group.join("\n")).collect();

                Some(format!(
                    "import (\n{}\n)",
                    indented_text(&lines.join("\n\n"), 1)
                ))
            }
        }
    }
}

/// The file of `package` that holds `declarations`, below the package's `comment` in the one file that carries it.
#[must_use]
pub fn go_file(
    package: &str,
    comment: &[String],
    imports: &GoImports,
    declarations: GoWriter,
) -> String {
    let mut package_lines = comment.to_vec();

    package_lines.push(format!("package {package}"));

    let declarations = declarations.finish().trim_matches('\n').to_owned();
    let parts: Vec<String> = [
        Some(package_lines.join("\n")),
        imports.declaration(),
        Some(declarations).filter(|text| !text.is_empty()),
    ]
    .into_iter()
    .flatten()
    .collect();

    format!("{}\n", parts.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_imports_stand_in_two_sorted_groups() {
        let mut imports = GoImports::default();

        imports.standard("time");

        assert_eq!(
            go_file("tasks", &[], &imports, GoWriter::new()),
            "package tasks\n\nimport \"time\"\n"
        );

        imports.standard("context");
        imports.module("app/schemas");
        imports.standard("time");

        assert_eq!(
            go_file("tasks", &[], &imports, GoWriter::new()),
            "package tasks\n\nimport (\n\t\"context\"\n\t\"time\"\n\n\t\"app/schemas\"\n)\n"
        );
    }
}
