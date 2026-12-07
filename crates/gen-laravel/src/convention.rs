//! What Laravel decides, as plain data: the route plan, the rule plan, the class roles, the
//! options and the releases. Nothing here imports the code-model tree or printer.

mod class_roles;
mod options;
mod releases;
mod route_plan;
mod rule_plan;

pub(crate) use class_roles::{ClassRole, PLACEMENT_NAMESPACE_SEGMENT};
pub(crate) use options::{LaravelOptions, OPTIONS_ROUTES_INVALID, ROUTES_KEY, RoutesForm};
pub(crate) use releases::LARAVEL_RELEASES;
pub(crate) use route_plan::{
    PUBLIC_ORIGIN_SETTING, RouteAction, RouteDefault, RouteEntry, RoutePlan, SettingValue,
    config_env_prefix, plan_route, route_defaults,
};
pub(crate) use rule_plan::{
    BlankStrings, FormatKind, GeneratedRule, JsonType, Nullability, NumberBound, Position,
    Presence, RulePlan, RuleSpec, plan_operation_rules,
};
