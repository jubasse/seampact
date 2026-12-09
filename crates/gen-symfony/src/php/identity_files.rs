//! The classes Symfony matches by type, generated per api over the shared runtime
//! (`ApiIdentityFiles.php`): the `SeampactOperation` attribute the boundary reads, and the
//! decider, scope resolver, unexpected-error listener and input rules interfaces the bundle
//! autoconfigures or looks up, so one api never runs another's handlers, hooks or listener.

use seampact_code_model::{
    Argument, Attribute, Declaration, Expression, Modifier, PHP, PhpClassFile, TypeUse,
    api_interface_declaration, class_declaration, doc_lines,
};
use seampact_target::TargetFailure;

use crate::convention::ClassRole;
use crate::php::names::SymfonyNames;

const ATTRIBUTE_CLASS: &str = "\\Attribute";
const ATTRIBUTE_TARGET: &str = "\\Attribute::TARGET_METHOD";

/// The operation attribute and the four interfaces, each with the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a runtime class the runtime lacks.
pub(crate) fn api_identity_declarations(
    names: &SymfonyNames,
) -> Result<Vec<(PhpClassFile, Declaration)>, TargetFailure> {
    let api = names.api_key();
    let mut declarations = vec![
        operation_attribute(names)?,
        api_interface_declaration(
            &PHP,
            names.class_of(ClassRole::Decider)?,
            &names.runtime("Decider")?,
            &format!("A decider of api '{api}': implement it, with autoconfiguration on."),
        ),
        api_interface_declaration(
            &PHP,
            names.class_of(ClassRole::ScopeResolver)?,
            &names.runtime("ScopeResolver")?,
            &format!("A scope resolver of api '{api}': implement it, with autoconfiguration on."),
        ),
        api_interface_declaration(
            &PHP,
            names.class_of(ClassRole::UnexpectedErrorListener)?,
            &names.runtime("UnexpectedErrorListener")?,
            &format!(
                "Told of every failure api '{api}' answers with its 500: alias this interface to your listener."
            ),
        ),
    ];

    if let Some(input_rules) = names.input_rules() {
        declarations.push(api_interface_declaration(
            &PHP,
input_rules,
            &names.runtime("InputRules")?,
            &format!(
                "The app's input rules of api '{api}', one class per operation and input part: implement it, with autoconfiguration on."
            ),
        ));
    }

    Ok(declarations)
}

fn operation_attribute(names: &SymfonyNames) -> Result<(PhpClassFile, Declaration), TargetFailure> {
    let mut file = PhpClassFile::new(&PHP, names.class_of(ClassRole::OperationAttribute)?);
    let parent = file.type_name(&names.runtime("OperationMark")?);
    let mut declaration = class_declaration(
        file.short_name(),
        doc_lines(&format!(
            "Marks a controller method as the handler of one operation of api '{}'.",
            names.api_key()
        )),
        vec![Modifier::Final, Modifier::Readonly],
    );

    declaration.extends = vec![TypeUse::named(&parent)];
    declaration.attributes = vec![Attribute {
        name: ATTRIBUTE_CLASS.to_owned(),
        arguments: vec![Argument::positional(Expression::Name(
            ATTRIBUTE_TARGET.to_owned(),
        ))],
    }];

    Ok((file, declaration))
}
