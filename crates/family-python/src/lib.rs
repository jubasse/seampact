//! The Python server library every Python target shares: the names of an api's package and the
//! declarations it builds over the code model.

mod contract_module;
mod credentials_classes;
mod declaration_idioms;
mod name_claims;
mod python_names;

pub use contract_module::{ContractModuleInput, contract_module};
pub use credentials_classes::{CredentialsNames, credentials_class, identity_credentials};
pub use declaration_idioms::{frozen_dataclass, frozen_keyword_dataclass};
pub use name_claims::NameClaims;
pub use python_names::{ApiNames, api_names, member_identifier, part_attributes};
