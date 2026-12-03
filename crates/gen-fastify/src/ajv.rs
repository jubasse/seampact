//! The Ajv validators the Fastify target writes itself when its entry gives no `validators` link:
//! the JSON Schema rendered from the shared validator plan, and the Standard Schema adapter that
//! names issues by contract rule.

mod json_schema;
mod own_validators;
mod support;

pub use own_validators::ajv_own_validators;
