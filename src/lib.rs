//! Casper pieces of the x402 `upto` scheme: the `Witness` the payer signs
//! together with a Permit2 `PermitWitnessTransferFrom`, and the
//! `X402UptoPermit2Proxy` contract that settles it through Permit2.
#![cfg_attr(not(test), no_std)]
#![cfg_attr(not(test), no_main)]
extern crate alloc;

pub mod errors;
pub mod events;
pub mod proxy;
#[cfg(test)]
mod proxy_tests;

use alloc::vec::Vec;
use casper_eip_712::{encode_uint64, Eip712Struct};
use odra::casper_types::U256;
use odra::prelude::*;
use permit2::eip712::{encode_address, PermitWitnessTransferFrom, TokenPermissions};

/// Type definition of [`Witness`].
pub const WITNESS_TYPE: &str = "Witness(address to,address facilitator,uint256 validAfter)";

/// Witness type string appended to
/// [`permit2::eip712::PERMIT_WITNESS_TRANSFER_FROM_TYPE_STUB`]: the witness field
/// declaration, then the referenced types in alphabetical order.
pub const WITNESS_TYPE_STRING: &str = "Witness witness)TokenPermissions(address token,uint256 amount)Witness(address to,address facilitator,uint256 validAfter)";

// keccak256(WITNESS_TYPE)
const WITNESS_TYPEHASH: [u8; 32] = [
    0xd4, 0x17, 0x1c, 0x44, 0x5a, 0x74, 0x21, 0x8b, 0x01, 0xd4, 0xfd, 0x8a, 0xf3, 0x4f, 0xf1, 0x10,
    0x65, 0x80, 0xea, 0x1e, 0x36, 0xff, 0x83, 0x7e, 0x64, 0x48, 0x4b, 0xfa, 0xa2, 0x25, 0x3b, 0x75,
];

/// The `upto` scheme's witness: who receives the funds, which facilitator may
/// settle, and the time after which the payment becomes valid.
pub struct Witness {
    pub to: Address,
    pub facilitator: Address,
    pub valid_after: u64,
}

impl Eip712Struct for Witness {
    fn type_string() -> &'static str {
        WITNESS_TYPE
    }

    fn type_hash() -> [u8; 32] {
        WITNESS_TYPEHASH
    }

    fn encode_data(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(96);
        data.extend_from_slice(&encode_address(self.to));
        data.extend_from_slice(&encode_address(self.facilitator));
        data.extend_from_slice(&encode_uint64(self.valid_after));
        data
    }
}

impl Witness {
    /// The `PermitWitnessTransferFrom` message the payer signs for this witness.
    pub fn message(
        &self,
        permitted: TokenPermissions,
        spender: Address,
        nonce: U256,
        deadline: u64,
    ) -> PermitWitnessTransferFrom {
        PermitWitnessTransferFrom {
            permitted,
            spender,
            nonce,
            deadline,
            witness: self.hash_struct(),
            witness_type_string: WITNESS_TYPE_STRING.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use casper_eip_712::keccak256;
    use odra::casper_types::{account::AccountHash, contracts::ContractPackageHash};
    use permit2::eip712::{
        domain_separator, hash_witness_typed_data, PERMIT_WITNESS_TRANSFER_FROM_TYPE_STUB,
    };

    fn account(byte: u8) -> Address {
        Address::Account(AccountHash::new([byte; 32]))
    }

    fn contract(byte: u8) -> Address {
        Address::Contract(ContractPackageHash::new([byte; 32]))
    }

    fn to_hex(bytes: [u8; 32]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn sample_witness() -> Witness {
        Witness {
            to: account(0x55),
            facilitator: account(0x66),
            valid_after: 900,
        }
    }

    fn sample_message() -> PermitWitnessTransferFrom {
        sample_witness().message(
            TokenPermissions {
                token: contract(0x11),
                amount: U256::from(500u64),
            },
            contract(0x44),
            U256::from(7u64),
            1000,
        )
    }

    #[test]
    fn witness_type_hash_matches_spec() {
        assert_eq!(
            to_hex(keccak256(WITNESS_TYPE.as_bytes())),
            "d4171c445a74218b01d4fd8af34ff1106580ea1e36ff837e64484bfaa2253b75"
        );
        assert_eq!(Witness::type_hash(), keccak256(WITNESS_TYPE.as_bytes()));
    }

    #[test]
    fn full_type_hash_matches_spec() {
        let full = format!("{PERMIT_WITNESS_TRANSFER_FROM_TYPE_STUB}{WITNESS_TYPE_STRING}");
        assert_eq!(
            to_hex(keccak256(full.as_bytes())),
            "51dff6974ad4388c499e7fcfe838d2bd767162553a144098ce20ea661d70c2ee"
        );
    }

    #[test]
    fn witness_hash_matches_golden_vector() {
        assert_eq!(
            to_hex(sample_witness().hash_struct()),
            "6790d321a629f19074b1be4cf6c0aff3766d2bf073182613d014f4bcbdf5f420"
        );
    }

    #[test]
    fn struct_hash_matches_golden_vector() {
        assert_eq!(
            to_hex(sample_message().hash_struct()),
            "f5cad14e4e8ceadccbdbdb21f495f8f9ae1701a8266cf71c72338fff424ed09c"
        );
    }

    #[test]
    fn digest_matches_golden_vector() {
        let domain = domain_separator("casper:casper-test".to_string(), contract(0x33));
        assert_eq!(
            to_hex(hash_witness_typed_data(&domain, &sample_message())),
            "b6bad959ddbf464b12434bacd0c2edc30c4282d2f352a14fb9b12ae803ff48bd"
        );
    }
}
