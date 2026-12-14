//! Leitura da lista de cartas em texto: título na primeira linha, uma carta por linha.

use std::collections::HashMap;

use thiserror::Error;

pub const MAX_BYTES: usize = 256 * 1024;
pub const MAX_LINHAS: usize = 2000;
pub const MAX_CARTAS: usize = 300;
pub const MAX_NOME: usize = 150;
pub const MAX_TITULO: usize = 120;
pub const MAX_ARQUIVO: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lista {
    pub titulo: String,
    pub cartas: Vec<Entrada>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entrada {
    pub nome: String,
    pub set: Option<String>,
    pub numero: Option<String>,
    pub linhas: Vec<usize>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ErroLista {
    #[error("texto grande demais: {veio} bytes (limite {limite})")]
    TextoGrande { veio: usize, limite: usize },
    #[error("linhas demais: {veio} (limite {limite})")]
    LinhasDemais { veio: usize, limite: usize },
    #[error("a lista não tem título (nenhuma linha útil)")]
    SemTitulo,
    #[error("a 1ª linha deve ser o título; veio linha de carta: {linha} (linha {numero})")]
    TituloEhCarta { linha: String, numero: usize },
    #[error("título grande demais: {veio} caracteres (limite {limite})")]
    TituloGrande { veio: usize, limite: usize },
    #[error("título vazio (linha {0})")]
    TituloVazio(usize),
    #[error("nome grande demais na linha {numero}: {veio} caracteres (limite {limite})")]
    NomeGrande {
        numero: usize,
        veio: usize,
        limite: usize,
    },
    #[error("nome com caractere de controle na linha {0}")]
    NomeInvalido(usize),
    #[error("cartas únicas demais: mais de {limite} (linha {numero})")]
    CartasDemais { numero: usize, limite: usize },
    #[error("a lista não tem nenhuma carta")]
    SemCartas,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ErroNome {
    #[error("nome de arquivo vazio após limpeza")]
    Vazio,
}

fn invisivel(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2060}'
            | '\u{FEFF}')
}

/// Reconhece `^\d+x?\s+` e devolve o resto após o prefixo.
fn tirar_quantidade(s: &str) -> Option<&str> {
    let sem_digitos = s.trim_start_matches(|c: char| c.is_ascii_digit());
    if sem_digitos.len() == s.len() {
        return None;
    }
    let apos_x = sem_digitos.strip_prefix(['x', 'X']).unwrap_or(sem_digitos);
    if apos_x.starts_with(char::is_whitespace) {
        Some(apos_x.trim_start())
    } else {
        None
    }
}

fn sem_comentario(linha: &str) -> &str {
    match linha.find("//") {
        Some(i) => &linha[..i],
        None => linha,
    }
}

fn comeca_com_ci(s: &str, prefixo: &str) -> bool {
    s.get(..prefixo.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(prefixo))
}

fn separar_set(s: &str) -> (String, Option<String>, Option<String>) {
    if let (Some(abre), true) = (s.rfind('('), s.ends_with(|c: char| !c.is_whitespace())) {
        if let Some(rel) = s[abre..].find(')') {
            let fecha = abre + rel;
            let set = &s[abre + 1..fecha];
            let numero = s[fecha + 1..].trim();
            let nome = s[..abre].trim();
            let ok_set = !set.is_empty()
                && set.chars().count() <= 10
                && set.chars().all(|c| c.is_ascii_alphanumeric());
            let ok_num = !numero.is_empty()
                && numero.chars().count() <= 10
                && numero
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '★');
            if ok_set && ok_num && !nome.is_empty() {
                return (
                    nome.to_string(),
                    Some(set.to_ascii_lowercase()),
                    Some(numero.to_lowercase()),
                );
            }
        }
    }
    (s.to_string(), None, None)
}

fn limpar_titulo(bruto: &str, numero: usize) -> Result<String, ErroLista> {
    let limpo: String = bruto.chars().filter(|c| !invisivel(*c)).collect();
    let limpo = limpo.trim().to_string();
    if limpo.is_empty() {
        return Err(ErroLista::TituloVazio(numero));
    }
    let veio = limpo.chars().count();
    if veio > MAX_TITULO {
        return Err(ErroLista::TituloGrande {
            veio,
            limite: MAX_TITULO,
        });
    }
    Ok(limpo)
}

/// Interpreta o texto de uma lista de cartas.
pub fn parse(texto: &str) -> Result<Lista, ErroLista> {
    if texto.len() > MAX_BYTES {
        return Err(ErroLista::TextoGrande {
            veio: texto.len(),
            limite: MAX_BYTES,
        });
    }
    let total = texto.lines().count();
    if total > MAX_LINHAS {
        return Err(ErroLista::LinhasDemais {
            veio: total,
            limite: MAX_LINHAS,
        });
    }

    let mut linhas = texto
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l.trim_start_matches('\u{FEFF}').trim()));

    let mut titulo = None;
    for (numero, linha) in linhas.by_ref() {
        if linha.is_empty() || linha.starts_with("//") || linha.starts_with('#') {
            continue;
        }
        if tirar_quantidade(linha).is_some() {
            return Err(ErroLista::TituloEhCarta {
                linha: linha.chars().take(MAX_TITULO).collect(),
                numero,
            });
        }
        titulo = Some(limpar_titulo(linha, numero)?);
        break;
    }
    let titulo = titulo.ok_or(ErroLista::SemTitulo)?;

    let mut cartas: Vec<Entrada> = Vec::new();
    let mut indice: HashMap<String, usize> = HashMap::new();
    for (numero, linha) in linhas {
        let mut l = sem_comentario(linha).trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if l.eq_ignore_ascii_case("sideboard") || l.eq_ignore_ascii_case("sideboard:") {
            continue;
        }
        if comeca_com_ci(l, "sb:") {
            l = l[3..].trim();
        }
        if let Some(resto) = tirar_quantidade(l) {
            l = resto;
        }
        if l.is_empty() {
            continue;
        }
        let (nome, set, num) = separar_set(l);
        if nome.chars().any(invisivel) {
            return Err(ErroLista::NomeInvalido(numero));
        }
        let veio = nome.chars().count();
        if veio > MAX_NOME {
            return Err(ErroLista::NomeGrande {
                numero,
                veio,
                limite: MAX_NOME,
            });
        }
        let chave = nome.to_lowercase();
        if let Some(&i) = indice.get(&chave) {
            cartas[i].linhas.push(numero);
            continue;
        }
        if cartas.len() >= MAX_CARTAS {
            return Err(ErroLista::CartasDemais {
                numero,
                limite: MAX_CARTAS,
            });
        }
        indice.insert(chave, cartas.len());
        cartas.push(Entrada {
            nome,
            set,
            numero: num,
            linhas: vec![numero],
        });
    }
    if cartas.is_empty() {
        return Err(ErroLista::SemCartas);
    }
    Ok(Lista { titulo, cartas })
}

fn ascii_de(c: char) -> Option<&'static str> {
    Some(match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => "a",
        'é' | 'è' | 'ê' | 'ë' => "e",
        'í' | 'ì' | 'î' | 'ï' => "i",
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => "o",
        'ú' | 'ù' | 'û' | 'ü' => "u",
        'ç' => "c",
        'ñ' => "n",
        _ => return None,
    })
}

/// Converte um texto em nome de arquivo seguro: apenas `[a-z0-9_]`, até 80 caracteres.
pub fn nome_arquivo(s: &str) -> Result<String, ErroNome> {
    let mut saida = String::new();
    let mut ultimo_sublinhado = true;
    let mut empurrar = |trecho: &str, saida: &mut String| {
        for c in trecho.chars() {
            if c.is_ascii_alphanumeric() {
                saida.push(c);
                ultimo_sublinhado = false;
            } else if !ultimo_sublinhado {
                saida.push('_');
                ultimo_sublinhado = true;
            }
        }
    };
    for c in s.chars().flat_map(char::to_lowercase) {
        match ascii_de(c) {
            Some(a) => empurrar(a, &mut saida),
            None => {
                let mut buf = [0u8; 4];
                empurrar(c.encode_utf8(&mut buf), &mut saida);
            }
        }
    }
    saida.truncate(MAX_ARQUIVO);
    let saida = saida.trim_matches('_').to_string();
    if saida.is_empty() {
        return Err(ErroNome::Vazio);
    }
    Ok(saida)
}

#[cfg(test)]
mod testes {
    use super::*;
    use proptest::prelude::*;

    fn ok(t: &str) -> Lista {
        parse(t).unwrap()
    }

    #[test]
    fn formatos_basicos() {
        let l =
            ok("Meu Deck\n4 Lightning Bolt\n2x Counterspell\nBrainstorm\nForce of Will (ALL) 28\n");
        assert_eq!(l.titulo, "Meu Deck");
        let nomes: Vec<_> = l.cartas.iter().map(|c| c.nome.as_str()).collect();
        assert_eq!(
            nomes,
            [
                "Lightning Bolt",
                "Counterspell",
                "Brainstorm",
                "Force of Will"
            ]
        );
        assert_eq!(l.cartas[3].set.as_deref(), Some("all"));
        assert_eq!(l.cartas[3].numero.as_deref(), Some("28"));
        assert_eq!(l.cartas[0].set, None);
    }

    #[test]
    fn ignora_sideboard_comentarios_e_vazias() {
        let l = ok("T\n// c\n# c\n\nSideboard\nSideboard:\nSB: 2 Pyroblast\n4 Bolt // fim\n");
        let nomes: Vec<_> = l.cartas.iter().map(|c| c.nome.as_str()).collect();
        assert_eq!(nomes, ["Pyroblast", "Bolt"]);
    }

    #[test]
    fn titulo_depois_de_comentarios() {
        let l = ok("// x\n# y\n\nTítulo\nBolt");
        assert_eq!(l.titulo, "Título");
    }

    #[test]
    fn repetidas_juntam_linhas() {
        let l = ok("T\n4 Bolt\nBrainstorm\n2 bolt\n");
        assert_eq!(l.cartas.len(), 2);
        assert_eq!(l.cartas[0].nome, "Bolt");
        assert_eq!(l.cartas[0].linhas, vec![2, 4]);
    }

    #[test]
    fn titulo_que_parece_carta() {
        let e = parse("4 Lightning Bolt\nBolt").unwrap_err();
        assert_eq!(
            e.to_string(),
            "a 1ª linha deve ser o título; veio linha de carta: 4 Lightning Bolt (linha 1)"
        );
        assert!(parse("4x Bolt\nA").is_err());
        assert!(parse("2024 Deck\nBolt").is_err());
        assert!(parse("2024Deck\nBolt").is_ok());
    }

    #[test]
    fn sem_cartas_ou_titulo() {
        assert_eq!(parse("Só título\n").unwrap_err(), ErroLista::SemCartas);
        assert_eq!(parse("\n// x\n").unwrap_err(), ErroLista::SemTitulo);
        assert_eq!(parse("").unwrap_err(), ErroLista::SemTitulo);
        assert_eq!(
            parse("\u{202E}\u{200B}\nBolt").unwrap_err(),
            ErroLista::TituloVazio(1)
        );
    }

    #[test]
    fn titulo_limpa_controles_e_bidi() {
        let l = ok("  De\u{202E}ck\u{200B}\u{0}\t\nBolt");
        assert_eq!(l.titulo, "Deck");
    }

    #[test]
    fn titulo_de_10kb() {
        let t = format!("{}\nBolt", "a".repeat(10 * 1024));
        assert!(matches!(
            parse(&t).unwrap_err(),
            ErroLista::TituloGrande { .. }
        ));
        assert!(parse(&format!("{}\nBolt", "a".repeat(120))).is_ok());
    }

    #[test]
    fn limites_de_linhas_e_cartas() {
        let mut t = String::from("T\n");
        t.push_str(&"Bolt\n".repeat(1999));
        assert!(parse(&t).is_ok());
        t.push_str("Bolt\n");
        let e = parse(&t).unwrap_err();
        assert!(matches!(e, ErroLista::LinhasDemais { veio: 2001, .. }));
        assert!(e.to_string().contains("2000"));

        let mk = |n: usize| {
            let mut t = String::from("T\n");
            for i in 0..n {
                t.push_str(&format!("Carta {i}\n"));
            }
            t
        };
        assert_eq!(parse(&mk(300)).unwrap().cartas.len(), 300);
        assert!(matches!(
            parse(&mk(301)).unwrap_err(),
            ErroLista::CartasDemais { limite: 300, .. }
        ));
    }

    #[test]
    fn limite_de_bytes() {
        let t = format!("T\n{}", "#".repeat(MAX_BYTES));
        assert!(matches!(
            parse(&t).unwrap_err(),
            ErroLista::TextoGrande { .. }
        ));
    }

    #[test]
    fn nome_hostil() {
        assert!(matches!(
            parse(&format!("T\n{}", "x".repeat(151))).unwrap_err(),
            ErroLista::NomeGrande { veio: 151, .. }
        ));
        assert!(matches!(
            parse("T\nBo\0lt").unwrap_err(),
            ErroLista::NomeInvalido(2)
        ));
        assert!(matches!(
            parse("T\nBo\u{202E}lt").unwrap_err(),
            ErroLista::NomeInvalido(2)
        ));
        assert!(matches!(
            parse("T\nBo\tlt").unwrap_err(),
            ErroLista::NomeInvalido(2)
        ));
        let l = ok("T\n../../etc/passwd");
        assert_eq!(l.cartas[0].nome, "../../etc/passwd");
    }

    #[test]
    fn nome_arquivo_basico() {
        assert_eq!(nome_arquivo("Ação Ñandú!").unwrap(), "acao_nandu");
        assert_eq!(nome_arquivo("ÀÉÎÕÜ Çö").unwrap(), "aeiou_co");
        assert_eq!(nome_arquivo("  a -- b  ").unwrap(), "a_b");
        assert_eq!(nome_arquivo("x".repeat(200).as_str()).unwrap().len(), 80);
    }

    #[test]
    fn nome_arquivo_hostil() {
        assert_eq!(nome_arquivo("../../etc/passwd").unwrap(), "etc_passwd");
        assert_eq!(nome_arquivo("a\0b").unwrap(), "a_b");
        assert_eq!(nome_arquivo("a\u{202E}b").unwrap(), "a_b");
        assert_eq!(nome_arquivo("..").unwrap_err(), ErroNome::Vazio);
        assert_eq!(nome_arquivo("").unwrap_err(), ErroNome::Vazio);
        assert_eq!(nome_arquivo("日本").unwrap_err(), ErroNome::Vazio);
        let longo = format!("{}-{}", "a".repeat(79), "b");
        assert_eq!(nome_arquivo(&longo).unwrap(), "a".repeat(79));
    }

    proptest! {
        #[test]
        fn parse_nunca_panica(s in any::<String>()) {
            let _ = parse(&s);
        }

        #[test]
        fn parse_linhas_arbitrarias(s in "(?s)[ -~\\n\\t\\u{202E}é]{0,400}") {
            let _ = parse(&format!("T\n{s}"));
        }

        #[test]
        fn nome_arquivo_so_seguro(s in any::<String>()) {
            if let Ok(n) = nome_arquivo(&s) {
                prop_assert!(!n.is_empty() && n.len() <= 80);
                prop_assert!(n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'));
            }
        }
    }
}
