//! Proxy events. `#[odra::event]` generates a constructor taking every field,
//! so `Settled`'s eight fields trip `clippy::too_many_arguments`.
#![allow(clippy::too_many_arguments)]

use odra::casper_types::U256;
use odra::prelude::*;

/// An x402 `upto` payment was settled. `witness` is the hash passed to Permit2,
/// equal to `PermittedWitnessTransfer.witness` in Permit2's event.
#[odra::event]
pub struct Settled {
    pub owner: Address,
    pub facilitator: Address,
    pub token: Address,
    pub to: Address,
    /// The settled amount, at most the signed maximum.
    pub amount: U256,
    pub nonce: U256,
    pub valid_after: u64,
    pub witness: [u8; 32],
}
