#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

FERRAMENTAS="${MTG_TOOLS_DIR:-}"
[ -n "$FERRAMENTAS" ] && [ -d "$FERRAMENTAS" ] && PATH="$FERRAMENTAS:$PATH"

cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

for ferramenta in audit deny; do
  if command -v "cargo-$ferramenta" >/dev/null 2>&1; then
    if [ "$ferramenta" = audit ]; then
      cargo audit --deny warnings
    else
      cargo deny check
    fi
  else
    echo "pulado: cargo-$ferramenta ausente"
  fi
done

# E2E
cargo run -q -- --help
