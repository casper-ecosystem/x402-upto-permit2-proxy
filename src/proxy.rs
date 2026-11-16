//! `X402UptoPermit2Proxy`: the Permit2 spender for x402 `upto` payments. Casper
//! counterpart of the EVM `x402UptoPermit2Proxy`.
use crate::errors::Error;
use crate::events::Settled;
use crate::{Witness, WITNESS_TYPE_STRING};
use casper_eip_712::Eip712Struct;
use odra::casper_types::{bytesrepr::Bytes, PublicKey, U256};
use odra::prelude::*;
use odra::ContractRef;
use odra_modules::cep96::{Cep96, Cep96ContractMetadata};
use permit2::permit2::Permit2ContractRef;

/// Settles x402 `upto` payments through Permit2. Non-upgradable, no admin: the
/// Permit2 address and the CEP-96 metadata are set once at `init`.
#[odra::module(events = [Settled], errors = Error)]
pub struct X402UptoPermit2Proxy {
    permit2: Var<Address>,
    /// CEP-96 contract metadata, fixed at `init`.
    metadata: SubModule<Cep96>,
}

#[odra::module]
impl X402UptoPermit2Proxy {
    delegate! {
        to self.metadata {
            /// CEP-96: name, description, icon, and URI of the project.
            fn contract_name(&self) -> Option<String>;
            fn contract_description(&self) -> Option<String>;
            fn contract_icon_uri(&self) -> Option<String>;
            fn contract_project_uri(&self) -> Option<String>;
        }
    }

    /// Stores the Permit2 package address this proxy settles through and the
    /// CEP-96 metadata. Each metadata value is optional; none has a setter, so
    /// they cannot change after install.
    pub fn init(
        &mut self,
        permit2: Address,
        contract_name: Option<String>,
        contract_description: Option<String>,
        contract_icon_uri: Option<String>,
        contract_project_uri: Option<String>,
    ) {
        self.permit2.set(permit2);
        self.metadata.init(
            contract_name,
            contract_description,
            contract_icon_uri,
            contract_project_uri,
        );
    }

    /// The Permit2 package address set at `init`.
    pub fn permit2(&self) -> Address {
        self.permit2.get_or_revert_with(ExecutionError::KeyNotFound)
    }

    /// Settles `settlement_amount` (at most the signed `amount`) from `owner` to
    /// `to`. Only `facilitator` may call it, from `valid_after` (seconds) on.
    /// Permit2 checks the signature over the permit and the witness
    /// `(to, facilitator, valid_after)`, the deadline and the nonce.
    #[odra(non_reentrant)]
    #[allow(clippy::too_many_arguments)]
    pub fn settle(
        &mut self,
        token: Address,
        amount: U256,
        nonce: U256,
        deadline: u64,
        owner: Address,
        public_key: PublicKey,
        signature: Bytes,
        settlement_amount: U256,
        to: Address,
        facilitator: Address,
        valid_after: u64,
    ) {
        if settlement_amount.is_zero() {
            self.env().revert(Error::InvalidAmount);
        }
        if settlement_amount > amount {
            self.env().revert(Error::AmountExceedsPermitted);
        }
        if self.env().caller() != facilitator {
            self.env().revert(Error::UnauthorizedFacilitator);
        }
        if self.env().get_block_time_secs() < valid_after {
            self.env().revert(Error::PaymentTooEarly);
        }
        let witness = Witness {
            to,
            facilitator,
            valid_after,
        }
        .hash_struct();
        Permit2ContractRef::new(self.env(), self.permit2()).permit_witness_transfer_from(
            token,
            amount,
            nonce,
            deadline,
            owner,
            public_key,
            signature,
            to,
            settlement_amount,
            witness,
            WITNESS_TYPE_STRING.to_string(),
        );
        self.env().emit_event(Settled {
            owner,
            facilitator,
            token,
            to,
            amount: settlement_amount,
            nonce,
            valid_after,
            witness,
        });
    }
}
