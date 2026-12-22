//! A module copied into the generated tree, its relative specifiers in the run's style.

use seampact_target::ImportSpecifierStyle;

/// `source`, a module that writes its relative specifiers with `.js`, with them in `style`.
#[must_use]
pub fn copied_module_source(source: &str, style: ImportSpecifierStyle) -> String {
    match style {
        ImportSpecifierStyle::Js => source.to_owned(),
        ImportSpecifierStyle::Extensionless => source
            .split_inclusive('\n')
            .map(extensionless_line)
            .collect(),
    }
}

fn extensionless_line(line: &str) -> String {
    match line.split_once("from \".") {
        Some((head, specifier)) => {
            format!("{head}from \".{}", specifier.replacen(".js\"", "\"", 1))
        }
        None => line.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "import { a } from \"./a.js\";\nimport { b } from \"pkg/b.js\";\n\
                          } from \"../c.js\";\n";

    #[test]
    fn the_js_style_keeps_the_source() {
        assert_eq!(
            copied_module_source(SOURCE, ImportSpecifierStyle::Js),
            SOURCE
        );
    }

    #[test]
    fn the_extensionless_style_drops_the_suffix_of_relative_specifiers_only() {
        assert_eq!(
            copied_module_source(SOURCE, ImportSpecifierStyle::Extensionless),
            "import { a } from \"./a\";\nimport { b } from \"pkg/b.js\";\n} from \"../c\";\n"
        );
    }
}
