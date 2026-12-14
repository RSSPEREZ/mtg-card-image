# Segurança

## Como reportar

Abra um relato privado de vulnerabilidade pela aba **Security** do repositório
(Report a vulnerability) ou, se não estiver disponível, uma issue pedindo contato
reservado ao dono do repositório, sem detalhes técnicos. Não publique exploits.

## Escopo

- Código Rust deste repositório (CLI `mtg-card-image`) e suas dependências.
- Workflows de CI em `.github/workflows`.
- Fora do escopo: a API do Scryfall e as imagens de cartas, que pertencem a terceiros.

## O que o CI verifica

- Formatação, clippy com avisos como erro e testes.
- `cargo audit` e `cargo deny` (avisos, banimentos, licenças e fontes).
- `osv-scanner` sobre o `Cargo.lock`.
- Semgrep (`p/rust`, `p/secrets`) e CodeQL para Rust.
- `gitleaks` sobre todo o histórico.
- `actionlint` e `zizmor` nos workflows; todas as actions fixadas por SHA.
- Ferramentas instaladas no CI com versão exata (`cargo install --locked --version`, `pip install ==`) e binários baixados com SHA-256 conferido.
- Fuzzing semanal do parser; relatório do `cargo geiger` e SBOM CycloneDX como artefatos.

## Exceções

- RUSTSEC-2026-0192 (ttf-parser, via ab_glyph): unmaintained, sem vulnerabilidade conhecida; ttf-parser só lê a fonte Inter embutida no binário (nunca fonte externa); reavaliar até 2027-06-14 ou migrar para skrifa. Ignorada em `cargo audit`, `cargo deny` e `osv-scanner` (`osv-scanner.toml`).
