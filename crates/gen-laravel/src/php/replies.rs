//! Makes the shared result and exception classes reply through the boundary
//! (`LaravelReplies.php`): each success and errors class is `Responsable`, so Laravel's router
//! hands it to the runtime's `Replies::result`, and the api's exception base renders itself
//! with `Replies::thrown`, its params read from `contractParams()`.

use seampact_code_model::{
    ApiDeclaration, ApiLayout, Declaration, DeclarationRole, Expression, Member, Method,
    OperationPart, PHP_LARAVEL, PhpClassFile, Statement, TypeUse, Visibility, call_on, doc_lines,
    dumped, method, parameter, print_type_use, static_call, this_member, variable,
};
use seampact_ir::ContractIr;
use seampact_target::TargetFailure;

use crate::php::names::LaravelNames;

const RESPONSABLE: &str = "Illuminate\\Contracts\\Support\\Responsable";
const REQUEST: &str = "Illuminate\\Http\\Request";
const RESPONSE: &str = "Symfony\\Component\\HttpFoundation\\Response";
const CONTRACT_PARAMS_METHOD: &str = "contractParams";
const REQUEST_PARAMETER: &str = "request";

/// Makes each success and errors class of an operation `Responsable`, the api's exception base
/// render itself, and each error class with params give them to it.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a runtime class the runtime lacks.
pub(crate) fn decorate_replies(
    declarations: &mut [ApiDeclaration],
    ir: &ContractIr,
    names: &LaravelNames,
) -> Result<(), TargetFailure> {
    let api_id = ir.api.id.as_str();

    for api_declaration in declarations {
        let ApiDeclaration {
            role,
            declaration,
            names: file,
            ..
        } = api_declaration;

        match role {
            DeclarationRole::OperationPart {
                part: OperationPart::Response(_) | OperationPart::Errors,
                ..
            } => responsable(file, declaration, names, api_id)?,
            DeclarationRole::ErrorBase => rendering_base(file, declaration, names, api_id)?,
            DeclarationRole::Error(code) => {
                if let Some(params_class) = params_class_of(ir, &names.layout, code.as_str()) {
                    declaration
                        .members
                        .push(Member::Method(contract_params_method(file, &params_class)));
                }
            }
            _ => {}
        }
    }

    Ok(())
}

// The class of the params schema an error code declares.
fn params_class_of(ir: &ContractIr, layout: &ApiLayout, code: &str) -> Option<String> {
    let params = ir.errors.get(code)?.params.as_ref()?;

    layout.schema_class(params.as_str()).map(str::to_owned)
}

fn responsable(
    file: &mut PhpClassFile,
    declaration: &mut Declaration,
    names: &LaravelNames,
    api_id: &str,
) -> Result<(), TargetFailure> {
    declaration
        .implements
        .push(TypeUse::named(&file.type_name(RESPONSABLE)));

    // Pint keeps the implemented interfaces in alphabetical order.
    declaration
        .implements
        .sort_by_key(|implemented| print_type_use(implemented, &PHP_LARAVEL).to_ascii_lowercase());

    let replies = file.name(&names.runtime("Replies")?);
    let request = file.name(REQUEST);
    let returns = TypeUse::named(&file.type_name(RESPONSE));

    declaration.members.push(Member::Method(method(
        "toResponse",
        Visibility::Public,
        doc_lines(&format!("@param {request} $request")),
        vec![parameter(REQUEST_PARAMETER, None)],
        Some(returns),
        Some(vec![Statement::Return(Some(static_call(
            &replies,
            "result",
            vec![
                variable(REQUEST_PARAMETER),
                dumped(api_id),
                Expression::This,
            ],
        )))]),
    )));

    Ok(())
}

fn rendering_base(
    file: &mut PhpClassFile,
    declaration: &mut Declaration,
    names: &LaravelNames,
    api_id: &str,
) -> Result<(), TargetFailure> {
    let replies = file.name(&names.runtime("Replies")?);
    let response = TypeUse::named(&file.type_name(RESPONSE));
    let request = TypeUse::named(&file.type_name(REQUEST));
    let thrown = static_call(
        &replies,
        "thrown",
        vec![
            variable(REQUEST_PARAMETER),
            dumped(api_id),
            call_on(Expression::This, "contractCode", Vec::new()),
            call_on(Expression::This, CONTRACT_PARAMS_METHOD, Vec::new()),
        ],
    );

    declaration.members.push(Member::Method(method(
        CONTRACT_PARAMS_METHOD,
        Visibility::Public,
        doc_lines("The params of the error, null when its code declares none."),
        Vec::new(),
        Some(TypeUse::named("object").nullable()),
        Some(vec![Statement::Return(Some(Expression::Null))]),
    )));
    declaration.members.push(Member::Method(method(
        "render",
        Visibility::Public,
        doc_lines("The reply Laravel's exception handler writes: the error in the api's format."),
        vec![parameter(REQUEST_PARAMETER, Some(request))],
        Some(response),
        Some(vec![Statement::Return(Some(thrown))]),
    )));

    Ok(())
}

fn contract_params_method(file: &mut PhpClassFile, params_class: &str) -> Method {
    method(
        CONTRACT_PARAMS_METHOD,
        Visibility::Public,
        Vec::new(),
        Vec::new(),
        Some(TypeUse::named(&file.type_name(params_class))),
        Some(vec![Statement::Return(Some(this_member("params")))]),
    )
}
