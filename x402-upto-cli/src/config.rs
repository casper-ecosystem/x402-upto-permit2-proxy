//! Deploy settings read from the environment.
use permit2_cli::config::ContractMetadata;

/// CEP-96 metadata variables. The proxy stores them at install; they cannot
/// change afterwards.
pub const CONTRACT_NAME_VAR: &str = "X402_PROXY_CONTRACT_NAME";
pub const CONTRACT_DESCRIPTION_VAR: &str = "X402_PROXY_CONTRACT_DESCRIPTION";
pub const CONTRACT_ICON_URI_VAR: &str = "X402_PROXY_CONTRACT_ICON_URI";
pub const CONTRACT_PROJECT_URI_VAR: &str = "X402_PROXY_CONTRACT_PROJECT_URI";

/// Used when [`CONTRACT_NAME_VAR`] is unset or empty.
pub const DEFAULT_CONTRACT_NAME: &str = "X402UptoPermit2Proxy";
/// Used when [`CONTRACT_DESCRIPTION_VAR`] is unset or empty.
pub const DEFAULT_CONTRACT_DESCRIPTION: &str = "Settles x402 upto payments through Permit2";

/// CEP-96 metadata for `X402UptoPermit2Proxy::init`. Name and description fall
/// back to the defaults; the URIs are left unset when not given. Empty values
/// count as unset.
pub fn resolve_contract_metadata(
    name: Option<String>,
    description: Option<String>,
    icon_uri: Option<String>,
    project_uri: Option<String>,
) -> ContractMetadata {
    let non_empty = |value: Option<String>| value.filter(|v| !v.is_empty());
    ContractMetadata {
        name: non_empty(name).or_else(|| Some(DEFAULT_CONTRACT_NAME.to_string())),
        description: non_empty(description)
            .or_else(|| Some(DEFAULT_CONTRACT_DESCRIPTION.to_string())),
        icon_uri: non_empty(icon_uri),
        project_uri: non_empty(project_uri),
    }
}

/// [`resolve_contract_metadata`] using the process environment.
pub fn contract_metadata_from_env() -> ContractMetadata {
    resolve_contract_metadata(
        std::env::var(CONTRACT_NAME_VAR).ok(),
        std::env::var(CONTRACT_DESCRIPTION_VAR).ok(),
        std::env::var(CONTRACT_ICON_URI_VAR).ok(),
        std::env::var(CONTRACT_PROJECT_URI_VAR).ok(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_defaults_name_and_description_only() {
        let metadata = resolve_contract_metadata(None, Some(String::new()), None, None);
        assert_eq!(
            metadata,
            ContractMetadata {
                name: Some(DEFAULT_CONTRACT_NAME.to_string()),
                description: Some(DEFAULT_CONTRACT_DESCRIPTION.to_string()),
                icon_uri: None,
                project_uri: None,
            }
        );
    }

    #[test]
    fn metadata_values_override_defaults() {
        let metadata = resolve_contract_metadata(
            Some("Name".to_string()),
            Some("Description".to_string()),
            Some("https://example.com/icon.svg".to_string()),
            Some(String::new()),
        );
        assert_eq!(
            metadata,
            ContractMetadata {
                name: Some("Name".to_string()),
                description: Some("Description".to_string()),
                icon_uri: Some("https://example.com/icon.svg".to_string()),
                project_uri: None,
            }
        );
    }
}
