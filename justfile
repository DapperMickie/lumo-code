install:
  cargo install --path crates/lumo-cli --locked --bin lumo

check:
  cargo check --workspace --tests
