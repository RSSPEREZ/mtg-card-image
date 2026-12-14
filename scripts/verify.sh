#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

FERRAMENTAS=/tmp/claude-1000/s/862062280575/scratchpad/tools/bin
[ -d "$FERRAMENTAS" ] && PATH="$FERRAMENTAS:$PATH"

cc_real=$(command -v cc || true)
if [ -z "$cc_real" ] || [[ "$(basename "$(readlink -f "$cc_real")")" == zig* ]]; then
  CC="$PWD/scripts/zig-cc-local"
  export CC
fi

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
