//! Proxy errors. Codes start at 39,000 so they do not collide with Permit2
//! (38,000+), CEP-18 (60,001–60,003), CEP-2612 (36,000+) or CEP-3009 (37,000+).

use odra::prelude::*;

#[odra::odra_error]
pub enum Error {
    /// `settlement_amount` is zero.
    InvalidAmount = 39_000,
    /// `settlement_amount` exceeds the signed `amount`.
    AmountExceedsPermitted = 39_001,
    /// The caller is not the witness's `facilitator`.
    UnauthorizedFacilitator = 39_002,
    /// `now < valid_after` (seconds).
    PaymentTooEarly = 39_003,
}
