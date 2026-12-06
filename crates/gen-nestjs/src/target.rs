//! The `nestjs` target as the registry holds it: two Node server targets, one per reply mode, and
//! the wrapper that reads the `reply` option and hands the entry to the one that serves it.

use seampact_family_node_server::{
    AcceptedNodeServerOptions, FrameworkArtefacts, FrameworkModuleInput, FrameworkRow,
    HandlerParameters, NODE_SERVER_CONSUMES, NativeDocsPlacement, NodeFramework, NodeServer,
    node_server_metadata,
};
use seampact_json::JsonValue;
use seampact_target::{
    BasePathRouting, DescriptorSet, GenerateRequest, Generated, Generator, Refusal,
    TargetDefinition, TargetFailure, TargetId, TargetMetadata,
};

use crate::nestjs_docs_module::{NESTJS_DOCS_MODULE, nestjs_docs_module_source};
use crate::nestjs_module::{NESTJS_MODULE, nestjs_module_source};
use crate::nestjs_options::{REPLY_KEY, ReplyMode, check_reply_option, selected_reply_mode};
use crate::refusal_code;

/// The `NestJS` target reads the validator styles the compatibility data records for it, Standard
/// Schema and class-validator.
const NESTJS_ROW: FrameworkRow = FrameworkRow {
    id: TargetId::new("nestjs"),
    package: "@seampact/codegen-nestjs",
    artefacts: FrameworkArtefacts::WithNativeDocs,
    consumes: NODE_SERVER_CONSUMES,
    framework_docs_off_fix: Some("remove the `SwaggerModule.setup` call"),
    import_specifiers: None,
    base_paths: BasePathRouting::Shared,
    own_refusal_codes: refusal_code::ALL,
};

fn handler_module_source(
    input: &FrameworkModuleInput<'_>,
    refusals: &mut Vec<Refusal>,
) -> Result<String, TargetFailure> {
    nestjs_module_source(input, ReplyMode::Handler, refusals)
}

fn interceptor_module_source(
    input: &FrameworkModuleInput<'_>,
    refusals: &mut Vec<Refusal>,
) -> Result<String, TargetFailure> {
    nestjs_module_source(input, ReplyMode::Interceptor, refusals)
}

/// The `NestJS` framework whose handler wrapper writes the reply.
pub static NESTJS_HANDLER_FRAMEWORK: NodeFramework = nestjs_framework(handler_module_source);

/// The `NestJS` framework whose reply interceptor writes the reply.
pub static NESTJS_INTERCEPTOR_FRAMEWORK: NodeFramework =
    nestjs_framework(interceptor_module_source);

const fn nestjs_framework(
    framework_source: fn(
        &FrameworkModuleInput<'_>,
        &mut Vec<Refusal>,
    ) -> Result<String, TargetFailure>,
) -> NodeFramework {
    NodeFramework {
        native_docs: Some(NativeDocsPlacement {
            docs_module: NESTJS_DOCS_MODULE,
            docs_source: nestjs_docs_module_source,
        }),
        handler_parameters: HandlerParameters::InputThenDecorated,
        accepted_options: AcceptedNodeServerOptions {
            compression: false,
            rules: false,
            target_keys: &[REPLY_KEY],
        },
        check_own_options: Some(check_reply_option),
        ..NodeFramework::thin(
            node_server_metadata(&NESTJS_ROW),
            NESTJS_MODULE,
            framework_source,
        )
    }
}

static NESTJS_HANDLER: NodeServer = NodeServer {
    framework: &NESTJS_HANDLER_FRAMEWORK,
};

static NESTJS_INTERCEPTOR: NodeServer = NodeServer {
    framework: &NESTJS_INTERCEPTOR_FRAMEWORK,
};

/// The `NestJS` target: its own option `reply` picks the Node server target whose `nestjs` module
/// passes that reply mode to the boundary. That target reads every option, `reply` included, once.
#[derive(Debug)]
pub struct NestjsTarget;

impl NestjsTarget {
    fn served_by(options: Option<&JsonValue>) -> &'static NodeServer {
        match selected_reply_mode(options) {
            ReplyMode::Handler => &NESTJS_HANDLER,
            ReplyMode::Interceptor => &NESTJS_INTERCEPTOR,
        }
    }
}

impl Generator for NestjsTarget {
    fn metadata(&self) -> &TargetMetadata {
        &NESTJS_HANDLER_FRAMEWORK.metadata
    }

    fn generate(&self, request: &GenerateRequest<'_>) -> Result<Generated, TargetFailure> {
        Generator::generate(Self::served_by(request.options()), request)
    }

    // The generic describe reads no options of a target that provides nothing; this one refuses
    // them, as `generate` does.
    fn describe(
        &self,
        ir: &seampact_ir::ContractIr,
        options: &JsonValue,
    ) -> Result<DescriptorSet, TargetFailure> {
        let served = Self::served_by(Some(options));

        TargetDefinition::parse_options(served, Some(options))?;

        Generator::describe(served, ir, options)
    }
}

/// The `NestJS` target, the instance the registry holds.
pub static NESTJS: NestjsTarget = NestjsTarget;
