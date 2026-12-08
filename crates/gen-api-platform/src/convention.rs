//! What API Platform decides, as plain data: the switches of every operation, the names a
//! resource and a processor take, the resource each endpoints interface becomes and the service
//! ids and tags of the bundle. Nothing here imports the code-model tree or printer.

mod operation_switches;
mod resource_names;
mod resource_plan;
mod services;

pub(crate) use operation_switches::{
    EXTRA_PROPERTIES, OPERATION_DEFAULT, OperationSwitch, SWITCHES, operation_class,
};
pub(crate) use resource_names::{processor_name, resource_group_name, resource_short_name};
pub(crate) use resource_plan::{ResourceOperation, plan_resource_operations};
pub(crate) use services::{
    HOOK_TAG_PREFIX, INPUT_RULES_TAG_SUFFIX, MAIN_PROCESSOR, OWN_ROUTE_CONTROLLERS,
    PLACEMENT_NAMESPACE_SEGMENT, PROCESSOR_TAG, REPLY_DECORATION_PRIORITY,
};
