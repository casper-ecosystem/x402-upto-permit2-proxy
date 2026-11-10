use super::{facilitator, SETTLE_GAS};
use odra::casper_types::U256;
use odra::host::HostEnv;
use odra::prelude::Address;
use odra::schema::casper_contract_schema::NamedCLType;
use odra_cli::{
    scenario::{Args, Error, Scenario, ScenarioMetadata},
    CommandArg, ContractProvider, DeployedContractsContainer,
};
use permit2::permit2::Permit2;
use permit2_cli::scenarios::{client, optional, random_nonce, token, token_arg};
use x402_upto::proxy::X402UptoPermit2Proxy;
use x402_upto_cli::flows::{self, UptoSettleRequest};

/// Default signature lifetime.
const DEFAULT_DEADLINE_SECS: u64 = 3_600;
/// Default `valid_after` lag behind now, to absorb clock skew.
const DEFAULT_VALID_AFTER_LAG_SECS: u64 = 60;

pub struct UptoSettle;

impl ScenarioMetadata for UptoSettle {
    const NAME: &'static str = "UptoSettle";
    const DESCRIPTION: &'static str =
        "Client (account 2) signs an x402 upto payment for the proxy; facilitator (account 3) settles it";
}

impl Scenario for UptoSettle {
    fn args(&self) -> Vec<CommandArg> {
        vec![
            token_arg(),
            CommandArg::new("amount", "Signed maximum amount", NamedCLType::U256).required(),
            CommandArg::new(
                "settlement_amount",
                "Amount the facilitator settles (default: the signed maximum)",
                NamedCLType::U256,
            ),
            CommandArg::new("to", "Recipient of the payment", NamedCLType::Key).required(),
            CommandArg::new(
                "nonce",
                "Unordered nonce (default: random)",
                NamedCLType::U256,
            ),
            CommandArg::new(
                "deadline",
                "Signature deadline in Unix seconds (default: now + 1 hour)",
                NamedCLType::U64,
            ),
            CommandArg::new(
                "valid_after",
                "Earliest settlement time in Unix seconds (default: now - 60 s)",
                NamedCLType::U64,
            ),
        ]
    }

    fn run(
        &self,
        env: &HostEnv,
        container: &DeployedContractsContainer,
        args: Args,
    ) -> Result<(), Error> {
        let permit2 = container.contract_ref::<Permit2>(env)?;
        let mut proxy = container.contract_ref::<X402UptoPermit2Proxy>(env)?;
        let client = client(env);
        let now = env.block_time_secs();
        let amount = args.get_single::<U256>("amount")?;
        let request = UptoSettleRequest {
            token: token(&args, env, container)?,
            amount,
            nonce: match optional::<U256>(&args, "nonce")? {
                Some(nonce) => nonce,
                None => random_nonce()?,
            },
            deadline: optional::<u64>(&args, "deadline")?.unwrap_or(now + DEFAULT_DEADLINE_SECS),
            to: args.get_single::<Address>("to")?,
            valid_after: optional::<u64>(&args, "valid_after")?
                .unwrap_or(now.saturating_sub(DEFAULT_VALID_AFTER_LAG_SECS)),
            settlement_amount: optional::<U256>(&args, "settlement_amount")?.unwrap_or(amount),
        };
        flows::check_witness_window(request.valid_after, request.deadline)
            .map_err(|message| Error::OdraError { message })?;

        env.set_gas(SETTLE_GAS);
        let witness = flows::upto_settle(
            env,
            &mut proxy,
            &permit2,
            client,
            facilitator(env),
            &request,
        )?;

        odra_cli::log(format!(
            "✓ Settled {} of {} to {} (nonce {}, witness 0x{})",
            request.settlement_amount,
            request.token.to_formatted_string(),
            request.to.to_formatted_string(),
            request.nonce,
            witness
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        ));
        Ok(())
    }
}
