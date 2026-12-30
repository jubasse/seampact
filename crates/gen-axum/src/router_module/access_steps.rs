//! The hooks a route asks between the authentication and the input: its scopes, the outermost first.

use indexmap::IndexMap;
use seampact_family_rust::{HookMethodNames, HookRequest, RustNames, RustWriter};
use seampact_ir::{Operation, OperationScope, ValueSourceIn};
use seampact_plan::server_forms::Refusals;
use seampact_target::IrLocation;

use super::Bounds;
use super::planned_route::{Caller, Guests, PlannedRoute};
use super::route_steps::write_question;

/// The fields of each question that are the same on every route.
const SHARED_FIELDS: [&str; 2] = ["operation", "request"];
const PRINCIPAL_FIELD: &str = "principal";
const QUESTION_FIELD_MISSING: &str = "hook.question.missing";

/// One hook, asked with what the steps before it gave.
pub(super) struct AccessStep<'run> {
    hook: &'run HookMethodNames,
    /// The variables read from the request for the question, each with the function that reads it.
    reads: Vec<(String, String)>,
    /// The fields of the question, but for those every question has.
    fields: Vec<(String, String)>,
    /// The variable of the hook's answer; none when it only lets the request through.
    answer: Option<&'run str>,
}

/// What the steps of one operation are planned from.
pub(super) struct AccessPlan<'run, 'plan> {
    names: &'run RustNames,
    questions: &'plan IndexMap<String, HookRequest>,
    operation: &'run Operation,
    at: &'plan IrLocation,
    /// The variables of the route a question may borrow, by the field that takes each.
    locals: IndexMap<String, String>,
    /// The caller is an `Option`, which lends its value otherwise.
    has_guests: bool,
}

impl<'run, 'plan> AccessPlan<'run, 'plan> {
    pub(super) fn new(
        names: &'run RustNames,
        questions: &'plan IndexMap<String, HookRequest>,
        operation: &'run Operation,
        at: &'plan IrLocation,
        caller: &Caller<'_>,
    ) -> Self {
        let mut locals = IndexMap::new();
        let mut has_guests = false;

        if let Caller::Authenticated { guests, .. } = caller {
            locals.insert(PRINCIPAL_FIELD.to_owned(), PRINCIPAL_FIELD.to_owned());
            has_guests = *guests != Guests::None;
        }

        Self {
            names,
            questions,
            operation,
            at,
            locals,
            has_guests,
        }
    }

    /// The steps that resolve the scopes of the operation; none for one refused elsewhere.
    pub(super) fn scopes(&mut self, refusals: &mut Refusals) -> Option<Vec<AccessStep<'run>>> {
        let operation = self.operation;

        operation
            .scopes
            .iter()
            .enumerate()
            .map(|(index, scope)| {
                let at = self.at.below_index("scopes", index);

                self.scope(scope, &at, refusals)
            })
            .collect()
    }

    fn scope(
        &mut self,
        scope: &'run OperationScope,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Option<AccessStep<'run>> {
        let id = scope.scope.as_str();
        let hook = self.names.hooks.scopes.get(id)?;
        let answer = self.names.hooks.scope_values.get(id)?.field.as_str();
        let id_local = scope_id_local(answer);

        // The `hooks` module refuses an id read from elsewhere.
        if scope.source.r#in != ValueSourceIn::Path {
            return None;
        }

        let reads = vec![(
            id_local.clone(),
            self.path_reader(scope.source.name.as_deref()?)?,
        )];
        let fields = self.question(hook, &[("id", id_local)], at, refusals)?;

        self.locals.insert(answer.to_owned(), answer.to_owned());

        Some(AccessStep {
            hook,
            reads,
            fields,
            answer: Some(answer),
        })
    }

    /// The function that reads the path parameter `name` alone.
    fn path_reader(&self, name: &str) -> Option<String> {
        let inputs = self
            .names
            .operation_inputs
            .get(self.operation.id.as_str())?;
        let path = inputs.path.as_ref()?;

        Some(format!(
            "operations::{}::{}",
            path.type_name,
            path.reader_of(name)?
        ))
    }

    /// The fields of the question to `hook`, from `own`, the variables of this question alone, and those of the route.
    fn question(
        &self,
        hook: &HookMethodNames,
        own: &[(&str, String)],
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Option<Vec<(String, String)>> {
        let mut fields = Vec::new();

        for field in self.questions.get(&hook.request)?.fields() {
            let name = field.name();

            if SHARED_FIELDS.contains(&name) {
                continue;
            }

            let local = own
                .iter()
                .find_map(|(own_name, local)| (*own_name == name).then_some(local))
                .or_else(|| self.locals.get(name));
            let value = if self.has_guests && name == PRINCIPAL_FIELD {
                Some(format!("{PRINCIPAL_FIELD}.as_ref()"))
            } else {
                field.value_of(local.map(String::as_str))
            };
            let Some(value) = value else {
                refusals.inconsistent(
                    QUESTION_FIELD_MISSING,
                    &format!("Nothing gives the '{name}' the hook '{}' asks", hook.method),
                    at,
                );

                return None;
            };

            fields.push((name.to_owned(), value));
        }

        Some(fields)
    }
}

/// The variable of a scope's id, beside `field`, the one of the app's value.
fn scope_id_local(field: &str) -> String {
    format!("{field}_id")
}

impl AccessStep<'_> {
    pub(super) fn write(&self, steps: &mut RustWriter, route: &PlannedRoute<'_>, bounds: &Bounds) {
        for (local, reader) in &self.reads {
            steps.call_after(
                &format!("let {local} ="),
                &format!("{reader}("),
                &["&request".to_owned()],
                ")?;",
            );
        }

        write_question(steps, route, bounds, self.hook, &self.fields);

        match self.answer {
            Some(answer) => steps.binding(answer, "answer.into_result()?"),
            None => steps.line("answer.into_result()?;"),
        }

        steps.blank_line();
    }
}
