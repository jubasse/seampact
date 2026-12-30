//! The package `forms` of `go/familytest`: a Go file with every form the crate lays out, which the Go checks hold to
//! `gofmt`, `gofumpt` and `golangci-lint`.

mod familytest;

use seampact_family_go::{
    GoConstant, GoField, GoImports, GoWriter, RUNTIME_PACKAGE, declaration_comment, doc_comment,
    go_file, keyed_value, one_line_value, one_per_line, string_literal, struct_tag,
};
use seampact_ir::Docs;
use seampact_target_testing::TestResult;

const EVERY_BLOCK: &str = "Uses ``codes`` and '' for an empty text.

A sentence that reads as a title

## A heading

Paragraph with a list:
- one
goes on
  1. nested
- two

3. three
4) four

Then the code:

```json
  {
    \"id\": 1

  }
```

- beside code

    indented()

[link]: https://example.test/a

~~~yaml
- run: a
~~~

The \u{202e} end";

fn docs(description: &str) -> Docs {
    Docs {
        summary: Some("A summary".to_owned()),
        description: Some(description.to_owned()),
    }
}

fn no_docs() -> Docs {
    Docs {
        summary: None,
        description: None,
    }
}

fn field(name: &str, type_text: &str, tag: Option<&str>) -> GoField {
    GoField {
        comment: Vec::new(),
        name: Some(name.to_owned()),
        type_text: type_text.to_owned(),
        tag: tag.map(|value| struct_tag(&[("json", value)])),
    }
}

fn entries(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

fn write_types(writer: &mut GoWriter) {
    writer.lines(&declaration_comment(
        "Task is the schema Task.",
        &docs(EVERY_BLOCK),
        Some(true),
    ));
    writer.structure(
        "Task",
        &[
            GoField {
                name: None,
                ..field("", "Empty", Some("empty"))
            },
            field("ID", "string", Some("id")),
            GoField {
                comment: doc_comment(&docs(EVERY_BLOCK), None),
                ..field(
                    "DueAt",
                    "seampact.Optional[time.Time]",
                    Some("dueAt,omitzero"),
                )
            },
            field("State", "TaskState", Some("state")),
            field("Quoted", "[]string", Some("a`b")),
            field("Untagged", "map[string]*Task", None),
            field("Labels", "[]string", Some("labels,omitzero")),
        ],
    );
    writer.blank_line();
    writer.line("// Empty holds nothing.");
    writer.structure("Empty", &[]);
    writer.blank_line();
    writer.line("// Error_ has the escaped name the linter lets through.");
    writer.structure("Error_", &[]);
    writer.blank_line();
    writer.line("// Lone holds one field.");
    writer.structure("Lone", &[field("Name", "string", Some("name"))]);
    writer.blank_line();
    writer.line("// Variant is a sealed union.");
    writer.block("type Variant interface", |body| body.line("variant()"));
    writer.blank_line();
    writer.block("func (Empty) variant()", |_| {});
    writer.blank_line();
    writer.block("func (Lone) variant()", |_| {});
}

fn write_constants(writer: &mut GoWriter) {
    let constant = |name: &str, value: &str| GoConstant {
        comment: Vec::new(),
        name: name.to_owned(),
        type_text: "TaskState".to_owned(),
        value: string_literal(value),
    };

    writer.line("// TaskState is the state of a task.");
    writer.line("type TaskState string");
    writer.blank_line();
    writer.line("// The values of TaskState.");
    writer.constants(&[
        constant("TaskStateOpen", "open"),
        constant("TaskStateInProgress", "in_progress"),
        GoConstant {
            comment: vec!["// TaskStateDone is the last state.".to_owned()],
            ..constant("TaskStateDone", "done")
        },
    ]);
}

fn write_values(writer: &mut GoWriter) {
    let titles = entries(&[
        ("\"é\"", "1"),
        ("\"api.not_found\"", "2"),
        (
            "\"api.a_code_that_is_much_longer_than_the_two_others\"",
            "3",
        ),
        ("\"api.a_code_that_is_as_long_as_the_one_above_it\"", "4"),
    ]);
    let labels = one_per_line(
        "[]string{",
        &[
            string_literal("a \"quoted\" \\ `text`"),
            string_literal("\0\t\r\n\u{feff}\u{202e}\u{e0001}é😀"),
        ],
        "}",
    );
    let task = keyed_value(
        "",
        &entries(&[
            ("ID", "\"1\""),
            ("State", "TaskStateOpen"),
            ("Labels", &labels),
            ("Empty", &keyed_value("Empty", &[])),
            ("DueAt", "seampact.Some(time.Unix(0, 0))"),
        ]),
    );

    writer.line("// Lengths has keys gofmt does not align together.");
    writer.line(&format!(
        "var Lengths = {}",
        keyed_value("map[string]int", &titles)
    ));
    writer.blank_line();
    writer.line("// Lones are values of one line.");
    writer.line(&format!(
        "var Lones = {}",
        one_per_line(
            "[]Lone{",
            &[one_line_value("", &entries(&[("Name", "\"a\"")]))],
            "}"
        )
    ));
    writer.blank_line();
    writer.line("// Tasks returns a value of every kind.");
    writer.block("func Tasks() []Task", |body| {
        body.line(&format!("return {}", one_per_line("[]Task{", &[task], "}")));
    });
}

fn write_functions(writer: &mut GoWriter) {
    writer.line("// Describe tells the kind of variant.");
    writer.block(
        "func Describe(ctx context.Context, variant Variant) (string, error)",
        |body| {
            body.block("if err := ctx.Err(); err != nil", |inner| {
                inner.line("return \"\", err");
            });
            body.blank_line();
            body.switch("switch known := variant.(type)", |cases| {
                cases.case("case Empty", |inner| inner.line("return \"empty\", nil"));
                cases.case("case Lone", |inner| inner.line("return known.Name, nil"));
                cases.case("default", |inner| {
                    inner.line(&one_per_line(
                        "return \"\", errors.Join(",
                        &[
                            "errors.New(\"unknown variant\")".to_owned(),
                            "ctx.Err()".to_owned(),
                        ],
                        ")",
                    ));
                });
            });
        },
    );
}

fn forms_file() -> String {
    let mut imports = GoImports::default();
    let mut writer = GoWriter::new();

    imports.module(RUNTIME_PACKAGE);

    for package in ["time", "context", "errors"] {
        imports.standard(package);
    }

    for write in [write_types, write_constants, write_values, write_functions] {
        write(&mut writer);
        writer.blank_line();
    }

    let comment = declaration_comment(
        "Package forms uses every form the Go generator lays out.",
        &no_docs(),
        None,
    );

    go_file("forms", &comment, &imports, writer)
}

#[test]
fn the_committed_forms_are_what_the_crate_writes() -> TestResult {
    familytest::assert_committed("forms/forms.go", &forms_file())
}
