mod upto_settle;

pub use upto_settle::UptoSettle;

use odra::host::HostEnv;
use odra::prelude::Address;
use permit2_cli::scenarios::MOTES_PER_CSPR;

/// Gas for the x402 upto proxy's `settle`: twice the 3.56 CSPR measured on the
/// Casper backend (proxy plus Permit2 plus token transfer).
pub const SETTLE_GAS: u64 = 713 * MOTES_PER_CSPR / 100;

/// Account 3 (`ODRA_CASPER_LIVENET_KEY_3`) is the facilitator that settles payments.
pub fn facilitator(env: &HostEnv) -> Address {
    env.get_account(3)
}
