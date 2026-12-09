//! The api's decorator of API Platform's main state processor (`ReplyDecoratorFile.php`): it names
//! the api's contract class and id, and the runtime base writes the reply of a generated result.

use seampact_code_model::{
    Modifier, PHP, PhpClassFile, TypeUse, class_declaration, class_members, doc_lines, exported,
};
use seampact_gen_symfony::{
    ClassRole, FlavourInput, GeneratedClass, class_name_of, exclude_attribute, protected_returning,
    string_type,
};
use seampact_target::TargetFailure;

use crate::php::{ApiPlatformPlacement, runtime_class};

/// The reply decorator class and the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a runtime class the runtime lacks.
pub(crate) fn reply_decorator_declaration(
    input: &FlavourInput<'_, ApiPlatformPlacement>,
) -> Result<GeneratedClass, TargetFailure> {
    let names = input.names;
    let mut file = PhpClassFile::new(&PHP, input.claimed.reply_decorator_class());
    let mut declaration = class_declaration(
        file.short_name(),
        doc_lines(&format!(
            "Writes the contract reply of api '{}' for a generated result, between API Platform's write and serialize steps.",
            names.api_key()
        )),
        vec![Modifier::Final],
    );

    declaration.attributes = vec![exclude_attribute(&mut file)];
    declaration.extends = vec![TypeUse::named(
        &file.type_name(&runtime_class("ReplyDecorator")?),
    )];

    let contract = class_name_of(&mut file, names.class_of(ClassRole::Contract)?);

    declaration.members = class_members(
        Vec::new(),
        vec![
            protected_returning("contractClass", string_type(), contract),
            protected_returning("apiId", string_type(), exported(input.ir.api.id.as_str())),
        ],
    );

    Ok((file, declaration))
}
