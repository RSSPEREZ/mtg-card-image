# mtg-card-image

CLI que lê uma lista de cartas de Magic em `.txt` e gera uma imagem JPG (1600x950) por carta: tópico da carta, arte da carta, nome, tipo, custo, texto e P/T. Dados e imagens vêm da API do Scryfall.

## Download

Cada release (página Releases do repositório) traz quatro executáveis, sem instalador:

| Arquivo | O que é |
|---|---|
| `mtg-card-image-janela-vX.Y.Z-windows.exe` | Janela, Windows 10/11 |
| `mtg-card-image-janela-vX.Y.Z-linux` | Janela, Linux x86_64 |
| `mtg-card-image-vX.Y.Z-windows.exe` | Linha de comando, Windows |
| `mtg-card-image-vX.Y.Z-linux` | Linha de comando, Linux |

No Linux, dê permissão de execução (`chmod +x`). No Windows, o SmartScreen pode avisar que o programa não é assinado ("Mais informações" → "Executar assim mesmo"). Confira o arquivo com o `SHA256SUMS.txt` da release.

Para publicar uma versão: suba `version` no `Cargo.toml`, faça o merge e crie a tag `vX.Y.Z` no `main`. O workflow `release` compila no Ubuntu 22.04 e no Windows e cria a release.

## Formato do .txt

Uma linha terminada em `:` abre um tópico (`BASE:`, `FLEX SLOTS:`); as linhas seguintes são as cartas, uma por linha, e o tópico vira o título de cada imagem. Cartas antes do primeiro tópico entram em `BASE`, então um arquivo só com nomes de cartas funciona. Todo tópico precisa de ao menos uma carta. `Sideboard` (com ou sem `:`) é um tópico comum. Linhas em branco são ignoradas, assim como comentários: uma linha que começa com `#` ou `//`, e o trecho final depois de ` #` (espaço antes do `#`). Um `//` no meio da linha faz parte do nome (`Fire // Ice`, carta dupla). O prefixo `SB:` é ignorado: `SB: 2 Pyroblast` é uma carta. Edições diferentes da mesma carta (`Bolt (LEA) 161` e `Bolt (2ED) 1`) geram imagens separadas. Quantidade na frente (`4 Lightning Bolt`) é aceita nas cartas; uma linha que começa com quantidade e termina em `:` é carta, não tópico. Repetida no mesmo tópico vira uma imagem; a mesma carta em tópicos diferentes gera uma imagem por tópico. Edição e número seguem o parser de `src/lista.rs`.

```
BASE:
Lightning Bolt
Goblin Lackey

FLEX SLOTS:
Counterspell
Altar of Dementia
```

Limites: arquivo de até 256 KiB, 2000 linhas, 300 entradas (carta única por tópico).

## Uso

```
mtg-card-image <ARQUIVO.txt> [--saida DIR] [--sobrescrever] [--sem-cache]
```

- Saída padrão: `$XDG_DOWNLOAD_DIR/<nome do arquivo>` ou `$HOME/Downloads/<nome do arquivo>` (nome do .txt sem extensão, sanitizado). Com `--saida DIR`, as imagens vão direto em `DIR`.
- Arquivos: `NN_<tópico>_<carta>.jpg`, com nomes sanitizados (até 120 caracteres; a parte da carta é cortada) (JPEG, qualidade 90).
- Arquivo já existente é erro, a menos que use `--sobrescrever`; a checagem acontece antes de qualquer acesso à rede. Diretório ou arquivo de saída que seja link simbólico é recusado.
- stdout: só os caminhos gerados, um por linha. stderr: resumo por carta e total.

## Códigos de saída

| Código | Significado |
|---|---|
| 0 | tudo certo |
| 1 | alguma carta não foi encontrada (as demais foram geradas) |
| 2 | erro fatal: arquivo, lista inválida, saída, rede |

## Janela

Versão gráfica opcional: cole as cartas nos campos fixos (BASE, FLEX SLOTS, SIDEBOARD, MANABASE; campo vazio é pulado), dê um nome (vira a pasta) e clique em Gerar imagens (Ctrl+Enter). No Linux o seletor de pasta usa `kdialog` ou `zenity` e abrir pasta/imagem usa `xdg-open`; no Windows, o seletor nativo e o Explorer.

```
cargo run --release --features janela --bin mtg-card-image-janela
```

Sem `--features janela` o build continua sendo só a CLI.

## Edição e idioma

O texto sai em português quando existe uma impressão da carta em PT; senão, em inglês (o resumo avisa). A edição segue o que a lista indica (edição e número), quando indicada. Nome com erro de digitação pode ser corrigido pelo Scryfall (o resumo mostra `corrigida de "..."`).

## Cache

Respostas e imagens ficam em `$XDG_CACHE_HOME/mtg-card-image` ou `~/.cache/mtg-card-image` (no Windows, `%LOCALAPPDATA%\mtg-card-image`). `--sem-cache` ignora esse diretório. O cliente espera 600 ms entre chamadas à API (o Scryfall aceita 2 por segundo nos endpoints usados) e 100 ms entre imagens, respeita o `Retry-After` de um HTTP 429 até 120 s e só fala com `api.scryfall.com` e `cards.scryfall.io`. A pasta padrão de saída é `Downloads` dentro de `HOME` (ou `USERPROFILE` no Windows).

## Build

O projeto usa `rustls` com `ring` para TLS:

```
. ~/.cargo/env
cargo build --release
```

`bash scripts/verify.sh` faz tudo (fmt, clippy, testes, audit/deny se instalados e E2E). O E2E usa a rede real; com `MTG_VERIFY_OFFLINE=1` ele é pulado.

## Segurança

O CI roda formatação, `clippy -D warnings`, testes, `cargo audit`, `cargo deny`, osv-scanner, Semgrep e CodeQL; há alvos de fuzz em `fuzz/` (parser, custo, nome de arquivo, quebra de texto). O código proíbe `unsafe`. Relato de vulnerabilidades: [SECURITY.md](SECURITY.md).

## Avisos

Conteúdo de fã não oficial, permitido pela Fan Content Policy. Não aprovado/endossado pela Wizards. Partes dos materiais usados são propriedade da Wizards of the Coast. ©Wizards of the Coast LLC.

Imagens e dados: [Scryfall](https://scryfall.com).
