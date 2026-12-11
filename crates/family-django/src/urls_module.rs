//! The `URLconf` of one api: one `path()` entry per contract path, which the app includes at `""`
//! in its root `URLconf`. Each placeholder uses Django's `str` converter, so it takes one whole
//! segment, and is named `path_<attribute>`, so a parameter named `request` or `self` never meets
//! the view's own arguments. Per path depth, literal segments come before placeholders, as the
//! route table orders them. An entry is named `seampact.<api>.<operationId>` after the path's
//! first operation, and points to the view the target names.

use indexmap::IndexMap;
use seampact_code_model::{
    Argument, CallSplit, Expression, Import, Item, SourceFile, Statement, python_import_groups,
};
use seampact_diagnostics::InternalError;
use seampact_family_python::{RouteEntry, module_import};
use seampact_target::TargetFailure;

/// The prefix of each converter name: the view receives the value of parameter attribute `a` as
/// `path_a`.
pub const PATH_ARGUMENT_PREFIX: &str = "path_";

const URLS_MODULE: &str = "django.urls";
const URLS_ALIAS: &str = "_urls";
const PATH_FUNCTION: &str = "path";
const NAME_ARGUMENT: &str = "name";
const URLPATTERNS: &str = "urlpatterns";

/// A contract path and the route entries of the operations it serves, in the api's operation
/// order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractPath {
    first: RouteEntry,
    others: Vec<RouteEntry>,
}

impl ContractPath {
    /// The path's first operation, which names the path and gives its segments.
    #[must_use]
    pub const fn first(&self) -> &RouteEntry {
        &self.first
    }

    /// The entries of the path's operations, the first one included.
    pub fn entries(&self) -> impl Iterator<Item = &RouteEntry> {
        std::iter::once(&self.first).chain(&self.others)
    }

    /// The `path()` route: no leading slash, `<str:path_attribute>` for each placeholder.
    #[must_use]
    pub fn django_route(&self) -> String {
        self.first
            .segments
            .iter()
            .map(|segment| match &segment.attribute {
                None => segment.text.clone(),
                Some(attribute) => format!("<str:{PATH_ARGUMENT_PREFIX}{attribute}>"),
            })
            .collect::<Vec<String>>()
            .join("/")
    }
}

/// The api's paths in route order, each with its operations in `operation_order`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a route whose operation is not in `operation_order`.
pub fn contract_paths(
    routes: &[RouteEntry],
    operation_order: &[&str],
) -> Result<Vec<ContractPath>, TargetFailure> {
    let mut grouped: IndexMap<&str, Vec<(usize, &RouteEntry)>> = IndexMap::new();

    for route in routes {
        let position = operation_order
            .iter()
            .position(|operation_id| *operation_id == route.operation_id.as_str())
            .ok_or_else(|| {
                InternalError::new(format!(
                    "the operation '{}' is not in the api's operation order",
                    route.operation_id
                ))
            })?;

        grouped
            .entry(route.contract_path.as_str())
            .or_default()
            .push((position, route));
    }

    grouped
        .into_values()
        .map(|mut entries| {
            entries.sort_by_key(|(position, _)| *position);

            let mut sorted = entries.into_iter().map(|(_, entry)| entry.clone());
            let first = sorted
                .next()
                .ok_or_else(|| InternalError::new("a contract path serves no operation"))?;

            Ok(ContractPath {
                first,
                others: sorted.collect(),
            })
        })
        .collect()
}

/// Each operation's route under the name the `URLconf` registers for its path, for
/// `<Api>RouteNames`.
#[must_use]
pub fn routes_named_by_path(paths: &[ContractPath]) -> Vec<RouteEntry> {
    paths
        .iter()
        .flat_map(|contract_path| {
            contract_path.entries().map(|entry| RouteEntry {
                name: contract_path.first.name.clone(),
                ..entry.clone()
            })
        })
        .collect()
}

/// The `URLconf` of `api`; `view_of` imports the target's views module into the `URLconf`, by
/// pushing its import, and returns the view expression of a path.
pub fn urls_module(
    api: &str,
    paths: &[ContractPath],
    mut view_of: impl FnMut(&ContractPath, &mut Vec<Import>) -> Expression,
) -> SourceFile {
    let mut imports = vec![module_import(URLS_MODULE, URLS_ALIAS)];
    let patterns: Vec<Expression> = paths
        .iter()
        .map(|contract_path| {
            let view = view_of(contract_path, &mut imports);

            path_call(contract_path, view)
        })
        .collect();

    SourceFile {
        namespace: None,
        doc: vec![format!(
            "The URL patterns of api '{api}': include them at \"\" in the root URLconf."
        )],
        import_groups: python_import_groups(&imports),
        items: vec![Item::Script(vec![Statement::Assign {
            target: Expression::Name(URLPATTERNS.to_owned()),
            value: Expression::ListOnePerLine(patterns),
        }])],
    }
}

fn path_call(contract_path: &ContractPath, view: Expression) -> Expression {
    Expression::SplitCall {
        callee: Box::new(Expression::Name(format!("{URLS_ALIAS}.{PATH_FUNCTION}"))),
        arguments: vec![
            Argument::positional(Expression::StringLiteral(contract_path.django_route())),
            Argument::positional(view),
            Argument {
                name: Some(NAME_ARGUMENT.to_owned()),
                value: Expression::StringLiteral(contract_path.first.name.clone()),
            },
        ],
        split: CallSplit::Explode,
    }
}
