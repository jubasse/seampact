//! The generator contract: IR and options in, files, warnings or refusals out.

use std::collections::BTreeMap;
use std::fmt;

use seampact_ir::ContractIr;
use seampact_json::JsonValue;
use serde::{Deserialize, Serialize};

use crate::{
    ArtefactSet, DescriptorSet, FrameworkDocs, FrameworkRouteCheck, GenerateWarning, HookBootCheck,
    ImportSpecifierStyle, LinkSet, NO_MOUNT, NativeDocsDocument, Refusal, ResolvedLinkNeeds,
    TargetFailure, TargetMetadata, refuse_undeclared_artefacts, refuse_unmet_links,
    refuse_unsupported_ir,
};

/// One file a generator writes; the writer checks the path.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeneratedFile {
    /// The path, relative to the entry's output directory.
    pub path: String,
    /// The text.
    pub contents: String,
}

/// What a generator answers when it writes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Generated {
    /// The files.
    pub files: Vec<GeneratedFile>,
    /// The forms left to the developer's code.
    pub warnings: Vec<GenerateWarning>,
}

/// The refusals of a generator that writes no file.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct Refused(pub Vec<Refusal>);

impl fmt::Display for Refused {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let codes: Vec<&str> = self.0.iter().map(|refusal| refusal.code.as_str()).collect();

        write!(formatter, "refused: {}", codes.join(", "))
    }
}

impl std::error::Error for Refused {}

/// The `version` of each runtime package of a target installed for the entry, by package name,
/// as its `package.json` writes it; `null` when the package is not installed or writes none. Read
/// by the run planning, so a generator does no file I/O.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct InstalledRuntimes(BTreeMap<String, JsonValue>);

impl InstalledRuntimes {
    /// No runtime package.
    pub const NONE: Self = Self(BTreeMap::new());

    /// Records the `version` `package` writes, `null` for none.
    pub fn insert(&mut self, package: String, version: JsonValue) {
        self.0.insert(package, version);
    }

    /// The version of `package` as written: `None` when the package was not read, `null` when it
    /// is not installed.
    #[must_use]
    pub fn written(&self, package: &str) -> Option<&JsonValue> {
        self.0.get(package)
    }

    /// The installed version of `package` as text: `None` when the package was not read, not
    /// installed, or writes a version that is not text (see [`Self::written`]).
    #[must_use]
    pub fn version(&self, package: &str) -> Option<&str> {
        match self.0.get(package) {
            Some(JsonValue::String(version)) => Some(version),
            _ => None,
        }
    }
}

/// What the run planning hands a generator for one entry and api, borrowed for the run.
///
/// Each member is set one way, by its `with_<member>` setter taking the member's own type; a
/// generator reads the members through [`GenerateInput`].
#[derive(Debug, Clone, Copy)]
pub struct GenerateRequest<'run> {
    ir: &'run ContractIr,
    options: Option<&'run JsonValue>,
    needs: &'run ResolvedLinkNeeds,
    links: &'run LinkSet,
    artefacts: &'run ArtefactSet,
    allow_untested: &'run [String],
    framework_docs: Option<FrameworkDocs>,
    framework_routes: Option<&'run FrameworkRouteCheck>,
    hook_check: Option<HookBootCheck>,
    mount: Option<&'run str>,
    import_specifiers: Option<ImportSpecifierStyle>,
    native_docs_document: Option<&'run NativeDocsDocument>,
    installed_runtimes: &'run InstalledRuntimes,
    output_namespace: Option<&'run str>,
    output_path_below_module: Option<&'run str>,
}

static NO_NEEDS: ResolvedLinkNeeds = ResolvedLinkNeeds::NONE;
static NO_LINKS: LinkSet = LinkSet::NONE;
static NO_ARTEFACTS: ArtefactSet = ArtefactSet::NONE;
static NO_RUNTIMES: InstalledRuntimes = InstalledRuntimes::NONE;
static DEFAULT_FRAMEWORK_ROUTES: FrameworkRouteCheck = FrameworkRouteCheck::DEFAULT;

impl<'run> GenerateRequest<'run> {
    /// A request for `ir`, the api's IR filtered to the entry's operations, with no options,
    /// needs, links, artefacts or runtimes.
    #[must_use]
    pub fn new(ir: &'run ContractIr) -> Self {
        Self {
            ir,
            options: None,
            needs: &NO_NEEDS,
            links: &NO_LINKS,
            artefacts: &NO_ARTEFACTS,
            allow_untested: &[],
            framework_docs: None,
            framework_routes: None,
            hook_check: None,
            mount: None,
            import_specifiers: None,
            native_docs_document: None,
            installed_runtimes: &NO_RUNTIMES,
            output_namespace: None,
            output_path_below_module: None,
        }
    }

    /// With the entry's raw options; absent options read as `{}`.
    #[must_use]
    pub const fn with_options(mut self, options: Option<&'run JsonValue>) -> Self {
        self.options = options;
        self
    }

    /// With the target's needs, styles read.
    #[must_use]
    pub const fn with_needs(mut self, needs: &'run ResolvedLinkNeeds) -> Self {
        self.needs = needs;
        self
    }

    /// With the entry's links.
    #[must_use]
    pub const fn with_links(mut self, links: &'run LinkSet) -> Self {
        self.links = links;
        self
    }

    /// With the switched-on artefacts.
    #[must_use]
    pub const fn with_artefacts(mut self, artefacts: &'run ArtefactSet) -> Self {
        self.artefacts = artefacts;
        self
    }

    /// With the entry's `allowUntested` items; none when absent.
    #[must_use]
    pub const fn with_allow_untested(mut self, allow_untested: &'run [String]) -> Self {
        self.allow_untested = allow_untested;
        self
    }

    /// With the entry's `frameworkDocs`; `keep` when absent.
    #[must_use]
    pub const fn with_framework_docs(mut self, framework_docs: Option<FrameworkDocs>) -> Self {
        self.framework_docs = framework_docs;
        self
    }

    /// With the entry's framework-route check; the default check when absent.
    #[must_use]
    pub const fn with_framework_routes(
        mut self,
        framework_routes: Option<&'run FrameworkRouteCheck>,
    ) -> Self {
        self.framework_routes = framework_routes;
        self
    }

    /// With the entry's hook boot check level; `error` when absent.
    #[must_use]
    pub const fn with_hook_check(mut self, hook_check: Option<HookBootCheck>) -> Self {
        self.hook_check = hook_check;
        self
    }

    /// With the entry's `mount`; no prefix when absent.
    #[must_use]
    pub const fn with_mount(mut self, mount: Option<&'run str>) -> Self {
        self.mount = mount;
        self
    }

    /// With the import style of the consumers a provider is linked to; the target's own when
    /// absent.
    #[must_use]
    pub const fn with_import_specifiers(
        mut self,
        import_specifiers: Option<ImportSpecifierStyle>,
    ) -> Self {
        self.import_specifiers = import_specifiers;
        self
    }

    /// With the parsed document the `nativeDocs` artefact follows.
    #[must_use]
    pub const fn with_native_docs_document(
        mut self,
        native_docs_document: Option<&'run NativeDocsDocument>,
    ) -> Self {
        self.native_docs_document = native_docs_document;
        self
    }

    /// With the installed versions of the target's runtime packages.
    #[must_use]
    pub const fn with_installed_runtimes(
        mut self,
        installed_runtimes: &'run InstalledRuntimes,
    ) -> Self {
        self.installed_runtimes = installed_runtimes;
        self
    }

    /// With the namespace the language's project file gives the entry's output directory (the
    /// PSR-4 entries of `composer.json` for PHP); set for a native target, absent for the others.
    #[must_use]
    pub const fn with_output_namespace(mut self, output_namespace: Option<&'run str>) -> Self {
        self.output_namespace = output_namespace;
        self
    }

    /// The output directory below the module of a Go app.
    #[must_use]
    pub const fn with_output_path_below_module(
        mut self,
        output_path_below_module: Option<&'run str>,
    ) -> Self {
        self.output_path_below_module = output_path_below_module;
        self
    }

    /// The entry's raw options, for a generator that picks its definition by them before the
    /// checks run.
    #[must_use]
    pub const fn options(&self) -> Option<&'run JsonValue> {
        self.options
    }
}

/// What a family's typed `generate` receives: the request with its defaults applied and its
/// options parsed.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct GenerateInput<'run, Options> {
    /// The api's IR.
    pub ir: &'run ContractIr,
    /// The parsed options.
    pub options: Options,
    /// The target's needs; every non-optional one has its link.
    pub needs: &'run ResolvedLinkNeeds,
    /// The links, each accepted by the link check.
    pub links: &'run LinkSet,
    /// The switched-on artefacts, each declared.
    pub artefacts: &'run ArtefactSet,
    /// The `allowUntested` items of the entry: framework versions it accepts without a tested row.
    pub allow_untested: &'run [String],
    /// What the entry asks of the framework's own OpenAPI document.
    pub framework_docs: FrameworkDocs,
    /// The framework-route check.
    pub framework_routes: &'run FrameworkRouteCheck,
    /// The hook boot check level.
    pub hook_check: HookBootCheck,
    /// The mount, empty when the entry writes none.
    pub mount: &'run str,
    /// How relative imports name their modules.
    pub import_specifiers: ImportSpecifierStyle,
    /// The document the `nativeDocs` artefact follows; present exactly when it is on.
    pub native_docs_document: Option<&'run NativeDocsDocument>,
    /// The installed versions of the runtime packages.
    pub installed_runtimes: &'run InstalledRuntimes,
    /// The namespace of the entry's output directory, from the language's own project file
    /// (the PSR-4 entries of `composer.json` for PHP); present for a native target.
    pub output_namespace: Option<&'run str>,
    /// The entry's output directory as a path with `/` from the directory of the `go.mod` that
    /// covers it, empty for that directory itself; present for a Go target.
    pub output_path_below_module: Option<&'run str>,
}

/// What a family implements: the typed half of `defineTarget`.
pub trait TargetDefinition: Sync {
    /// The parsed options.
    type Options;

    /// The static metadata.
    fn metadata(&self) -> &TargetMetadata;

    /// Parses the entry's raw options; options that derive `Deserialize` call
    /// [`parse_options`](crate::parse_options).
    ///
    /// # Errors
    ///
    /// The refusals of options the target does not take.
    fn parse_options(&self, raw: Option<&JsonValue>) -> Result<Self::Options, TargetFailure>;

    /// Writes the files of one api.
    ///
    /// # Errors
    ///
    /// The refusals of forms the target cannot write.
    fn generate(
        &self,
        input: &GenerateInput<'_, Self::Options>,
    ) -> Result<Generated, TargetFailure>;

    /// The descriptors of the kinds the target provides; only a provider overrides it, and the
    /// registry test catches one that forgets.
    ///
    /// # Errors
    ///
    /// The refusals of forms the provider cannot describe.
    fn describe(
        &self,
        _ir: &ContractIr,
        _options: &Self::Options,
    ) -> Result<DescriptorSet, TargetFailure> {
        Ok(DescriptorSet::default())
    }
}

/// What the registry holds and the run planning calls: the erased `Target` of `define-target.ts`.
pub trait Generator: Sync {
    /// The static metadata.
    fn metadata(&self) -> &TargetMetadata;

    /// Checks the IR support, parses the options, checks the links and artefacts, then writes.
    ///
    /// # Errors
    ///
    /// The refusals of the first check that fails, or of the target.
    fn generate(&self, request: &GenerateRequest<'_>) -> Result<Generated, TargetFailure>;

    /// Checks the IR support and describes what a provider writes for `ir` under `options`
    /// (`{}` when the entry has none); empty for a target that provides nothing.
    ///
    /// # Errors
    ///
    /// The refusals of the IR support check, the options or the provider.
    fn describe(
        &self,
        ir: &ContractIr,
        options: &JsonValue,
    ) -> Result<DescriptorSet, TargetFailure>;
}

impl fmt::Debug for dyn Generator + '_ {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("Generator")
            .field(&self.metadata().id.as_str())
            .finish()
    }
}

impl<Definition: TargetDefinition> Generator for Definition {
    fn metadata(&self) -> &TargetMetadata {
        TargetDefinition::metadata(self)
    }

    fn generate(&self, request: &GenerateRequest<'_>) -> Result<Generated, TargetFailure> {
        let metadata = TargetDefinition::metadata(self);
        let ir_refusals = refuse_unsupported_ir(request.ir, metadata);

        if !ir_refusals.is_empty() {
            return Err(Refused(ir_refusals).into());
        }

        let options = self.parse_options(request.options)?;
        let declared_artefacts = refuse_undeclared_artefacts(request.artefacts, metadata.artefacts);

        let mut refusals = refuse_unmet_links(request.needs, request.links);

        refusals.extend(declared_artefacts);

        if !refusals.is_empty() {
            return Err(Refused(refusals).into());
        }

        let input = GenerateInput {
            ir: request.ir,
            options,
            needs: request.needs,
            links: request.links,
            artefacts: request.artefacts,
            allow_untested: request.allow_untested,
            framework_docs: request.framework_docs.unwrap_or_default(),
            framework_routes: request
                .framework_routes
                .unwrap_or(&DEFAULT_FRAMEWORK_ROUTES),
            hook_check: request.hook_check.unwrap_or_default(),
            mount: request.mount.unwrap_or(NO_MOUNT),
            import_specifiers: request
                .import_specifiers
                .or(metadata.import_specifiers)
                .unwrap_or_default(),
            native_docs_document: request.native_docs_document,
            installed_runtimes: request.installed_runtimes,
            output_namespace: request.output_namespace,
            output_path_below_module: request.output_path_below_module,
        };

        TargetDefinition::generate(self, &input)
    }

    fn describe(
        &self,
        ir: &ContractIr,
        options: &JsonValue,
    ) -> Result<DescriptorSet, TargetFailure> {
        let metadata = TargetDefinition::metadata(self);
        let ir_refusals = refuse_unsupported_ir(ir, metadata);

        if !ir_refusals.is_empty() {
            return Err(Refused(ir_refusals).into());
        }

        // A target that provides nothing has no `describe` in the TypeScript: its options are
        // not parsed.
        if metadata.provides.kinds().is_empty() {
            return Ok(DescriptorSet::default());
        }

        let options = self.parse_options(Some(options))?;

        TargetDefinition::describe(self, ir, &options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NoOptions, TargetId, TargetRole, parse_options, refusal_code};

    /// A target that writes what its input holds, one line per member.
    struct InputRecorder {
        metadata: TargetMetadata,
    }

    impl TargetDefinition for InputRecorder {
        type Options = NoOptions;

        fn metadata(&self) -> &TargetMetadata {
            &self.metadata
        }

        fn parse_options(&self, raw: Option<&JsonValue>) -> Result<NoOptions, TargetFailure> {
            Ok(parse_options::<NoOptions>(raw)?)
        }

        fn generate(
            &self,
            input: &GenerateInput<'_, NoOptions>,
        ) -> Result<Generated, TargetFailure> {
            let recorded = [
                format!("mount {:?}", input.mount),
                format!("hook check {}", input.hook_check.as_str()),
                format!("import specifiers {}", input.import_specifiers.as_str()),
                format!(
                    "default routes {}",
                    std::ptr::eq(input.framework_routes, &raw const DEFAULT_FRAMEWORK_ROUTES)
                ),
                format!("native docs {}", input.native_docs_document.is_some()),
                format!("output namespace {:?}", input.output_namespace),
            ];

            let entry_asks = [
                format!("allow untested {:?}", input.allow_untested),
                format!("framework docs {}", input.framework_docs.as_str()),
            ];

            Ok(Generated {
                files: vec![
                    GeneratedFile {
                        path: "input.txt".to_owned(),
                        contents: recorded.join("\n"),
                    },
                    GeneratedFile {
                        path: "entry.txt".to_owned(),
                        contents: entry_asks.join("\n"),
                    },
                ],
                warnings: Vec::new(),
            })
        }
    }

    static RECORDER: InputRecorder = InputRecorder {
        metadata: TargetMetadata {
            id: TargetId::new("recorder"),
            role: TargetRole::Server,
            ir_support: seampact_ir::IrSupport {
                kinds: &["httpOperation"],
                ..TargetMetadata::BASE.ir_support
            },
            ..TargetMetadata::BASE
        },
    };

    fn tasks_ir() -> ContractIr {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/expected/reference/ir/tasks.json"
        ))
        .unwrap();

        ContractIr::from_json_text(&text).unwrap()
    }

    fn recorded(request: &GenerateRequest<'_>) -> String {
        let generated = Generator::generate(&RECORDER, request).unwrap();

        generated.files[0].contents.clone()
    }

    #[test]
    fn an_absent_member_reads_as_its_default() {
        let ir = tasks_ir();
        let request = GenerateRequest::new(&ir)
            .with_options(None)
            .with_framework_routes(None)
            .with_hook_check(None)
            .with_mount(None)
            .with_import_specifiers(None)
            .with_native_docs_document(None);

        assert_eq!(
            recorded(&request),
            "mount \"\"\nhook check error\nimport specifiers js\ndefault routes true\nnative docs false\noutput namespace None"
        );
    }

    #[test]
    fn each_setter_sets_its_member() {
        let ir = tasks_ir();
        let no_options = JsonValue::object([]);
        let framework_routes = FrameworkRouteCheck::DEFAULT;
        let request = GenerateRequest::new(&ir)
            .with_options(Some(&no_options))
            .with_framework_routes(Some(&framework_routes))
            .with_hook_check(Some(HookBootCheck::Warn))
            .with_mount(Some("/v1"))
            .with_import_specifiers(Some(ImportSpecifierStyle::Extensionless))
            .with_output_namespace(Some("App\\Generated"));

        assert_eq!(request.options(), Some(&no_options));
        assert_eq!(
            recorded(&request),
            "mount \"/v1\"\nhook check warn\nimport specifiers extensionless\ndefault routes false\nnative docs false\noutput namespace Some(\"App\\\\Generated\")"
        );
    }

    #[test]
    fn the_entry_asks_default_to_none_untested_and_kept_docs() {
        let ir = tasks_ir();
        let generated = Generator::generate(&RECORDER, &GenerateRequest::new(&ir)).unwrap();

        assert_eq!(
            generated.files[1].contents,
            "allow untested []\nframework docs keep"
        );
    }

    #[test]
    fn the_entry_asks_reach_the_input() {
        let ir = tasks_ir();
        let allow_untested = ["django@6".to_owned()];
        let request = GenerateRequest::new(&ir)
            .with_allow_untested(&allow_untested)
            .with_framework_docs(Some(FrameworkDocs::Off));
        let generated = Generator::generate(&RECORDER, &request).unwrap();

        assert_eq!(
            generated.files[1].contents,
            "allow untested [\"django@6\"]\nframework docs off"
        );
    }

    #[test]
    fn parse_options_refuses_an_unknown_key_by_name() {
        let ir = tasks_ir();
        let options = JsonValue::object([("style", JsonValue::text("tabs"))]);
        let request = GenerateRequest::new(&ir).with_options(Some(&options));

        let refused = match Generator::generate(&RECORDER, &request) {
            Err(TargetFailure::Refused(refused)) => refused,
            other => panic!("expected a refusal, got {other:?}"),
        };

        assert_eq!(refused.0[0].code, refusal_code::OPTIONS_UNKNOWN);
        assert_eq!(refused.0[0].member.as_deref(), Some("/style"));
    }
}
