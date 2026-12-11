//! The `django` module of one api: the declaration of its boundary middleware, which the app
//! lists first in `MIDDLEWARE` as `<package>.django.<Api>Boundary`. It records the api, the
//! version of the generator, the api's contract and settings keys, its handler resources, the
//! framework majors `generate` accepted, the entry's `frameworkRoutes`, and the target options
//! the boundary reads at run time, each a Python literal.

use indexmap::IndexMap;
use seampact_code_model::{
    Argument, CallSplit, Declaration, Expression, Item, Member, SourceFile, TypeUse,
    python_import_groups,
};
use seampact_family_python::{
    ABC_ALIAS, TYPING_ALIAS, class_declaration, constant, generic, module_import, tuple_literal,
};
use seampact_target::{
    FrameworkRouteAllowance, FrameworkRouteCheck, PythonFrameworkSupport,
    PythonTargetCompatibility, PythonVersionUnit,
};

use crate::target_options::RunTimeOption;

const DJANGO_RUNTIME_ALIAS: &str = "_django_runtime";
const CONTRACT_MODULE: &str = ".contract";
const CONTRACT_ALIAS: &str = "_contract";
const SETTINGS_ALIAS: &str = "_settings";
const ACCEPTED_FRAMEWORK: &str = "AcceptedFramework";
const VERSION_UNIT: &str = "VersionUnit";
const FRAMEWORK_ROUTE_RULE: &str = "FrameworkRouteRule";
const HANDLER_RESOURCES: &str = "handler_resources";

/// The module of the settings an api's boundary reads its keys from.
pub const SETTINGS_MODULE: &str = ".settings";

/// The runtime class a generated boundary extends, and the alias of its module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundaryBase {
    /// The module of the runtime class.
    pub module: &'static str,
    /// The alias the generated module imports it under.
    pub alias: &'static str,
    /// The class.
    pub name: &'static str,
}

/// The boundary every Django target extends, unless it adds settings keys the boot check reads.
pub const DJANGO_BOUNDARY_BASE: BoundaryBase = BoundaryBase {
    module: "seampact.django.runtime",
    alias: DJANGO_RUNTIME_ALIAS,
    name: "ContractBoundary",
};

/// The package and major the generated models are written for (Pydantic 2 on Ninja), accepted
/// by that major alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelFramework<'run> {
    /// The package.
    pub package: &'run str,
    /// The major.
    pub major: &'run str,
}

/// What the boundary declaration records.
#[derive(Debug, Clone)]
pub struct BoundaryInput<'run> {
    /// The api's id.
    pub api: &'run str,
    /// The api's class-name stem, `<api_class>Boundary` the class.
    pub api_class: &'run str,
    /// The generator's version.
    pub generated_by: &'run str,
    /// Each handler resource's settings key and the operations it serves; none leaves the
    /// attribute out.
    pub handler_resources: &'run IndexMap<String, Vec<String>>,
    /// The run-time defaults, one attribute each.
    pub run_time_options: &'run [RunTimeOption],
    /// The target's row of the compatibility matrix; `None` for a target the matrix does not
    /// record.
    pub matrix: Option<&'run PythonTargetCompatibility>,
    /// The entry's `allowUntested` items.
    pub allow_untested: &'run [String],
    /// The entry's `frameworkRoutes`.
    pub framework_routes: &'run [FrameworkRouteAllowance],
    /// The target's own boundary class when it adds settings keys the boot check reads.
    pub base: BoundaryBase,
    /// The settings module; `None` for a target that takes the api's handlers and hooks in code
    /// rather than from `settings.SEAMPACT`.
    pub settings_module: Option<&'run str>,
    /// The package and major of the generated models, when the target has them.
    pub model_framework: Option<ModelFramework<'run>>,
}

/// The routes the entry's `frameworkRoutes` check lets through; none when the check is off.
#[must_use]
pub fn allowed_framework_routes(check: &FrameworkRouteCheck) -> Vec<FrameworkRouteAllowance> {
    match check {
        FrameworkRouteCheck::On { allowed, .. } => allowed.clone(),
        FrameworkRouteCheck::Off => Vec::new(),
    }
}

/// The `django` module of `input`'s api.
#[must_use]
pub fn boundary_module(input: &BoundaryInput<'_>) -> SourceFile {
    let mut imports = vec![
        module_import(input.base.module, input.base.alias),
        module_import(CONTRACT_MODULE, CONTRACT_ALIAS),
    ];
    let mut frameworks = accepted_frameworks(input.matrix, input.allow_untested);

    frameworks.extend(input.model_framework.map(model_framework));

    let framework_routes: Vec<Expression> =
        input.framework_routes.iter().map(framework_route).collect();

    if !frameworks.is_empty() || !framework_routes.is_empty() {
        imports.push(module_import(
            DJANGO_BOUNDARY_BASE.module,
            DJANGO_RUNTIME_ALIAS,
        ));
    }

    let mut members = vec![
        text_attribute("api", input.api),
        text_attribute("generated_by", input.generated_by),
        constant(
            "contract",
            None,
            Expression::Name(format!("{CONTRACT_ALIAS}.CONTRACT")),
        ),
    ];

    if let Some(settings_module) = input.settings_module {
        imports.push(module_import(settings_module, SETTINGS_ALIAS));
        members.push(constant(
            "settings_keys",
            None,
            Expression::Name(format!("{SETTINGS_ALIAS}.SETTINGS_KEYS")),
        ));
    }

    if !input.handler_resources.is_empty() {
        imports.push(module_import("typing", TYPING_ALIAS));
        imports.push(module_import("collections.abc", ABC_ALIAS));
        members.push(handler_resources(input.handler_resources));
    }

    members.extend(
        input
            .run_time_options
            .iter()
            .map(|option| constant(option.attribute, None, option.value.clone())),
    );
    members.push(constant(
        "frameworks",
        None,
        Expression::TupleOnePerLine(frameworks),
    ));
    members.push(constant(
        "framework_routes",
        None,
        Expression::TupleOnePerLine(framework_routes),
    ));

    SourceFile {
        namespace: None,
        doc: vec![format!(
            "The Django boundary of api '{}': list {}Boundary first in MIDDLEWARE.",
            input.api, input.api_class
        )],
        import_groups: python_import_groups(&imports),
        items: vec![Item::Declaration(boundary_class(input, members))],
    }
}

fn boundary_class(input: &BoundaryInput<'_>, members: Vec<Member>) -> Declaration {
    class_declaration(
        &format!("{}Boundary", input.api_class),
        format!("The boundary middleware of api '{}'.", input.api),
        Vec::new(),
        vec![TypeUse::named(&format!(
            "{}.{}",
            input.base.alias, input.base.name
        ))],
        members,
    )
}

fn text_attribute(name: &str, text: &str) -> Member {
    constant(name, None, Expression::StringLiteral(text.to_owned()))
}

// Each handler resource's settings key and the operations it serves, so a missing factory names
// them.
fn handler_resources(handler_resources: &IndexMap<String, Vec<String>>) -> Member {
    let entries = handler_resources
        .iter()
        .map(|(resource, operation_ids)| {
            (
                Expression::StringLiteral(resource.clone()),
                operation_tuple(operation_ids),
            )
        })
        .collect();
    let annotation = generic(
        &format!("{TYPING_ALIAS}.ClassVar"),
        vec![generic(
            &format!("{ABC_ALIAS}.Mapping"),
            vec![
                TypeUse::named("str"),
                generic(
                    &format!("{ABC_ALIAS}.Sequence"),
                    vec![TypeUse::named("str")],
                ),
            ],
        )],
    );

    constant(
        HANDLER_RESOURCES,
        Some(annotation),
        Expression::DictionaryOnePerLine(entries),
    )
}

// One operation is the tuple `("a",)`; several split as a call with no callee, hugged or one per
// line.
fn operation_tuple(operation_ids: &[String]) -> Expression {
    if let [only] = operation_ids {
        return tuple_literal(&[only.as_str()]);
    }

    Expression::SplitCall {
        callee: Box::new(Expression::Name(String::new())),
        arguments: operation_ids
            .iter()
            .map(|operation_id| {
                Argument::positional(Expression::StringLiteral(operation_id.clone()))
            })
            .collect(),
        split: CallSplit::HugOrExplode,
    }
}

// The matrix row's frameworks, each by its unit, with the entry's `allowUntested` units and the
// tested minors.
fn accepted_frameworks(
    matrix: Option<&PythonTargetCompatibility>,
    allow_untested: &[String],
) -> Vec<Expression> {
    let Some(matrix) = matrix else {
        return Vec::new();
    };

    std::iter::once(&matrix.framework)
        .chain(&matrix.companions)
        .map(|framework| accepted_framework(framework, allow_untested))
        .collect()
}

fn accepted_framework(framework: &PythonFrameworkSupport, allow_untested: &[String]) -> Expression {
    let unit = match framework.unit {
        PythonVersionUnit::Major => "MAJOR",
        PythonVersionUnit::Minor => "MINOR",
    };
    let mut arguments = vec![
        named(
            "package",
            Expression::StringLiteral(framework.package.clone()),
        ),
        named("unit", version_unit(unit)),
        named(
            "accepted",
            string_tuple(&accepted_units(framework, allow_untested)),
        ),
    ];

    if let Some(tested_minors) = framework
        .tested_minors
        .as_ref()
        .filter(|minors| !minors.is_empty())
    {
        arguments.push(named("tested_minors", string_tuple(tested_minors)));
    }

    runtime_call(ACCEPTED_FRAMEWORK, arguments)
}

// The units `generate` accepts: the tested ones, then those the entry's `allowUntested` names.
fn accepted_units(framework: &PythonFrameworkSupport, allow_untested: &[String]) -> Vec<String> {
    let prefix = format!("{}@", framework.id);
    let mut accepted = framework.tested.clone();

    accepted.extend(
        allow_untested
            .iter()
            .filter_map(|item| item.strip_prefix(&prefix))
            .filter(|unit| !framework.tested.iter().any(|tested| tested == unit))
            .map(str::to_owned),
    );

    accepted
}

fn model_framework(model: ModelFramework<'_>) -> Expression {
    runtime_call(
        ACCEPTED_FRAMEWORK,
        vec![
            named(
                "package",
                Expression::StringLiteral(model.package.to_owned()),
            ),
            named("unit", version_unit("MAJOR")),
            named("accepted", string_tuple(&[model.major.to_owned()])),
        ],
    )
}

fn framework_route(allowed: &FrameworkRouteAllowance) -> Expression {
    let method = allowed.method.as_ref().map_or(Expression::Null, |method| {
        Expression::StringLiteral(method.clone())
    });

    runtime_call(
        FRAMEWORK_ROUTE_RULE,
        vec![
            named("path", Expression::StringLiteral(allowed.path.clone())),
            named("method", method),
            named("reason", Expression::StringLiteral(allowed.reason.clone())),
        ],
    )
}

fn runtime_call(class: &str, arguments: Vec<Argument>) -> Expression {
    Expression::SplitCall {
        callee: Box::new(Expression::Name(format!("{DJANGO_RUNTIME_ALIAS}.{class}"))),
        arguments,
        split: CallSplit::HugOrExplode,
    }
}

fn version_unit(unit: &str) -> Expression {
    Expression::Name(format!("{DJANGO_RUNTIME_ALIAS}.{VERSION_UNIT}.{unit}"))
}

fn named(name: &str, value: Expression) -> Argument {
    Argument {
        name: Some(name.to_owned()),
        value,
    }
}

fn string_tuple(items: &[String]) -> Expression {
    let texts: Vec<&str> = items.iter().map(String::as_str).collect();

    tuple_literal(&texts)
}
