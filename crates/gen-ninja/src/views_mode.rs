//! The target option `views`: plain views, or `async def` views Django runs natively under ASGI.

use seampact_plan::target_options::EnumeratedOption;

/// The key of the option.
pub(crate) const VIEWS_KEY: &str = "views";

/// The `views` option is not one of the modes.
pub(crate) const OPTIONS_VIEWS_INVALID: &str = "options.views.invalid";

/// How the views of the placement run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ViewsMode {
    /// Plain views (the default).
    #[default]
    Sync,
    /// `async def` views.
    Async,
}

impl ViewsMode {
    /// The member of the runtime enum the placement names.
    pub(crate) const fn runtime_member(self) -> &'static str {
        match self {
            Self::Sync => "SYNC",
            Self::Async => "ASYNC",
        }
    }
}

/// The `views` option and its words.
pub(crate) const VIEWS_OPTION: EnumeratedOption<ViewsMode> = EnumeratedOption::new(
    VIEWS_KEY,
    &[("sync", ViewsMode::Sync), ("async", ViewsMode::Async)],
    OPTIONS_VIEWS_INVALID,
)
.with_fix("Set 'views' to 'sync' (the default) or another listed value.")
.with_quoted_words();
