use odra::host::HostEnv;
use odra::prelude::Addressable;
use odra_cli::{deploy, DeployedContractsContainer, DeployerExt, OdraCli};
use permit2::permit2::Permit2;
use permit2::testing::token::TestToken;
use permit2_cli::deploy::load_or_deploy_permit2;
use permit2_cli::scenarios::{ApprovePermit2, DeployTestToken, DEPLOY_GAS};
use x402_upto::proxy::{X402UptoPermit2Proxy, X402UptoPermit2ProxyInitArgs};
use x402_upto_cli::{config, flows};

mod scenarios;

use scenarios::UptoSettle;

/// Deploys `X402UptoPermit2Proxy` bound to the Permit2 in the contracts file,
/// deploying Permit2 first if the file has none, with CEP-96 metadata from the
/// `X402_PROXY_CONTRACT_*` variables. Neither is upgradable.
pub struct DeployScript;

impl deploy::DeployScript for DeployScript {
    fn deploy(
        &self,
        env: &HostEnv,
        container: &mut DeployedContractsContainer,
    ) -> Result<(), deploy::Error> {
        let permit2 = load_or_deploy_permit2(env, container)?;
        let metadata = config::contract_metadata_from_env();

        let proxy = X402UptoPermit2Proxy::load_or_deploy(
            env,
            X402UptoPermit2ProxyInitArgs {
                permit2: permit2.address(),
                contract_name: metadata.name,
                contract_description: metadata.description,
                contract_icon_uri: metadata.icon_uri,
                contract_project_uri: metadata.project_uri,
            },
            container,
            DEPLOY_GAS,
        )?;
        flows::check_proxy_permit2(&proxy, permit2.address())
            .map_err(|message| deploy::Error::OdraError { message })?;
        odra_cli::log(format!(
            "✓ x402 upto proxy at {}",
            proxy.address().to_formatted_string()
        ));
        Ok(())
    }
}

pub fn main() {
    OdraCli::new()
        .about("x402 upto scheme on Casper: the X402UptoPermit2Proxy CLI.")
        .deploy(DeployScript)
        .contract::<X402UptoPermit2Proxy>()
        .contract::<Permit2>()
        .contract::<TestToken>()
        .scenario(DeployTestToken)
        .scenario(ApprovePermit2)
        .scenario(UptoSettle)
        .build()
        .run();
}
