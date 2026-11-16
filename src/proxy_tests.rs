//! Tests for `X402UptoPermit2Proxy` against a real Permit2 and a test CEP-18.
use crate::errors::Error;
use crate::events::Settled;
use crate::proxy::{
    X402UptoPermit2Proxy, X402UptoPermit2ProxyHostRef, X402UptoPermit2ProxyInitArgs,
};
use crate::{Witness, WITNESS_TYPE_STRING};
use casper_eip_712::Eip712Struct;
use odra::casper_types::{bytesrepr::Bytes, PublicKey, U256};
use odra::contract_def::{EntrypointType, HasEntrypoints};
use odra::host::{Deployer, HostEnv};
use odra::prelude::*;
use odra_modules::cep18::errors::Error as Cep18Error;
use odra_modules::security::errors::Error as PauseError;
use permit2::eip712::{domain_separator, hash_witness_typed_data, TokenPermissions};
use permit2::errors::Error as Permit2Error;
use permit2::events::PermittedWitnessTransfer;
use permit2::permit2::{Permit2, Permit2HostRef, Permit2InitArgs};
use permit2::testing::token::{TestToken, TestTokenHostRef, TestTokenInitArgs};

const CHAIN_NAME: &str = "casper:casper-test";
const INITIAL_BALANCE: u64 = 1_000_000;
/// CEP-96 metadata the fixture installs the proxy with.
const CONTRACT_NAME: &str = "X402UptoPermit2Proxy";
const CONTRACT_DESCRIPTION: &str = "Settles x402 upto payments through Permit2";
const CONTRACT_ICON_URI: &str = "https://example.com/x402.svg";
const CONTRACT_PROJECT_URI: &str = "https://example.com/x402";

/// Proxy install arguments with only a CEP-96 name.
fn named_proxy_args(permit2: Address, name: &str) -> X402UptoPermit2ProxyInitArgs {
    X402UptoPermit2ProxyInitArgs {
        permit2,
        contract_name: Some(name.to_string()),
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
    /// Payer and signer. Has approved Permit2 for `U256::MAX`.
    owner: Address,
    /// Settles payments.
    facilitator: Address,
    /// Receives payments.
    recipient: Address,
}

fn setup() -> Fixture {
    let env = odra_test::env();
    let owner = env.get_account(0);
    let facilitator = env.get_account(1);
    let recipient = env.get_account(2);

    let permit2 = Permit2::deploy(
        &env,
        Permit2InitArgs {
            chain_name: CHAIN_NAME.to_string(),
            contract_name: None,
            contract_description: None,
            contract_icon_uri: None,
            contract_project_uri: None,
        },
    );
    let mut token = TestToken::deploy(
        &env,
        TestTokenInitArgs {
            symbol: "TST".to_string(),
            name: "Test Token".to_string(),
            decimals: 9,
        },
    );
    token.mint(&owner, &U256::from(INITIAL_BALANCE));
    env.set_caller(owner);
    token.approve(&permit2.address(), &U256::MAX);
    let proxy = X402UptoPermit2Proxy::deploy(
        &env,
        X402UptoPermit2ProxyInitArgs {
            permit2: permit2.address(),
            contract_name: Some(CONTRACT_NAME.to_string()),
            contract_description: Some(CONTRACT_DESCRIPTION.to_string()),
            contract_icon_uri: Some(CONTRACT_ICON_URI.to_string()),
            contract_project_uri: Some(CONTRACT_PROJECT_URI.to_string()),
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
fn proxy_stores_permit2() {
    let f = setup();
    assert_eq!(f.proxy.permit2(), f.permit2.address());
}

#[test]
fn init_stores_cep96_metadata() {
    let f = setup();
    assert_eq!(f.proxy.contract_name(), Some(CONTRACT_NAME.to_string()));
    assert_eq!(
        f.proxy.contract_description(),
        Some(CONTRACT_DESCRIPTION.to_string())
    );
    assert_eq!(
        f.proxy.contract_icon_uri(),
        Some(CONTRACT_ICON_URI.to_string())
    );
    assert_eq!(
        f.proxy.contract_project_uri(),
        Some(CONTRACT_PROJECT_URI.to_string())
    );
}

#[test]
fn cep96_metadata_is_optional() {
    let f = setup();
    let proxy =
        X402UptoPermit2Proxy::deploy(&f.env, named_proxy_args(f.permit2.address(), CONTRACT_NAME));
    assert_eq!(proxy.contract_name(), Some(CONTRACT_NAME.to_string()));
    assert_eq!(proxy.contract_description(), None);
    assert_eq!(proxy.contract_icon_uri(), None);
    assert_eq!(proxy.contract_project_uri(), None);
}

#[test]
fn cep96_metadata_is_per_deployment() {
    let f = setup();
    let other =
        X402UptoPermit2Proxy::deploy(&f.env, named_proxy_args(f.permit2.address(), "Other"));
    assert_eq!(other.contract_name(), Some("Other".to_string()));
    assert_eq!(f.proxy.contract_name(), Some(CONTRACT_NAME.to_string()));
}

/// Nothing can change the metadata (or the Permit2 address) after install:
/// `settle` is the only mutable entry point besides the constructor.
#[test]
fn settle_is_the_only_mutable_entry_point() {
    let mutable: Vec<String> = X402UptoPermit2Proxy::entrypoints()
        .into_iter()
        .filter(|e| e.is_mutable && !matches!(e.ty, EntrypointType::Constructor))
        .map(|e| e.name)
        .collect();
    assert_eq!(mutable, vec!["settle".to_string()]);
}

/// Signed maximum used by most tests.
const AMOUNT: u64 = 5_000;

/// Every `settle` argument except `settlement_amount`.
#[derive(Clone)]
struct SignedUpto {
    token: Address,
    amount: U256,
    nonce: U256,
    deadline: u64,
    owner: Address,
    public_key: PublicKey,
    signature: Bytes,
    to: Address,
    facilitator: Address,
    valid_after: u64,
}

impl SignedUpto {
    fn witness(&self) -> [u8; 32] {
        Witness {
            to: self.to,
            facilitator: self.facilitator,
            valid_after: self.valid_after,
        }
        .hash_struct()
    }
}

impl Fixture {
    fn now(&self) -> u64 {
        self.env.block_time_secs()
    }

    /// The owner signs an `upto` payment of at most `amount` for the proxy.
    fn sign_upto(
        &self,
        amount: U256,
        nonce: U256,
        deadline: u64,
        to: Address,
        facilitator: Address,
        valid_after: u64,
    ) -> SignedUpto {
        let token = self.token.address();
        let message = Witness {
            to,
            facilitator,
            valid_after,
        }
        .message(
            TokenPermissions { token, amount },
            self.proxy.address(),
            nonce,
            deadline,
        );
        let domain = domain_separator(CHAIN_NAME.to_string(), self.permit2.address());
        let digest = hash_witness_typed_data(&domain, &message);
        SignedUpto {
            token,
            amount,
            nonce,
            deadline,
            owner: self.owner,
            public_key: self.env.public_key(&self.owner),
            signature: self
                .env
                .sign_message(&Bytes::from(digest.to_vec()), &self.owner),
            to,
            facilitator,
            valid_after,
        }
    }

    /// The default payment: 5,000 to the recipient, nonce 0, settled by the
    /// facilitator, valid from 60 s ago for 10 minutes.
    fn sign_default(&self) -> SignedUpto {
        self.sign_upto(
            U256::from(AMOUNT),
            U256::zero(),
            self.now() + 600,
            self.recipient,
            self.facilitator,
            self.now() - 60,
        )
    }

    fn settle(
        &mut self,
        caller: Address,
        p: &SignedUpto,
        settlement_amount: U256,
    ) -> OdraResult<()> {
        self.env.set_caller(caller);
        self.proxy.try_settle(
            p.token,
            p.amount,
            p.nonce,
            p.deadline,
            p.owner,
            p.public_key.clone(),
            p.signature.clone(),
            settlement_amount,
            p.to,
            p.facilitator,
            p.valid_after,
        )
    }
}

#[test]
fn partial_settlement_moves_tokens_and_emits_events() {
    let mut f = setup();
    let p = f.sign_default();

    f.settle(f.facilitator, &p, U256::from(1_858u64)).unwrap();

    assert_eq!(f.token.balance_of(&f.recipient), U256::from(1_858u64));
    assert!(f.permit2.is_nonce_used(f.owner, U256::zero()));
    let witness = p.witness();
    assert!(f.env.emitted_event(
        &f.proxy,
        Settled {
            owner: f.owner,
            facilitator: f.facilitator,
            token: f.token.address(),
            to: f.recipient,
            amount: U256::from(1_858u64),
            nonce: U256::zero(),
            valid_after: p.valid_after,
            witness,
        }
    ));
    assert!(f.env.emitted_event(
        &f.permit2,
        PermittedWitnessTransfer {
            owner: f.owner,
            spender: f.proxy.address(),
            token: f.token.address(),
            to: f.recipient,
            amount: U256::from(1_858u64),
            nonce: U256::zero(),
            witness,
        }
    ));
}

#[test]
fn full_settlement_is_allowed() {
    let mut f = setup();
    let p = f.sign_default();

    f.settle(f.facilitator, &p, U256::from(AMOUNT)).unwrap();

    assert_eq!(f.token.balance_of(&f.recipient), U256::from(AMOUNT));
}

#[test]
fn zero_settlement_reverts() {
    let mut f = setup();
    let p = f.sign_default();

    let result = f.settle(f.facilitator, &p, U256::zero());

    assert_eq!(result, Err(Error::InvalidAmount.into()));
}

#[test]
fn settlement_above_signed_amount_reverts() {
    let mut f = setup();
    let p = f.sign_default();

    let result = f.settle(f.facilitator, &p, U256::from(AMOUNT + 1));

    assert_eq!(result, Err(Error::AmountExceedsPermitted.into()));
}

#[test]
fn only_the_facilitator_can_settle() {
    let mut f = setup();
    let p = f.sign_default();

    for caller in [f.owner, f.recipient] {
        let result = f.settle(caller, &p, U256::from(AMOUNT));
        assert_eq!(result, Err(Error::UnauthorizedFacilitator.into()));
    }
}

#[test]
fn settlement_before_valid_after_reverts() {
    let mut f = setup();
    let p = f.sign_upto(
        U256::from(AMOUNT),
        U256::zero(),
        f.now() + 600,
        f.recipient,
        f.facilitator,
        f.now() + 10,
    );

    let result = f.settle(f.facilitator, &p, U256::from(AMOUNT));

    assert_eq!(result, Err(Error::PaymentTooEarly.into()));
}

#[test]
fn settlement_at_valid_after_is_allowed() {
    let mut f = setup();
    let p = f.sign_upto(
        U256::from(AMOUNT),
        U256::zero(),
        f.now() + 600,
        f.recipient,
        f.facilitator,
        f.now(),
    );

    f.settle(f.facilitator, &p, U256::from(AMOUNT)).unwrap();

    assert_eq!(f.token.balance_of(&f.recipient), U256::from(AMOUNT));
}

#[test]
fn tampered_to_fails_signature() {
    let mut f = setup();
    let mut p = f.sign_default();
    p.to = f.env.get_account(3);

    let result = f.settle(f.facilitator, &p, U256::from(AMOUNT));

    assert_eq!(result, Err(Permit2Error::InvalidSignature.into()));
}

#[test]
fn tampered_valid_after_fails_signature() {
    let mut f = setup();
    let mut p = f.sign_default();
    p.valid_after -= 1;

    let result = f.settle(f.facilitator, &p, U256::from(AMOUNT));

    assert_eq!(result, Err(Permit2Error::InvalidSignature.into()));
}

#[test]
fn substituted_facilitator_fails_signature() {
    let mut f = setup();
    let mut p = f.sign_default();
    let other = f.env.get_account(3);
    p.facilitator = other;

    let result = f.settle(other, &p, U256::from(AMOUNT));

    assert_eq!(result, Err(Permit2Error::InvalidSignature.into()));
}

#[test]
fn signature_cannot_be_replayed() {
    let mut f = setup();
    let p = f.sign_default();
    f.settle(f.facilitator, &p, U256::from(1u64)).unwrap();

    let result = f.settle(f.facilitator, &p, U256::from(1u64));

    assert_eq!(result, Err(Permit2Error::NonceAlreadyUsed.into()));
}

#[test]
fn expired_deadline_reverts() {
    let mut f = setup();
    let p = f.sign_default();
    f.env.advance_block_time(601 * 1_000);

    let result = f.settle(f.facilitator, &p, U256::from(AMOUNT));

    assert_eq!(result, Err(Permit2Error::SignatureExpired.into()));
}

#[test]
fn proxy_signature_fails_directly_on_permit2() {
    let mut f = setup();
    let p = f.sign_default();

    f.env.set_caller(f.facilitator);
    let result = f.permit2.try_permit_witness_transfer_from(
        p.token,
        p.amount,
        p.nonce,
        p.deadline,
        p.owner,
        p.public_key.clone(),
        p.signature.clone(),
        p.to,
        U256::from(AMOUNT),
        p.witness(),
        WITNESS_TYPE_STRING.to_string(),
    );

    assert_eq!(result, Err(Permit2Error::InvalidSignature.into()));
}

#[test]
fn token_failure_reverts_whole_settlement() {
    let mut f = setup();
    f.env.set_caller(f.owner);
    f.token.approve(&f.permit2.address(), &U256::zero());
    let p = f.sign_default();
    let events = f.env.events_count(&f.proxy);

    let result = f.settle(f.facilitator, &p, U256::from(AMOUNT));

    assert_eq!(result, Err(Cep18Error::InsufficientAllowance.into()));
    assert!(!f.permit2.is_nonce_used(f.owner, U256::zero()));
    assert_eq!(f.env.events_count(&f.proxy), events);
}

/// The proxy has no pause of its own: pausing Permit2 is its emergency stop.
/// A paused settlement leaves the payment intact, so it settles after unpause.
#[test]
fn paused_permit2_blocks_settlement_until_unpaused() {
    let mut f = setup();
    let p = f.sign_default();
    let admin = f.permit2.get_admin();
    f.env.set_caller(admin);
    f.permit2.pause();
    let events = f.env.events_count(&f.proxy);

    let result = f.settle(f.facilitator, &p, U256::from(AMOUNT));

    assert_eq!(result, Err(PauseError::UnpausedRequired.into()));
    assert!(!f.permit2.is_nonce_used(f.owner, U256::zero()));
    assert_eq!(f.token.balance_of(&f.recipient), U256::zero());
    assert_eq!(f.env.events_count(&f.proxy), events);

    f.env.set_caller(admin);
    f.permit2.unpause();
    f.settle(f.facilitator, &p, U256::from(AMOUNT)).unwrap();

    assert_eq!(f.token.balance_of(&f.recipient), U256::from(AMOUNT));
}

/// Error codes are part of the public interface: clients match on them.
#[test]
fn error_codes_are_stable() {
    assert_eq!(Error::InvalidAmount as u16, 40_230);
    assert_eq!(Error::AmountExceedsPermitted as u16, 40_231);
    assert_eq!(Error::UnauthorizedFacilitator as u16, 40_232);
    assert_eq!(Error::PaymentTooEarly as u16, 40_233);
}
