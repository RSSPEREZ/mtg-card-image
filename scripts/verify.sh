#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

FERRAMENTAS="${MTG_TOOLS_DIR:-}"
[ -n "$FERRAMENTAS" ] && [ -d "$FERRAMENTAS" ] && PATH="$FERRAMENTAS:$PATH"

cc_real=$(command -v cc || true)
if [ -z "$cc_real" ] || [[ "$(basename "$(readlink -f "$cc_real")")" == zig* ]]; then
  CC="$PWD/scripts/zig-cc-local"
  export CC
fi

cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features

for ferramenta in audit deny; do
  if command -v "cargo-$ferramenta" >/dev/null 2>&1; then
    if [ "$ferramenta" = audit ]; then
      cargo audit --deny warnings --ignore RUSTSEC-2026-0192
    else
      cargo deny check
    fi
  else
    echo "pulado: cargo-$ferramenta ausente"
  fi
done

# E2E
if [ "${MTG_VERIFY_OFFLINE:-}" = 1 ]; then
  echo "pulado: E2E com rede"
  exit 0
fi

tmp=$(mktemp -d)
echo "E2E: saída em $tmp"

cargo run -q --release -- exemplos/exemplo.txt --saida "$tmp" --sobrescrever
n=$(find "$tmp" -maxdepth 1 -name '*.jpg' | wc -l)
[ "$n" -eq 5 ] || { echo "E2E: esperava 5 imagens, saíram $n" >&2; exit 1; }

for f in "$tmp"/*.jpg; do
  python3 - "$f" <<'PY'
import struct, sys
d = open(sys.argv[1], "rb").read()
i = 2
while i + 4 <= len(d):
    marcador = d[i + 1]
    tam = struct.unpack(">H", d[i + 2:i + 4])[0]
    if marcador in (0xC0, 0xC1, 0xC2):
        h, w = struct.unpack(">HH", d[i + 5:i + 9])
        if (w, h) != (1600, 950):
            sys.exit(f"{sys.argv[1]}: {w}x{h}, esperado 1600x950")
        print(sys.argv[1], f"{w}x{h}")
        sys.exit(0)
    i += 2 + tam
sys.exit(f"{sys.argv[1]}: sem SOF")
PY
done

recusa=$(mktemp -d)
printf 'Lightning Bolt\n' > "$recusa/carta.txt"
set +e
cargo run -q --release -- "$recusa/carta.txt" --saida "$recusa/saida" >/dev/null 2>&1
codigo=$?
set -e
[ "$codigo" -eq 2 ] || { echo "E2E: lista sem tópico deveria sair com 2, saiu $codigo" >&2; exit 1; }
rm -rf "$recusa"
echo "E2E ok: imagens em $tmp"
