//! The planning every PHP, Python and Java server target shares, ported once from the PHP
//! family: the forms an entry keeps, the forms a target brings later, and the access kind of an
//! operation. A plan type here names no language.

mod access_kind;
mod kept_forms;
mod pending_form;

pub use access_kind::AccessKind;
pub use kept_forms::{
    KeptForms, KeptFormsRequest, KeptOperation, ResponseHeaderEntry, ResponseHeaderValue,
    StatusHeaders, plan_kept_forms,
};
pub use pending_form::{Delivery, FormArrival, FormRelease, PendingForm, refuse_pending_form};
