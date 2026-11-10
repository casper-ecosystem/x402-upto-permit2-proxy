default:
    just -l

build:
    cargo odra build

test:
    cargo odra test
    cargo test -p x402-upto-cli

test-casper:
    cargo odra test -b casper

lint:
    cargo fmt --all
    cargo clippy --workspace --all-targets -- -D warnings

cli *ARGS:
    cargo run -p x402-upto-cli --bin x402-upto-cli -- {{ARGS}}
