//! The package `schemas` over the reference contract with every form, and over a contract that gives each type each
//! presence, whose JSON the tests of `go/familytest` write and read back.

mod familytest;

use seampact_code_model::CheckedTypes;
use seampact_family_go::{
    CheckFunctions, CloneFunctions, GoField, GoImports, GoWriter, Place, RUNTIME_PACKAGE,
    ReadFunctions, go_file, go_names, one_per_line, schemas_module, string_literal,
};
use seampact_ir::{ContractIr, Schema, TypeUse};
use seampact_naming::IdentifierOptions;
use seampact_plan::server_forms::Refusals;
use seampact_target::{Refusal, TargetId};
use seampact_target_testing::agreement::TableRow;
use seampact_target_testing::{
    TestResult, add_enum, add_object, add_schema, agreement, contract_with_every_form, json_at_mut,
    property, reference, reference_ir_with, text, with_members,
};
use serde_json::{Value, json};

/// The member of the contract with every form that no `json` tag can name.
const UNWRITABLE_NAME: &str = "nick\"name";

/// The import path of the committed packages.
const GENERATED_PACKAGES: &str = "github.com/jubasse/seampact/go/familytest/generated";

fn printed_schemas(ir: &ContractIr) -> TestResult<(String, Vec<Refusal>)> {
    let mut refusals = Refusals::new(TargetId::new("echo"));
    let names = go_names(ir, &IdentifierOptions::default(), &mut refusals)?;
    let file = schemas_module(ir, &names, &mut refusals);

    Ok((file, refusals.into_refusals()))
}

/// The code and the place of each refusal of the reference contract after `edit`.
fn refused(edit: impl FnOnce(&mut Value) -> TestResult) -> TestResult<Vec<(String, String)>> {
    let (_, refusals) = printed_schemas(&reference_ir_with("tasks", edit)?)?;

    Ok(refusals
        .into_iter()
        .map(|refusal| (refusal.code, refusal.member.unwrap_or_default()))
        .collect())
}

fn places(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(code, place)| ((*code).to_owned(), (*place).to_owned()))
        .collect()
}

fn scalar(kind: &str) -> Value {
    json!({ "kind": "scalar", "type": kind, "refinements": {} })
}

fn list(items: &Value) -> Value {
    json!({ "kind": "array", "items": items })
}

fn nullable(type_use: Value) -> Value {
    with_members(type_use, &json!({ "nullable": true }))
}

/// The same member under each presence, its name ending like the `kind` of its type.
fn every_presence(kind: &str, type_use: &Value) -> [Value; 4] {
    [
        ("required", json!({})),
        ("optional", json!({ "optional": true })),
        ("nullable", json!({ "nullable": true })),
        ("either", json!({ "optional": true, "nullable": true })),
    ]
    .map(|(presence, form)| property(&format!("{presence}{kind}"), type_use, &form))
}

/// Adds a union, and an object that holds it under each presence.
fn add_choices(document: &mut Value) -> TestResult {
    let required = json!({});

    add_schema(
        document,
        "Choice",
        &["choice"],
        &json!({
            "kind": "union",
            "tag": { "in": "body", "property": "kind" },
            "variants": [
                { "tag": "item", "schema": "Item", "docs": { "summary": "One item." } },
                { "tag": "nothing.at_all", "schema": "Empty" },
                { "tag": "folder", "schema": "Folder" },
            ],
        }),
    )?;
    add_object(
        document,
        "Choices",
        &["choices"],
        &[
            &every_presence("Choice", &reference("Choice"))[..],
            &[property(
                "list",
                &list(&nullable(reference("Choice"))),
                &required,
            )],
        ]
        .concat(),
    )
}

/// Adds a folder that holds a folder: by itself, through a list and through a file.
fn add_folders(document: &mut Value) -> TestResult {
    let required = json!({});
    let either = json!({ "optional": true, "nullable": true });

    add_object(
        document,
        "Folder",
        &["folder"],
        &[
            property("name", &text(), &required),
            property("parent", &reference("Folder"), &either),
            property("children", &list(&reference("Folder")), &required),
            property("cover", &reference("File"), &either),
            property("next", &reference("Folder"), &json!({ "nullable": true })),
        ],
    )?;
    add_object(
        document,
        "File",
        &["file"],
        &[property("folder", &reference("Folder"), &required)],
    )
}

/// Adds the values Go compiles and the contract refuses, in lists and in a tree that leads back to itself.
fn add_checked(document: &mut Value) -> TestResult {
    let required = json!({});
    let level = json!({ "kind": "enum", "enum": "Level" });

    add_object(
        document,
        "Grid",
        &["grid"],
        &[
            property("rows", &list(&list(&level)), &required),
            property(
                "holes",
                &list(&nullable(list(&nullable(level.clone())))),
                &required,
            ),
            property("choices", &list(&reference("Choice")), &required),
            property("50%/~", &level, &json!({ "optional": true })),
        ],
    )?;
    add_object(
        document,
        "Tree",
        &["tree"],
        &[
            property("level", &level, &required),
            property("branches", &list(&reference("Branch")), &required),
            property("next", &reference("Tree"), &json!({ "nullable": true })),
        ],
    )?;
    add_schema(
        document,
        "Branch",
        &["branch"],
        &json!({
            "kind": "union",
            "tag": { "in": "body", "property": "kind" },
            "variants": [
                { "tag": "tree", "schema": "Tree" },
                { "tag": "item", "schema": "Item" },
            ],
        }),
    )?;
    // Nothing leads back to it, though one of its variants leads back to itself.
    add_schema(
        document,
        "Entry",
        &["entry"],
        &json!({
            "kind": "union",
            "tag": { "in": "body", "property": "kind" },
            "variants": [
                { "tag": "tree", "schema": "Tree" },
                { "tag": "item", "schema": "Item" },
            ],
        }),
    )?;
    add_object(
        document,
        "Forest",
        &["forest"],
        &[property("trees", &list(&reference("Tree")), &required)],
    )
}

/// A contract that holds only the schemas and enums of this test.
fn contract_with_every_presence() -> TestResult<ContractIr> {
    let required = json!({});
    let opaque = json!({
        "kind": "opaque",
        "reason": "Kept as the sender wrote it.",
        "origin": { "layer": "api", "pointer": "/schemas" },
    });
    let date_time = json!({
        "kind": "scalar", "type": "string", "format": "date-time", "refinements": {}
    });
    let level = json!({ "kind": "enum", "enum": "Level" });
    let members: Vec<Value> = [
        ("Text", text()),
        ("Count", scalar("integer")),
        ("Ratio", scalar("number")),
        ("Flag", scalar("boolean")),
        ("Time", date_time),
        ("Level", level),
        ("Labels", list(&text())),
        ("Item", reference("Item")),
        ("Payload", opaque.clone()),
    ]
    .iter()
    .flat_map(|(kind, type_use)| every_presence(kind, type_use))
    .collect();

    reference_ir_with("tasks", |document| {
        *json_at_mut(document, "/operations")? = json!([]);
        *json_at_mut(document, "/schemas")? = json!({});
        *json_at_mut(document, "/enums")? = json!({});

        add_enum(
            document,
            "Level",
            &["level"],
            &["2", "high", "in_progress", "x_id"],
        )?;
        add_object(
            document,
            "Item",
            &["item"],
            &[property("id", &text(), &required)],
        )?;
        add_object(document, "Empty", &["empty"], &[])?;
        add_object(document, "Presences", &["presences"], &members)?;
        add_object(
            document,
            "Lists",
            &["lists"],
            &[
                property("texts", &list(&nullable(text())), &required),
                property("rows", &list(&list(&scalar("integer"))), &required),
                property("holes", &list(&nullable(list(&text()))), &required),
                property("items", &list(&nullable(reference("Item"))), &required),
                property("payloads", &list(&opaque), &required),
            ],
        )?;
        add_object(
            document,
            "Names",
            &["names"],
            &[
                property("error", &text(), &json!({ "deprecated": true })),
                property("$ref", &text(), &required),
                property("a b.c", &text(), &required),
                property("été-404", &text(), &required),
                property("404", &text(), &required),
                property("task_id", &text(), &required),
            ],
        )?;
        add_object(
            document,
            "Rows",
            &["rows"],
            &every_presence("Rows", &list(&list(&text()))),
        )?;
        add_choices(document)?;
        add_folders(document)?;
        add_checked(document)
    })
}

/// Adds the objects that hold a sensitive value themselves, whatever its type.
fn add_secrets(document: &mut Value) -> TestResult {
    let required = json!({});
    let sensitive = json!({ "sensitive": true });
    let sensitive_text = with_members(text(), &sensitive);
    let opaque = json!({
        "kind": "opaque",
        "reason": "Kept as the sender wrote it.",
        "origin": { "layer": "api", "pointer": "/schemas" },
    });
    let hidden: Vec<Value> = [
        ("Text", text()),
        ("Count", scalar("integer")),
        ("Level", json!({ "kind": "enum", "enum": "Level" })),
        ("Labels", list(&text())),
        ("Payload", opaque),
        ("Plain", reference("Plain")),
    ]
    .iter()
    .flat_map(|(kind, type_use)| every_presence(kind, type_use))
    .map(|member| with_members(member, &sensitive))
    .collect();

    add_object(document, "Hidden", &["hidden"], &hidden)?;
    add_object(
        document,
        "Codes",
        &["codes"],
        &[
            property("codes", &list(&sensitive_text), &required),
            property("rows", &list(&list(&sensitive_text)), &required),
        ],
    )
}

/// A contract whose types reach a sensitive value in each way a type can, and one type that reaches none.
fn contract_with_secrets() -> TestResult<ContractIr> {
    let required = json!({});
    let key = reference("Key");

    reference_ir_with("tasks", |document| {
        *json_at_mut(document, "/schemas")? = json!({});
        *json_at_mut(document, "/enums")? = json!({});

        add_enum(document, "Level", &["level"], &["high"])?;
        add_object(
            document,
            "Plain",
            &["plain"],
            &[
                property("name", &text(), &required),
                property("size", &scalar("integer"), &json!({ "optional": true })),
            ],
        )?;
        add_object(
            document,
            "Key",
            &["key"],
            &[
                property("name", &text(), &required),
                property("secret_text", &text(), &json!({ "sensitive": true })),
            ],
        )?;
        add_secrets(document)?;
        add_object(
            document,
            "Ring",
            &["ring"],
            &[
                &every_presence("Key", &key)[..],
                &every_presence("Keys", &list(&key)),
                &[
                    property("rows", &list(&list(&key)), &required),
                    property("holes", &list(&nullable(key.clone())), &required),
                    property("plain", &reference("Plain"), &required),
                ],
            ]
            .concat(),
        )?;
        add_object(
            document,
            "Safe",
            &["safe"],
            &[property("ring", &reference("Ring"), &required)],
        )?;
        add_schema(
            document,
            "Access",
            &["access"],
            &json!({
                "kind": "union",
                "tag": { "in": "body", "property": "kind" },
                "variants": [
                    { "tag": "by_key", "schema": "Key" },
                    { "tag": "open", "schema": "Plain" },
                ],
            }),
        )?;
        add_object(
            document,
            "Door",
            &["door"],
            &[
                &every_presence("Access", &reference("Access"))[..],
                &[property("list", &list(&reference("Access")), &required)],
            ]
            .concat(),
        )?;
        add_object(
            document,
            "Agent",
            &["agent"],
            &[
                property("key", &key, &required),
                property("chief", &reference("Agent"), &json!({ "nullable": true })),
                property("team", &reference("Team"), &required),
            ],
        )?;
        add_object(
            document,
            "Team",
            &["team"],
            &[property("agents", &list(&reference("Agent")), &required)],
        )
    })
}

#[test]
fn the_committed_schemas_have_every_secret() -> TestResult {
    let (file, refusals) = printed_schemas(&contract_with_secrets()?)?;

    assert_eq!(refusals, []);

    familytest::assert_committed("secrets/schemas/schemas.go", &file)
}

/// The contract with every form, without the name no `json` tag can write.
fn contract_with_every_written_form() -> TestResult<ContractIr> {
    let mut ir = contract_with_every_form()?;
    let presence = ir.schemas.get_mut("Presence");

    if let Some(Schema::Object(object)) = presence {
        for property in &mut object.properties {
            if property.name == UNWRITABLE_NAME {
                "nickname".clone_into(&mut property.name);
            }
        }
    }

    Ok(ir)
}

#[test]
fn the_committed_schemas_have_every_form() -> TestResult {
    let (file, refusals) = printed_schemas(&contract_with_every_written_form()?)?;

    assert_eq!(refusals, []);

    familytest::assert_committed("tasks/schemas/schemas.go", &file)
}

#[test]
fn the_committed_schemas_have_every_presence() -> TestResult {
    let (file, refusals) = printed_schemas(&contract_with_every_presence()?)?;

    assert_eq!(refusals, []);

    familytest::assert_committed("presences/schemas/schemas.go", &file)
}

/// A package beside the committed `schemas` of `directory`, with two exported functions per object and union of `ir`:
/// the tests of `go/familytest` call it, and it calls the unexported ones.
fn printed_walks(ir: &ContractIr, directory: &str) -> TestResult<String> {
    let schemas_path = format!("{GENERATED_PACKAGES}/{directory}/schemas");
    let names = go_names(
        ir,
        &IdentifierOptions::default(),
        &mut Refusals::new(TargetId::new("echo")),
    )?;
    let mut clones = CloneFunctions::new(ir, &names, &schemas_path);
    let mut checks = CheckFunctions::new(ir, &names, &schemas_path);
    let mut imports = GoImports::default();
    let mut writer = GoWriter::new();
    let value = Place::new("value");
    let uses: Vec<(&String, TypeUse)> = names
        .schema_types
        .iter()
        .map(|(id, name)| Ok((name, serde_json::from_value(reference(id))?)))
        .collect::<TestResult<_>>()?;

    imports.module(&schemas_path);

    for (name, type_use) in &uses {
        writer.blank_line();
        writer.line(&format!("// Clone{name} copies a {name}."));
        writer.block(
            &format!("func Clone{name}(value schemas.{name}) schemas.{name}"),
            |body| {
                clones.copy(&value, type_use, &mut imports, body);
                body.blank_line();
                body.line("return value");
            },
        );
        writer.blank_line();
        writer.line(&format!("// Check{name} checks a {name}."));
        writer.block(
            &format!("func Check{name}(value schemas.{name}) error"),
            |body| {
                checks.check(&value, type_use, "100% at #", &mut imports, body);
                body.blank_line();
                body.line("return nil");
            },
        );
    }

    clones.write_functions(&mut imports, &mut writer);
    checks.write_functions(&mut imports, &mut writer);

    Ok(go_file(
        "operations",
        &["// Package operations walks the values of the package schemas.".to_owned()],
        &imports,
        writer,
    ))
}

#[test]
fn the_committed_walks_go_through_every_presence() -> TestResult {
    let file = printed_walks(&contract_with_every_presence()?, "presences")?;

    familytest::assert_committed("presences/operations/walks.go", &file)
}

/// A package beside the committed `schemas` of `directory`, with one exported function per schema a request of `ir`
/// holds, which calls the unexported one.
fn printed_reads(ir: &ContractIr, directory: &str) -> TestResult<(String, Vec<Refusal>)> {
    let schemas_path = format!("{GENERATED_PACKAGES}/{directory}/schemas");
    let checked = CheckedTypes::new(ir);
    let mut refusals = Refusals::new(TargetId::new("echo"));
    let names = go_names(ir, &IdentifierOptions::default(), &mut refusals)?;
    let mut reads = ReadFunctions::try_new(ir, &names, &schemas_path, &mut refusals)?;
    let mut imports = GoImports::default();
    let mut writer = GoWriter::new();

    if !refusals.is_empty() {
        return Ok((String::new(), refusals.into_refusals()));
    }

    for (schema_id, _) in &ir.schemas {
        if !checked.has_schema(schema_id) {
            continue;
        }

        let name = names
            .schema_types
            .get(schema_id.as_str())
            .ok_or("a schema without a name")?;
        let function = reads.schema(schema_id)?;

        writer.blank_line();
        writer.line(&format!("// Read{name} reads a {name}."));
        writer.block(
            &format!("func Read{name}(at seampact.Cursor) schemas.{name}"),
            |body| body.line(&format!("return {function}(at)")),
        );
    }

    reads.write_functions(&mut imports, &mut refusals, &mut writer)?;

    let file = go_file(
        "operations",
        &["// Package operations reads the values of the package schemas.".to_owned()],
        &imports,
        writer,
    );

    Ok((file, refusals.into_refusals()))
}

#[test]
fn the_committed_reads_go_through_every_form() -> TestResult {
    for (directory, ir) in [
        ("tasks", contract_with_every_written_form()?),
        ("presences", contract_with_every_presence()?),
        ("agreement", agreement::agreement_ir()?),
    ] {
        let (file, refusals) = printed_reads(&ir, directory)?;

        assert_eq!(refusals, [], "{directory}");

        familytest::assert_committed(&format!("{directory}/operations/reads.go"), &file)?;
    }

    Ok(())
}

/// The rows of the agreement table, each with the function that reads its body.
fn printed_table_rows(rows: &[TableRow]) -> String {
    let mut imports = GoImports::default();
    let mut writer = GoWriter::new();

    imports.module(RUNTIME_PACKAGE);
    imports.module(&format!("{GENERATED_PACKAGES}/agreement/operations"));

    writer
        .line("// Row is a body, the function that reads it, and whether every server accepts it.");
    writer.structure(
        "Row",
        &[
            ("ID", "string"),
            ("Read", "func(at seampact.Cursor) any"),
            ("Body", "string"),
            ("IsAccepted", "bool"),
        ]
        .map(|(name, type_text)| GoField {
            comment: Vec::new(),
            name: Some(name.to_owned()),
            type_text: type_text.to_owned(),
            tag: None,
        }),
    );
    writer.blank_line();
    writer.block(
        "func reading[T any](read func(at seampact.Cursor) T) func(at seampact.Cursor) any",
        |body| body.line("return func(at seampact.Cursor) any { return read(at) }"),
    );
    writer.blank_line();
    writer.line("// Rows are the rows of the agreement table a Go server answers.");

    let rows: Vec<String> = rows
        .iter()
        .map(|row| {
            format!(
                "{{{}, reading(operations.Read{}), {}, {}}}",
                string_literal(&row.id),
                row.schema,
                string_literal(&row.body),
                row.is_accepted
            )
        })
        .collect();

    writer.line(&format!(
        "var Rows = {}",
        one_per_line("[]Row{", &rows, "}")
    ));

    go_file("table", &[], &imports, writer)
}

#[test]
fn the_table_rows_run_but_for_those_of_forms_no_app_needs_yet() -> TestResult {
    let rows = agreement::table_rows()?;

    // The same rows as the Rust servers.
    assert_eq!(rows.run.len(), 145);
    assert_eq!(rows.left_out.values().sum::<usize>(), 84);

    familytest::assert_committed("agreement/table/rows.go", &printed_table_rows(&rows.run))
}

#[test]
fn a_rule_go_cannot_check_is_refused_by_name() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        *json_at_mut(document, "/operations")? = json!([]);
        *json_at_mut(document, "/schemas")? = json!({});

        let pattern = json!({ "normalized": "^a{1001}$", "source": "^a{1001}$" });
        let long_code = with_members(text(), &json!({ "refinements": { "pattern": pattern } }));

        add_object(
            document,
            "Item",
            &["item"],
            &[property("codes", &list(&long_code), &json!({}))],
        )
    })?;
    let (_, refusals) = printed_reads(&ir, "tasks")?;
    let refused: Vec<(String, String)> = refusals
        .into_iter()
        .map(|refusal| (refusal.code, refusal.member.unwrap_or_default()))
        .collect();

    assert_eq!(
        refused,
        places(&[(
            "scalar.pattern.unsupported",
            "/schemas/Item/properties/0/type/items/refinements/pattern"
        ),])
    );

    Ok(())
}

#[test]
fn the_committed_schemas_have_the_agreement_contract() -> TestResult {
    let (file, refusals) = printed_schemas(&agreement::agreement_ir()?)?;

    assert_eq!(refusals, []);

    familytest::assert_committed("agreement/schemas/schemas.go", &file)
}

#[test]
fn a_member_no_json_tag_can_name_is_refused() -> TestResult {
    let (_, refusals) = printed_schemas(&contract_with_every_form()?)?;
    let [refusal] = refusals.as_slice() else {
        return Err(format!("expected one refusal, got {refusals:?}").into());
    };

    assert_eq!(refusal.code, "member.name.unsupported");
    assert_eq!(
        refusal.member.as_deref(),
        Some("/schemas/Presence/properties/3/name")
    );

    let named = json!({ "codeName": { "role": "member", "segments": ["dash"] } });
    let refused = refused(|document| {
        add_object(document, "Item", &["item"], &[])?;
        add_object(
            document,
            "Dash",
            &["dash"],
            &[property("-", &text(), &named)],
        )?;
        add_schema(
            document,
            "Choice",
            &["choice"],
            &json!({
                "kind": "union",
                "tag": { "in": "body", "property": "the,kind" },
                "variants": [{ "tag": "item", "schema": "Item" }],
            }),
        )
    })?;

    assert_eq!(
        refused,
        places(&[
            ("member.name.unsupported", "/schemas/Choice/tag/property"),
            ("member.name.unsupported", "/schemas/Dash/properties/0/name"),
        ])
    );

    Ok(())
}

#[test]
fn two_items_with_one_go_name_are_refused_naming_both() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let due = |name: &str| property(name, &text(), &json!({}));

        add_object(document, "Due", &["due"], &[due("dueId"), due("due_ID")])?;
        add_enum(document, "Level", &["level"], &["high"])?;
        add_object(document, "LevelHigh", &["level", "high"], &[])?;
        add_object(
            document,
            "ChoiceDueVariant",
            &["choice", "due", "variant"],
            &[],
        )?;
        add_schema(
            document,
            "Choice",
            &["choice"],
            &json!({
                "kind": "union",
                "tag": { "in": "body", "property": "kind" },
                "variants": [{ "tag": "due", "schema": "Due" }],
            }),
        )
    })?;
    let (_, refusals) = printed_schemas(&ir)?;
    let mut messages: Vec<String> = refusals
        .into_iter()
        .map(|refusal| format!("{}: {}", refusal.code, refusal.message))
        .collect();

    messages.sort_unstable();

    assert_eq!(
        messages,
        [
            "name.collision: The member at /schemas/Due/properties/0 and the member at \
             /schemas/Due/properties/1 both give the Go name 'DueID'.",
            "name.collision: The type at /schemas/LevelHigh/name and the enum value at \
             /enums/Level/values/0 both give the Go name 'LevelHigh'.",
            "name.collision: The union variant at /schemas/Choice/variants/0 and the type at \
             /schemas/ChoiceDueVariant/name both give the Go name 'ChoiceDueVariant'.",
        ]
    );

    Ok(())
}

#[test]
fn an_object_no_json_satisfies_is_refused_at_each_member_of_the_cycle() -> TestResult {
    let refused = refused(|document| {
        let member = |schema: &str| property("held", &reference(schema), &json!({}));

        add_object(document, "Egg", &["egg"], &[member("Hen")])?;
        add_object(document, "Hen", &["hen"], &[member("Egg")])?;
        add_object(document, "Farm", &["farm"], &[member("Hen")])
    })?;

    assert_eq!(
        refused,
        places(&[
            ("schema.recursion.endless", "/schemas/Egg/properties/0/type"),
            ("schema.recursion.endless", "/schemas/Hen/properties/0/type"),
        ])
    );

    Ok(())
}

#[test]
fn a_name_without_a_word_is_refused() -> TestResult {
    let refused = refused(|document| {
        add_object(
            document,
            "Signs",
            &["signs"],
            &[property("$$", &text(), &json!({}))],
        )
    })?;

    assert_eq!(
        refused,
        places(&[("name.segment.missing", "/schemas/Signs/properties/0")])
    );

    Ok(())
}

#[test]
fn the_forms_no_app_needs_yet_are_refused_by_name() -> TestResult {
    let refused = refused(|document| {
        let wide = json!({
            "kind": "scalar", "type": "integer", "format": "int64", "refinements": {}
        });
        let file = json!({ "kind": "file", "media": ["image/png"], "maxBytes": 10 });
        let defaulted = json!({ "optional": true, "default": "draft" });

        add_object(
            document,
            "Waiting",
            &["waiting"],
            &[
                property("size", &wide, &json!({})),
                property("state", &text(), &defaulted),
                property("scan", &file, &json!({})),
            ],
        )?;
        add_schema(
            document,
            "Labels",
            &["labels"],
            &json!({ "kind": "map", "values": text() }),
        )?;
        add_schema(
            document,
            "Event",
            &["event"],
            &json!({
                "kind": "union",
                "tag": { "in": "header", "name": "X-Event" },
                "variants": [{ "tag": "waiting", "schema": "Waiting" }],
            }),
        )
    })?;

    assert_eq!(
        refused,
        places(&[
            ("schema.union.header.unsupported", "/schemas/Event/tag"),
            ("schema.map.unsupported", "/schemas/Labels"),
            (
                "format.wide.unsupported",
                "/schemas/Waiting/properties/0/type/format"
            ),
            (
                "member.default.unsupported",
                "/schemas/Waiting/properties/1/default"
            ),
            (
                "type.file.unsupported",
                "/schemas/Waiting/properties/2/type"
            ),
        ])
    );

    Ok(())
}
