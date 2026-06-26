import? "Justfile.local"

fmt:
    cargo fmt --all

test:
    cargo test --workspace

run:
    cargo run -p xyan-cli

install-local:
    cargo install --path crates/cli
