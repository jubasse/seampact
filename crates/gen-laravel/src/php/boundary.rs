//! The api's boundary wiring (`BoundaryClasses.php`): the boundary and access middleware, each
//! naming the contract class, the service provider the app lists in `bootstrap/providers.php`
//! with its boot check switches and the container tags of its deciders, scope resolvers and
//! input rules and the key of its idempotency store, the interface the app binds its
//! unexpected-error listener to, and the interface its input rules implement.

use seampact_code_model::{
    ArrayEntry, ArrayLayout, Declaration, Expression, Method, Modifier, PHP_LARAVEL, PhpClassFile,
    Statement, TypeUse, Visibility, api_interface_declaration, class_constant, class_declaration,
    class_members, doc_lines, dumped, function_call, method, public_constant, static_member,
};
use seampact_family_php::BootCheckSwitches;
use seampact_ir::ContractIr;
use seampact_target::TargetFailure;

use crate::convention::ClassRole;
use crate::php::names::LaravelNames;
use crate::php::route_files::CONFIG_FILE;

const STRING_TYPE: &str = "string";

/// What the boundary classes are built from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BoundaryInput<'run> {
    /// The api's IR.
    pub ir: &'run ContractIr,
    /// The names of the api's classes.
    pub names: &'run LaravelNames,
    /// The boot check's switches, `None` when it is off.
    pub boot_check: Option<BootCheckSwitches>,
}

/// The two middleware, the service provider and the two interfaces, each with the file that
/// claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a runtime class the runtime lacks.
pub(crate) fn boundary_declarations(
    input: &BoundaryInput<'_>,
) -> Result<Vec<(PhpClassFile, Declaration)>, TargetFailure> {
    let names = input.names;
    let api_id = input.ir.api.id.as_str();
    let (listener_file, listener) = api_interface_declaration(
        &PHP_LARAVEL,
        names.class_of(ClassRole::UnexpectedErrorListener)?,
        &names.runtime("UnexpectedErrorListener")?,
        &format!(
            "Told of every failure api '{api_id}' answers with its 500: bind your listener to this interface."
        ),
    );
    let (rules_file, rules) = api_interface_declaration(
        &PHP_LARAVEL,
        names.class_of(ClassRole::InputRules)?,
        &names.runtime("InputRules")?,
        &format!(
            "The app's input rules of api '{api_id}', one class per operation and input part: tag each with the provider's INPUT_RULES_TAG."
        ),
    );

    Ok(vec![
        middleware_declaration(
            input,
            ClassRole::Boundary,
            "BoundaryMiddleware",
            "steps 1 and 10 of every request under its base paths",
        )?,
        middleware_declaration(
            input,
            ClassRole::AccessMiddleware,
            "AccessMiddleware",
            "steps 2 to 5 of each contract route",
        )?,
        provider_declaration(input)?,
        (listener_file, listener),
        (rules_file, rules),
    ])
}

fn middleware_declaration(
    input: &BoundaryInput<'_>,
    role: ClassRole,
    runtime_base: &str,
    purpose: &str,
) -> Result<(PhpClassFile, Declaration), TargetFailure> {
    let mut file = PhpClassFile::new(&PHP_LARAVEL, input.names.class_of(role)?);
    let extends = file.type_name(&input.names.runtime(runtime_base)?);
    let mut declaration = class_declaration(
        file.short_name(),
        vec![format!(
            "The {runtime_base} of api '{}': {purpose}.",
            input.ir.api.id
        )],
        vec![Modifier::Final],
    );

    declaration.extends = vec![TypeUse::named(&extends)];
    declaration.members = class_members(
        Vec::new(),
        vec![class_name_method(
            &mut file,
            "contractClass",
            input.names.class_of(ClassRole::Contract)?,
        )],
    );

    Ok((file, declaration))
}

fn provider_declaration(
    input: &BoundaryInput<'_>,
) -> Result<(PhpClassFile, Declaration), TargetFailure> {
    let names = input.names;
    let api_id = input.ir.api.id.as_str();
    let mut file = PhpClassFile::new(&PHP_LARAVEL, names.class_of(ClassRole::ServiceProvider)?);
    let extends = file.type_name(&names.runtime("ContractServiceProvider")?);
    let mut declaration = class_declaration(
        file.short_name(),
        vec![format!(
            "Serves api '{api_id}': list it in bootstrap/providers.php, then call Route::seampact('{api_id}') in the app's routes."
        )],
        vec![Modifier::Final],
    );

    declaration.extends = vec![TypeUse::named(&extends)];

    let hooks = file.name(&names.runtime("Hooks")?);
    let constants = vec![
        public_constant(
            "DECIDERS_TAG",
            doc_lines("The container tag of the deciders of this api."),
            tag_value(&hooks, api_id, "DECIDERS_TAG_SUFFIX"),
        ),
        public_constant(
            "SCOPE_RESOLVERS_TAG",
            doc_lines("The container tag of the scope resolvers of this api."),
            tag_value(&hooks, api_id, "SCOPE_RESOLVERS_TAG_SUFFIX"),
        ),
        public_constant(
            "INPUT_RULES_TAG",
            doc_lines("The container tag of the input rules of this api."),
            tag_value(&hooks, api_id, "INPUT_RULES_TAG_SUFFIX"),
        ),
        public_constant(
            "IDEMPOTENCY_STORE_KEY",
            doc_lines("The container key the app binds the idempotency store of this api under."),
            tag_value(&hooks, api_id, "IDEMPOTENCY_STORE_KEY_SUFFIX"),
        ),
    ];
    let methods = vec![
        class_name_method(
            &mut file,
            "contractClass",
            names.class_of(ClassRole::Contract)?,
        ),
        class_name_method(
            &mut file,
            "boundaryClass",
            names.class_of(ClassRole::Boundary)?,
        ),
        class_name_method(
            &mut file,
            "accessClass",
            names.class_of(ClassRole::AccessMiddleware)?,
        ),
        published_config_method(),
        boot_check_method(input.boot_check),
    ];

    declaration.members = class_members(constants, methods);

    Ok((file, declaration))
}

/// The tag as an expression over the runtime's `Hooks` constants, so the strings live in the
/// runtime alone.
fn tag_value(hooks: &str, api_id: &str, suffix_constant: &str) -> Expression {
    Expression::Concat(vec![
        static_member(hooks, "TAG_PREFIX"),
        dumped(api_id),
        static_member(hooks, suffix_constant),
    ])
}

// `protected function <name>(): string { return <Class>::class; }`.
fn class_name_method(file: &mut PhpClassFile, name: &str, class_name: &str) -> Method {
    let written = file.name(class_name);

    method(
        name,
        Visibility::Protected,
        Vec::new(),
        Vec::new(),
        Some(TypeUse::named(STRING_TYPE)),
        Some(vec![Statement::Return(Some(class_constant(&written)))]),
    )
}

fn published_config_method() -> Method {
    method(
        "publishedConfig",
        Visibility::Protected,
        doc_lines(
            "The api's run-time settings with their `env()` variables, published as config/seampact/<api>.php.",
        ),
        Vec::new(),
        Some(TypeUse::named(STRING_TYPE)),
        Some(vec![Statement::Return(Some(Expression::Concat(vec![
            function_call("dirname", vec![Expression::Name("__DIR__".to_owned())]),
            dumped(&format!("/{CONFIG_FILE}")),
        ])))]),
    )
}

fn boot_check_method(switches: Option<BootCheckSwitches>) -> Method {
    let Some(switches) = switches else {
        return method(
            "bootCheck",
            Visibility::Protected,
            Vec::new(),
            Vec::new(),
            Some(TypeUse::named("null")),
            Some(vec![Statement::Return(Some(Expression::Null))]),
        );
    };
    let entries = [
        ("hooks", switches.hooks),
        ("handlers", switches.handlers),
        ("frameworkRoutes", switches.framework_routes),
    ]
    .into_iter()
    .map(|(name, on)| ArrayEntry::keyed(dumped(name), Expression::Boolean(on)))
    .collect();

    method(
        "bootCheck",
        Visibility::Protected,
        doc_lines("@return array{hooks: bool, handlers: bool, frameworkRoutes: bool}"),
        Vec::new(),
        Some(TypeUse::named("array")),
        Some(vec![Statement::Return(Some(Expression::Array {
            layout: ArrayLayout::Wrapped,
            entries,
        }))]),
    )
}
