# mtg-card-image

App desktop para **Linux e Windows**, com janela e linha de comando. Você cola as cartas de uma lista de
Magic: The Gathering separadas por tópico (sugestões: **BASE**, **FLEX SLOTS**, **SIDEBOARD**, **MANABASE**; o título de cada campo é editável). Ele busca
cada carta no [Scryfall](https://scryfall.com/docs/api) e gera **uma imagem JPG por carta** (1920×1080) com o
tópico no topo, a arte da carta, o nome, o tipo, o custo, o texto (em português quando existe) e o P/T.

![Exemplo: imagem gerada para Siege-Gang Commander no tópico FLEX SLOTS](docs/exemplo-siege-gang.jpg)

<sub>Gerada a partir de [`docs/exemplo-goblins.txt`](docs/exemplo-goblins.txt), uma lista de Goblins do Premodern.
Outros exemplos: [Goblin Matron (BASE)](docs/exemplo-goblin-matron.jpg) e
[Pyroblast (SIDEBOARD, sem texto em PT)](docs/exemplo-pyroblast.jpg). Para reproduzir:
`mtg-card-image docs/exemplo-goblins.txt`.</sub>

> **Projeto de fã não oficial.** Magic: The Gathering, seus logos e as imagens das cartas são © Wizards of the Coast.
> Este projeto não é aprovado nem endossado pela Wizards of the Coast. Dados e imagens via Scryfall.
> Uso conforme a [Fan Content Policy](https://company.wizards.com/en/legal/fancontentpolicy).

---

## Como executar

### Opção 1: baixar o executável (sem instalar nada)

1. Abra a página de [**Releases**](../../releases/latest).
2. Baixe o arquivo do seu sistema:

   | Arquivo | O que é |
   |---|---|
   | `mtg-card-image-janela-vX.Y.Z-windows.exe` | Janela, Windows 10/11 |
   | `mtg-card-image-janela-vX.Y.Z-linux` | Janela, Linux x86_64 |
   | `mtg-card-image-vX.Y.Z-windows.exe` | Linha de comando, Windows |
   | `mtg-card-image-vX.Y.Z-linux` | Linha de comando, Linux |

3. Rode:
   - **Windows:** dê dois cliques no `.exe`. O executável não é assinado, então o SmartScreen pode avisar:
     clique em *Mais informações* e depois em *Executar assim mesmo*.
   - **Linux:** no terminal, dentro da pasta onde o arquivo foi salvo:
     ```bash
     chmod +x mtg-card-image-janela-vX.Y.Z-linux
     ./mtg-card-image-janela-vX.Y.Z-linux
     ```

Para conferir o download, compare com o `SHA256SUMS.txt` da release.

### Opção 2: compilar pelo código-fonte (Rust)

Pré-requisito: **Rust estável** pelo [rustup](https://rustup.rs). No Windows, o rustup instala junto as
ferramentas de build do Visual Studio (MSVC).

```bash
git clone https://github.com/RSSPEREZ/mtg-card-image.git
cd mtg-card-image
cargo build --release --features janela
```

Os executáveis ficam em `target/release/`: `mtg-card-image` (linha de comando) e `mtg-card-image-janela`
(com `.exe` no Windows). Sem `--features janela`, só a linha de comando é compilada.

---

## Como usar

### Pela janela

**1. Preencha.** Dê um **nome à lista** (obrigatório): ele vira o nome da pasta, mostrada logo abaixo do campo.
Cole os nomes das cartas nos campos de cada tópico (nomes sugeridos: **BASE**, **FLEX SLOTS**, **SIDEBOARD**, **MANABASE**; o título de cada campo é editável, o nome digitado vai no topo das imagens e não fica salvo),
uma por linha. Não precisa digitar o tópico, e campo vazio é pulado. Cada campo tem os botões **Colar** e
**Limpar**, e o contador mostra quantos tópicos e cartas a lista tem.

![Janela preenchida com uma lista de Goblins nos quatro tópicos](docs/janela-preenchida.png)

**2. Gere.** Clique em **Gerar imagens** (ou **Ctrl+Enter**). A barra mostra a carta que está sendo buscada e as
miniaturas aparecem conforme as imagens ficam prontas. **Cancelar** para depois da carta atual. As respostas e as
artes ficam em cache, então gerar de novo é rápido.

![Janela durante a geração, com a barra de progresso e as primeiras miniaturas](docs/janela-gerando.png)

**3. Pronto.** O painel **Resultado** mostra quantas imagens saíram, as miniaturas e o botão **Abrir pasta**.
Cartas sem texto em português, nomes corrigidos e cartas não encontradas aparecem como avisos abaixo das
miniaturas.

![Janela depois de gerar: as dez imagens e o botão Abrir pasta](docs/janela-resultado.png)

As imagens vão para a pasta Downloads (`~/Downloads` no Linux, `C:\Users\<você>\Downloads` no Windows), numa
subpasta com o nome da lista: *Goblins Premodern* → `goblins_premodern`. *Alterar pasta…* escolhe outro destino.
Se a pasta já tiver imagens, a janela pergunta antes de substituir, ou marque *Substituir imagens existentes*.

### Formato da lista

Na janela, cada campo já é um tópico. No arquivo `.txt` da linha de comando, uma linha terminada em `:` abre um
tópico e as linhas seguintes são as cartas:

```
BASE:
4 Goblin Lackey
Goblin Matron

FLEX SLOTS:
Siege-Gang Commander (SCG) 107
Fire // Ice

SIDEBOARD:
SB: 4 Pyroblast
```

- Cartas antes do primeiro tópico entram em **BASE**, então um arquivo só com nomes de cartas funciona.
- Quantidade na frente (`4 Goblin Lackey`, `4x Goblin Lackey`) é aceita e ignorada: sai uma imagem por carta.
- Edição e número (`Siege-Gang Commander (SCG) 107`) escolhem a impressão. Edições diferentes da mesma carta
  geram imagens separadas.
- `Fire // Ice` é carta dupla. Um `//` no começo da linha é comentário, assim como `#`.
- O prefixo `SB:` é ignorado. `Sideboard` (com ou sem `:`) é um tópico comum.
- A mesma carta repetida no mesmo tópico vira uma imagem só; em tópicos diferentes, uma imagem por tópico.
- Todo tópico precisa de ao menos uma carta. Uma linha que começa com quantidade e termina em `:` é carta.
- Limites: arquivo de até 256 KiB, 2000 linhas e 300 cartas.

### Pela linha de comando

```
mtg-card-image <ARQUIVO.txt> [--saida DIR] [--sobrescrever] [--sem-cache]
```

- Saída padrão: `Downloads/<nome do arquivo>` (nome do `.txt` sem extensão, sanitizado). Com `--saida DIR`, as
  imagens vão direto em `DIR`.
- Arquivos: `NN_<tópico>_<carta>.jpg` (JPEG, qualidade 90), com nomes sanitizados de até 120 caracteres.
- Arquivo já existente é erro, a menos que use `--sobrescrever`. A checagem acontece antes de qualquer acesso à
  rede. Pasta ou arquivo de saída que seja link simbólico é recusado.
- stdout: só os caminhos gerados, um por linha. stderr: resumo por carta e total.

| Código de saída | Significado |
|---|---|
| 0 | tudo certo |
| 1 | alguma carta não foi encontrada (as demais foram geradas) |
| 2 | erro fatal: arquivo, lista inválida, saída, rede |

---

## Regras de geração

- **Nome da carta** sempre em inglês.
- **Tipo e texto** em português quando a impressão em português tem texto impresso no Scryfall; senão, em inglês
  (o resumo avisa "inglês: sem texto em PT"). Impressões antigas em português costumam não ter esse texto.
- **Edição da arte:** a primeira impressão em papel da carta, preferindo borda preta, sem promos nem cartas de
  coleção. Com edição e número na lista, vale a impressão pedida.
- **Layout:** fundo em degradê Groselha, arte à esquerda, texto à direita. O texto da carta vai de 52 px (texto
  curto) até 22 px (texto longo); se não couber nem em 22 px, é cortado e o resumo avisa.
- Nome com erro de digitação é achado por aproximação, e o resumo mostra a correção.

## Respeito à API do Scryfall

- No máximo **uma chamada à API a cada 600 ms**: os endpoints usados (`/cards/named` e `/cards/search`) aceitam
  2 por segundo. Imagens (`cards.scryfall.io`) com 100 ms de intervalo.
- Em HTTP 429, o app espera o `Retry-After` pedido (até 120 s) e tenta de novo, até 4 vezes. A espera pode ser
  cancelada pela janela.
- Cache em disco das respostas e das imagens: `~/.cache/mtg-card-image` (ou `$XDG_CACHE_HOME`) no Linux e
  `%LOCALAPPDATA%\mtg-card-image` no Windows. `--sem-cache` ignora o cache.
- Só fala com `api.scryfall.com` e `cards.scryfall.io`, por HTTPS, e manda `User-Agent` próprio.

## Gerar os executáveis

1. Suba `version` no `Cargo.toml`.
2. Depois do merge no `main`, crie a tag `vX.Y.Z` (igual à versão).
3. O workflow `release` roda os testes, compila a linha de comando e a janela no Ubuntu 22.04 e no Windows e
   publica a release com os quatro executáveis e o `SHA256SUMS.txt`.

Para verificar tudo localmente: `bash scripts/verify.sh` (fmt, clippy, testes, audit/deny se instalados e um teste
ponta a ponta com a rede real; `MTG_VERIFY_OFFLINE=1` pula a parte com rede).

## Estrutura

```
src/
  main.rs           linha de comando
  bin/              janela (egui)
  lista.rs          leitura da lista e dos tópicos
  scryfall.rs       cliente do Scryfall: ritmo, retry e cache
  render.rs         desenho da imagem
  gerar.rs          geração com progresso e cancelamento
  painel.rs         lógica da janela sem interface
  custo.rs          símbolos de custo de mana
  saida.rs          gravação atômica dos arquivos
tests/              testes sem rede (transporte falso e fixtures)
fuzz/               alvos de fuzz (parser, custo, nome de arquivo, quebra de texto)
docs/               exemplo de lista, imagens geradas e capturas da janela
exemplos/           lista usada no teste ponta a ponta
assets/fonts/       fonte Inter (OFL) embutida no binário
```

## Segurança

O CI roda formatação, `clippy -D warnings` e testes no Linux e no Windows, além de `cargo audit`, `cargo deny`,
osv-scanner, Semgrep, CodeQL, gitleaks, actionlint e zizmor. Há fuzzing semanal do parser, o código proíbe
`unsafe` e todas as actions são fixadas por SHA. Detalhes e como relatar vulnerabilidades: [SECURITY.md](SECURITY.md).

## Avisos

Conteúdo de fã não oficial, permitido pela Fan Content Policy. Não aprovado/endossado pela Wizards. Partes dos
materiais usados são propriedade da Wizards of the Coast. ©Wizards of the Coast LLC.

Imagens e dados: [Scryfall](https://scryfall.com).
