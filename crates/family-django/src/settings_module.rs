//! The `settings` module of one api: the typed shape of `settings.SEAMPACT["<api>"]`, whose keys
//! mirror `bind_<api>()`'s arguments, hooks and handler factories given as dotted paths, and
//! `SETTINGS_KEYS`, the keys the boot check accepts. A target adds its own keys (DRF's
//! `access`); an annotation may use the module's `_abc` (`collections.abc`) and `_typing`
//! aliases.

use seampact_code_model::{
    Declaration, Expression, Import, Item, Member, SourceFile, Statement, TypeUse,
    python_import_groups,
};
use seampact_family_python::{ABC_ALIAS, TYPING_ALIAS, class_declaration, field, module_import};

const RESPONSES_MODES: &str = "_typing.Literal[\"strict\", \"warn\"]";
const DOTTED_PATHS_BY_NAME: &str = "_abc.Mapping[str, str]";
const STRING_ANNOTATION: &str = "str";
const TYPED_DICT: &str = "_typing.TypedDict";
// A class keyword rides as a base: `class A(_typing.TypedDict, total=False)`.
const NOT_TOTAL: &str = "total=False";
const REQUIRED: &str = "_typing.Required";
const FINAL: &str = "_typing.Final";
const SETTINGS_KEYS: &str = "SETTINGS_KEYS";

/// One key of `settings.SEAMPACT["<api>"]` and its annotation, as Python writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsKey {
    /// The key.
    pub name: String,
    /// The annotation, which may use the module's `_abc` and `_typing` aliases.
    pub annotation: String,
}

impl SettingsKey {
    /// The key `name` annotated `annotation`.
    #[must_use]
    pub fn new(name: &str, annotation: &str) -> Self {
        Self {
            name: name.to_owned(),
            annotation: annotation.to_owned(),
        }
    }
}

/// The keys every Django target reads, after `handlers` and before `operations`.
fn shared_keys() -> Vec<SettingsKey> {
    vec![
        SettingsKey::new("authenticate", DOTTED_PATHS_BY_NAME),
        SettingsKey::new("deciders", DOTTED_PATHS_BY_NAME),
        SettingsKey::new("scope_resolvers", DOTTED_PATHS_BY_NAME),
        SettingsKey::new("idempotency_store", STRING_ANNOTATION),
        SettingsKey::new("on_unexpected_error", STRING_ANNOTATION),
        SettingsKey::new("responses", RESPONSES_MODES),
        SettingsKey::new("body_validation", "bool"),
        SettingsKey::new("public_origin", STRING_ANNOTATION),
    ]
}

/// The settings module of `api`; `handler_owners` are the attribute names of the api's handler
/// groups, one factory each.
#[must_use]
pub fn settings_module(
    api: &str,
    api_class: &str,
    handler_owners: &[String],
    target_keys: &[SettingsKey],
) -> SourceFile {
    let imports: Vec<Import> = vec![
        module_import("typing", TYPING_ALIAS),
        module_import("collections.abc", ABC_ALIAS),
    ];
    let mut keys = vec![SettingsKey::new(
        "handlers",
        &format!("{REQUIRED}[{api_class}HandlerSettings]"),
    )];

    keys.extend(shared_keys());
    keys.push(SettingsKey::new(
        "operations",
        &format!("_abc.Mapping[str, {api_class}OperationSettings]"),
    ));
    keys.extend(target_keys.iter().cloned());

    let key_names = keys
        .iter()
        .map(|key| Expression::StringLiteral(key.name.clone()))
        .collect();

    SourceFile {
        namespace: None,
        doc: vec![format!(
            "The settings of api '{api}', read from settings.SEAMPACT[\"{api}\"]."
        )],
        import_groups: python_import_groups(&imports),
        items: vec![
            Item::Declaration(handler_settings(api_class, handler_owners)),
            Item::Declaration(operation_settings(api_class)),
            Item::Declaration(api_settings(api, api_class, &keys)),
            Item::Script(vec![Statement::Declare {
                name: SETTINGS_KEYS.to_owned(),
                type_use: TypeUse::named(FINAL),
                value: Expression::TupleOnePerLine(key_names),
            }]),
        ],
    }
}

fn handler_settings(api_class: &str, handler_owners: &[String]) -> Declaration {
    class_declaration(
        &format!("{api_class}HandlerSettings"),
        "The dotted path of each handler factory, which builds the handlers from the HttpRequest."
            .to_owned(),
        Vec::new(),
        vec![TypeUse::named(TYPED_DICT)],
        handler_owners
            .iter()
            .map(|owner| string_field(owner, STRING_ANNOTATION))
            .collect(),
    )
}

fn operation_settings(api_class: &str) -> Declaration {
    class_declaration(
        &format!("{api_class}OperationSettings"),
        "What one operation sets over the api's settings.".to_owned(),
        Vec::new(),
        vec![TypeUse::named(TYPED_DICT), TypeUse::named(NOT_TOTAL)],
        vec![string_field("responses", RESPONSES_MODES)],
    )
}

fn api_settings(api: &str, api_class: &str, keys: &[SettingsKey]) -> Declaration {
    class_declaration(
        &format!("{api_class}Settings"),
        format!("The value of settings.SEAMPACT[\"{api}\"]."),
        Vec::new(),
        vec![TypeUse::named(TYPED_DICT), TypeUse::named(NOT_TOTAL)],
        keys.iter()
            .map(|key| string_field(&key.name, &key.annotation))
            .collect(),
    )
}

// A class attribute whose annotation is written as text.
fn string_field(name: &str, annotation: &str) -> Member {
    field(name, TypeUse::named(annotation), None)
}
