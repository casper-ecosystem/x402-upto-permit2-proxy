//! Proxy errors. Codes start at 40,230, and are clear of Permit2 (40,500–40,508) and
//! of every error in odra-modules.

use odra::prelude::*;

#[odra::odra_error]
pub enum Error {
    /// `settlement_amount` is zero.
    InvalidAmount = 40_230,
    /// `settlement_amount` exceeds the signed `amount`.
    AmountExceedsPermitted = 40_231,
    /// The caller is not the witness's `facilitator`.
    UnauthorizedFacilitator = 40_232,
    /// `now < valid_after` (seconds).
    PaymentTooEarly = 40_233,
}
