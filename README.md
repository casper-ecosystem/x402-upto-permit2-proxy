# X402UptoPermit2Proxy for Casper

Odra implementation of the Casper pieces of the x402 `upto` scheme (`docs/scheme_upto_casper.md`): the `Witness` the payer signs together with a Permit2 `PermitWitnessTransferFrom`, and `X402UptoPermit2Proxy`, the Permit2 spender that settles it.

Permit2 lives in its own repository, [casper-ecosystem/permit2](https://github.com/casper-ecosystem/permit2). This repository depends on its `permit2` and `permit2-cli` crates by git, at the revision pinned in `Cargo.lock`; run `cargo update -p permit2 -p permit2-cli` to move to its latest `master`.

## Payment flow

The client authorizes up to `amount` once, the server settles only what the request actually used (`settlement_amount`), and only the facilitator named in the witness can submit it.

```mermaid
sequenceDiagram
    autonumber
    actor Client as Client (payer)
    participant Server as Resource server
    participant Facilitator
    participant Proxy as X402UptoPermit2Proxy
    participant Permit2
    participant Token as CEP-18 token

    Note over Client,Token: One-time setup
    Client->>Token: approve(Permit2, U256::MAX)

    Note over Client,Server: Request and authorize
    Client->>Server: GET /resource
    Server-->>Client: 402 Payment Required<br/>(scheme upto, token, max amount, pay to, facilitator)
    Client->>Client: Sign PermitWitnessTransferFrom<br/>spender = proxy, permitted = (token, amount),<br/>nonce, deadline, witness = (to, facilitator, valid_after)
    Client->>Server: GET /resource + signed payment payload

    Server->>Facilitator: verify(payload, requirements)
    Facilitator-->>Server: valid
    Server->>Server: Serve the request and measure usage<br/>settlement_amount ≤ amount

    Note over Server,Token: Settle the amount used
    Server->>Facilitator: settle(payload, settlement_amount)
    Facilitator->>Proxy: settle(token, amount, nonce, deadline, owner,<br/>public_key, signature, settlement_amount, to,<br/>facilitator, valid_after)
    Proxy->>Proxy: settlement_amount > 0 and ≤ amount,<br/>caller == facilitator, now ≥ valid_after<br/>(40230–40233)
    Proxy->>Permit2: permit_witness_transfer_from(token, amount, nonce, deadline,<br/>owner, public_key, signature, to, settlement_amount,<br/>witness hash, witness type string)
    Permit2->>Permit2: Not paused, deadline not passed, nonce unused (marks it used),<br/>signature by owner over digest with spender = proxy (40500–40508, 21001)
    Permit2->>Permit2: emit PermittedWitnessTransfer
    Permit2->>Token: transfer_from(owner, to, settlement_amount)
    Token-->>Permit2: ok
    Permit2-->>Proxy: ok
    Proxy->>Proxy: emit Settled
    Proxy-->>Facilitator: deploy succeeds
    Facilitator-->>Server: settled (deploy hash)
    Server-->>Client: 200 OK + resource + settlement receipt
```

Any revert in steps 11–18 rolls back the whole deploy, so the nonce stays unused and the client is not charged. The client's signature binds the proxy as spender and the witness binds `to`, `facilitator` and `valid_after`, so neither the server nor another facilitator can redirect funds or settle more than `amount`.

## Entry points

| Entry point | Caller |
| --- | --- |
| `init(permit2, contract_name, contract_description, contract_icon_uri, contract_project_uri)` | Deployer |
| `permit2()` | Anyone |
| `contract_name()`, `contract_description()`, `contract_icon_uri()`, `contract_project_uri()` (CEP-96) | Anyone |
| `settle(token, amount, nonce, deadline, owner, public_key, signature, settlement_amount, to, facilitator, valid_after)` | Facilitator |

`settle` reverts, in order, with 40230 `InvalidAmount` if `settlement_amount` is 0, 40231 `AmountExceedsPermitted` if it exceeds the signed `amount`, 40232 `UnauthorizedFacilitator` unless the caller is `facilitator`, and 40233 `PaymentTooEarly` before `valid_after`. It then calls Permit2's `permit_witness_transfer_from` with the witness `(to, facilitator, valid_after)` and `to` as the recipient, so Permit2's errors (40500–40508) pass through, and emits `Settled { owner, facilitator, token, to, amount, nonce, valid_after, witness }` with the same `witness` as Permit2's `PermittedWitnessTransfer`. The proxy has no admin and cannot be upgraded. Its emergency stop is Permit2's: while the Permit2 admin has it paused, `settle` reverts with 21001 `UnpausedRequired` before the nonce is used, so the signed payment can still settle after `unpause`.

Metadata (CEP-96): `init` takes an optional `contract_name`, `contract_description`, `contract_icon_uri` and `contract_project_uri`, stored in the CEP-96 named keys of the same names. There are no setters, so they cannot change after install.

## Signing

The payer signs Permit2's `PermitWitnessTransferFrom` with the proxy as `spender`, under Permit2's EIP-712 domain `{ name: "Permit2", version: "1", chain_name, contract_package_hash }` (see the Permit2 README for the Casper address encoding and signature format):

```
PermitWitnessTransferFrom(TokenPermissions permitted,address spender,uint256 nonce,uint256 deadline,Witness witness)TokenPermissions(address token,uint256 amount)Witness(address to,address facilitator,uint256 validAfter)
```

## Develop

Requires `nightly-2026-01-01` (pinned in `rust-toolchain`) with the `wasm32-unknown-unknown` target, `cargo-odra`, `wasm-strip` and `wasm-opt`.

```bash
cargo +nightly-2026-01-01 install cargo-odra --locked --force --ignore-rust-version
```

```bash
just test          # OdraVM
just test-casper   # real Casper execution engine
just build         # wasm/X402UptoPermit2Proxy.wasm, plus Permit2.wasm and TestToken.wasm for tests and the CLI
```

`TestToken` (from the Permit2 crate) is a test-only CEP-18 with unrestricted `mint`. Never deploy it to mainnet; the CLI deploys it only through the `DeployTestToken` scenario, for local and test networks.

## CLI

`x402-upto-cli` (built on `odra-cli` and `permit2-cli`) deploys the proxy and settles signed payments against a live network. Contract addresses are recorded in `resources/<network>-contracts.toml`.

Setup: build the Wasm (`just build`), then copy `.env.example` to `.env` and fill in the node, network and key paths. Account 0 (`ODRA_CASPER_LIVENET_SECRET_KEY_PATH`) is the deployer and token owner; account 2 (`ODRA_CASPER_LIVENET_KEY_2`) is the client that approves Permit2 and signs `UptoSettle`; account 3 (`ODRA_CASPER_LIVENET_KEY_3`) is the facilitator that settles it. Account 1 is unused but must be set, because Odra stops loading keys at the first missing one.

```bash
just cli deploy                                   # X402UptoPermit2Proxy bound to Permit2 (deploys Permit2 if the contracts file has none)
just cli scenario DeployTestToken                 # test networks only: TestToken + 1,000,000 TST to account 0
just cli scenario ApprovePermit2                  # account 2 approves Permit2 on the token (U256::MAX)
just cli scenario UptoSettle --amount 5000 --settlement_amount 1858 --to <account-hash-...>   # account 2 signs, account 3 settles
just cli contract X402UptoPermit2Proxy permit2
```

`deploy` uses the `Permit2` entry in the contracts file. To bind the proxy to a Permit2 deployed from the Permit2 repository, copy that `[[contracts]]` entry from its `resources/<network>-contracts.toml` into this repository's file first; otherwise `deploy` deploys a new Permit2 with chain name `casper:<ODRA_CASPER_LIVENET_CHAIN_NAME>` (or `PERMIT2_CHAIN_NAME`) and the CEP-96 metadata in the optional `PERMIT2_CONTRACT_*` variables (see `.env.example`). The deployer becomes the Permit2 admin, who can pause it. It stops if the contracts file holds a proxy bound to another Permit2.

The proxy's CEP-96 metadata comes from `X402_PROXY_CONTRACT_NAME`, `X402_PROXY_CONTRACT_DESCRIPTION`, `X402_PROXY_CONTRACT_ICON_URI` and `X402_PROXY_CONTRACT_PROJECT_URI`; name and description default to `X402UptoPermit2Proxy` and a short description, and the URIs stay unset unless given. They are fixed at deployment, and a proxy already in the contracts file is reused as is.

Scenarios default `--token` to the deployed `TestToken`; pass `--token <hash-...>` for any other CEP-18. `UptoSettle` picks a random unordered nonce unless `--nonce` is given, defaults `--settlement_amount` to `--amount`, `--valid_after` to now − 60 s, `--deadline` to now + 1 hour, and rejects a `--valid_after` later than `--deadline`. Run `just cli scenario <Name> --help` for every option.
