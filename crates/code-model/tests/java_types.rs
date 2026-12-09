//! The Java member types of the reference contract's `Task` schema, compared with the record
//! header the 1.x Spring Boot generator wrote for it (the native oracle tree).

use std::fs;

use seampact_code_model::{
    JAVA, JavaFile, JavaTypeMapper, Presence, identifier_of, print_type_use,
};
use seampact_ir::{EnumId, Schema, SchemaId};
use seampact_naming::Role;
use seampact_target_testing::{TestResult, reference_ir};

use seampact_code_model::TypeNames;

const ORACLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/expected/native/spring-boot/tasks/src/main/java/api/com/example/api/schemas"
);
const SCHEMAS_PACKAGE: &str = "com.example.api.schemas";
const TASK_SCHEMA: &str = "Task";

// Names every schema and enum of the contract as the Java layout does, under one package.
struct SchemaNames<'ir> {
    ir: &'ir seampact_ir::ContractIr,
    file: JavaFile,
}

fn class_of(segments: &[String]) -> Option<String> {
    let name = identifier_of(&JAVA, segments, Role::Schema, None).ok()?;

    Some(format!("{SCHEMAS_PACKAGE}.{name}"))
}

impl TypeNames for SchemaNames<'_> {
    fn schema_type(&mut self, schema: &SchemaId) -> Option<String> {
        let Schema::Object(object) = self.ir.schemas.get(schema.as_str())? else {
            return None;
        };
        let class = class_of(&object.name.segments)?;

        Some(self.file.name(&class))
    }

    fn enum_type(&mut self, enumeration: &EnumId) -> Option<String> {
        let class = class_of(&self.ir.enums.get(enumeration.as_str())?.name.segments)?;

        Some(self.file.name(&class))
    }

    fn mapped_type(&mut self, mapped: &str) -> String {
        self.file.name(mapped)
    }
}

#[test]
fn the_task_members_print_as_the_one_x_record_components() -> TestResult {
    let ir = reference_ir("tasks")?;
    let Some(Schema::Object(task)) = ir.schemas.get(TASK_SCHEMA) else {
        return Err("the reference contract has no Task schema".into());
    };
    let mut names = SchemaNames {
        ir: &ir,
        file: JavaFile::new(&format!("{SCHEMAS_PACKAGE}.{TASK_SCHEMA}")),
    };
    let mut components = Vec::new();

    for property in &task.properties {
        let presence = Presence::of(property.optional, property.nullable);
        let type_use = JavaTypeMapper::new(&mut names).member_type(&property.r#type, presence)?;

        components.push(format!(
            "{} {}",
            print_type_use(&type_use, &JAVA),
            property.name
        ));
    }

    let expected = fs::read_to_string(format!("{ORACLE}/{TASK_SCHEMA}.java"))?;
    let header = expected
        .lines()
        .skip_while(|line| !line.starts_with("public record"))
        .take_while(|line| !line.ends_with('{'))
        .chain(expected.lines().find(|line| line.ends_with(") {")))
        .collect::<Vec<_>>()
        .join(" ");

    assert_eq!(
        header
            .trim_start_matches("public record Task(")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
        format!("{}) {{", components.join(", ")),
    );

    Ok(())
}
