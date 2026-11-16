//! Signed x402 `upto` flows: build the Permit2 witness digest for the proxy,
//! sign it with an account key held by the host env, and settle it.
use casper_eip_712::Eip712Struct;
use odra::casper_types::U256;
use odra::host::HostEnv;
use odra::prelude::*;
use permit2::eip712::{self, TokenPermissions};
use permit2::permit2::Permit2HostRef;
use permit2_cli::flows::{domain, sign};
use x402_upto::proxy::X402UptoPermit2ProxyHostRef;
use x402_upto::Witness;

/// An x402 `upto` payment to sign for the proxy, plus how much of it the
/// facilitator settles.
pub struct UptoSettleRequest {
    pub token: Address,
    pub amount: U256,
    pub nonce: U256,
    pub deadline: u64,
    pub to: Address,
    pub valid_after: u64,
    pub settlement_amount: U256,
}

/// `owner` signs `request` for `proxy` with `facilitator` in the witness, then
/// `facilitator` settles it. Returns the witness hash.
pub fn upto_settle(
    env: &HostEnv,
    proxy: &mut X402UptoPermit2ProxyHostRef,
    permit2: &Permit2HostRef,
    owner: Address,
    facilitator: Address,
    request: &UptoSettleRequest,
) -> OdraResult<[u8; 32]> {
    let witness = Witness {
        to: request.to,
        facilitator,
        valid_after: request.valid_after,
    };
    let message = witness.message(
        TokenPermissions {
            token: request.token,
            amount: request.amount,
        },
        proxy.address(),
        request.nonce,
        request.deadline,
    );
    let signature = sign(
        env,
        owner,
        eip712::hash_witness_typed_data(&domain(permit2), &message),
    );

    env.set_caller(facilitator);
    proxy.try_settle(
        request.token,
        request.amount,
        request.nonce,
        request.deadline,
        owner,
        env.public_key(&owner),
        signature,
        request.settlement_amount,
        request.to,
        facilitator,
        request.valid_after,
    )?;
    Ok(witness.hash_struct())
}

/// Errors unless `proxy` settles through `permit2`, so a contracts file holding
/// a proxy bound to an older Permit2 is not reused.
pub fn check_proxy_permit2(
    proxy: &X402UptoPermit2ProxyHostRef,
    permit2: Address,
) -> Result<(), String> {
    let bound = proxy.permit2();
    if bound == permit2 {
        Ok(())
    } else {
        Err(format!(
            "the x402 upto proxy at {} settles through Permit2 {}, not {}; remove it from the contracts file to redeploy",
            proxy.address().to_formatted_string(),
            bound.to_formatted_string(),
            permit2.to_formatted_string()
        ))
    }
}

/// The upto witness only makes sense when it opens before the signature
/// expires; otherwise no block time satisfies both.
pub fn check_witness_window(valid_after: u64, deadline: u64) -> Result<(), String> {
    if valid_after > deadline {
        return Err(format!(
            "--valid-after ({valid_after}) is after the deadline ({deadline}): the signature could never be used"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use odra::host::{Deployer, HostEnv};
    use permit2::permit2::{Permit2, Permit2InitArgs};
    use permit2::testing::token::{TestToken, TestTokenHostRef, TestTokenInitArgs};
    use x402_upto::proxy::{X402UptoPermit2Proxy, X402UptoPermit2ProxyInitArgs};

    const CHAIN_NAME: &str = "casper:casper-test";

    /// Permit2 install arguments without CEP-96 metadata.
    fn permit2_init_args() -> Permit2InitArgs {
        Permit2InitArgs {
            chain_name: CHAIN_NAME.to_string(),
            contract_name: None,
            contract_description: None,
            contract_icon_uri: None,
            contract_project_uri: None,
        }
    }

    struct Fixture {
        env: HostEnv,
        permit2: Permit2HostRef,
        token: TestTokenHostRef,
        proxy: X402UptoPermit2ProxyHostRef,
        owner: Address,
        facilitator: Address,
        recipient: Address,
    }

    fn setup() -> Fixture {
        let env = odra_test::env();
        let owner = env.get_account(0);
        let facilitator = env.get_account(1);
        let recipient = env.get_account(2);
        let permit2 = Permit2::deploy(&env, permit2_init_args());
        let mut token = TestToken::deploy(
            &env,
            TestTokenInitArgs {
                symbol: "TST".to_string(),
                name: "Test Token".to_string(),
                decimals: 9,
            },
        );
        token.mint(&owner, &U256::from(1_000u64));
        env.set_caller(owner);
        token.approve(&permit2.address(), &U256::MAX);
        let proxy = X402UptoPermit2Proxy::deploy(
            &env,
            X402UptoPermit2ProxyInitArgs {
                permit2: permit2.address(),
                contract_name: None,
                contract_description: None,
                contract_icon_uri: None,
                contract_project_uri: None,
            },
        );
        env.advance_block_time(1_000_000);
        Fixture {
            env,
            permit2,
            token,
            proxy,
            owner,
            facilitator,
            recipient,
        }
    }

    #[test]
    fn upto_settle_moves_settlement_amount() {
        let mut f = setup();
        let request = UptoSettleRequest {
            token: f.token.address(),
            amount: U256::from(100u64),
            nonce: U256::zero(),
            deadline: f.env.block_time_secs() + 60,
            to: f.recipient,
            valid_after: f.env.block_time_secs() - 60,
            settlement_amount: U256::from(60u64),
        };

        let witness = upto_settle(
            &f.env,
            &mut f.proxy,
            &f.permit2,
            f.owner,
            f.facilitator,
            &request,
        )
        .unwrap();

        assert_eq!(f.token.balance_of(&f.recipient), U256::from(60u64));
        assert!(f.permit2.is_nonce_used(f.owner, U256::zero()));
        let expected = Witness {
            to: f.recipient,
            facilitator: f.facilitator,
            valid_after: request.valid_after,
        }
        .hash_struct();
        assert_eq!(witness, expected);
    }

    #[test]
    fn proxy_check_rejects_other_permit2() {
        let f = setup();
        let other = Permit2::deploy(&f.env, permit2_init_args());

        assert_eq!(check_proxy_permit2(&f.proxy, f.permit2.address()), Ok(()));
        let message = check_proxy_permit2(&f.proxy, other.address()).unwrap_err();
        assert!(message.contains(&f.permit2.address().to_formatted_string()));
        assert!(message.contains(&other.address().to_formatted_string()));
    }

    #[test]
    fn rejects_valid_after_past_deadline() {
        assert!(check_witness_window(1001, 1000).is_err());
        assert_eq!(check_witness_window(1000, 1000), Ok(()));
    }
}
