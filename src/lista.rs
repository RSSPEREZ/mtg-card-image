//! Leitura da lista de cartas em texto: linhas `TÓPICO:` agrupam as cartas, uma carta por linha.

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
    pub cartas: Vec<Entrada>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entrada {
    pub topico: String,
    pub nome: String,
    pub set: Option<String>,
    pub numero: Option<String>,
    pub linhas: Vec<usize>,
}

type Chave = (usize, String, Option<String>, Option<String>);

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ErroLista {
    #[error("texto grande demais: {veio} bytes (limite {limite})")]
    TextoGrande { veio: usize, limite: usize },
    #[error("linhas demais: {veio} (limite {limite})")]
    LinhasDemais { veio: usize, limite: usize },
    #[error("carta antes de qualquer tópico: {linha} (linha {numero}); comece com uma linha como 'BASE:'")]
    CartaAntesDeTopico { linha: String, numero: usize },
    #[error("tópico grande demais: {veio} caracteres (limite {limite})")]
    TopicoGrande { veio: usize, limite: usize },
    #[error("tópico vazio (linha {0})")]
    TopicoVazio(usize),
    #[error("tópico sem nenhuma carta: {topico} (linha {numero})")]
    TopicoSemCarta { topico: String, numero: usize },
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

/// Comentário: linha iniciada por `//` ou trecho final após ` #`. `//` no meio é nome de carta dupla.
fn sem_comentario(linha: &str) -> &str {
    if linha.starts_with("//") {
        return "";
    }
    let mut anterior_espaco = false;
    for (i, c) in linha.char_indices() {
        if c == '#' && anterior_espaco {
            return &linha[..i];
        }
        anterior_espaco = c.is_whitespace();
    }
    linha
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

fn limpar_topico(bruto: &str, numero: usize) -> Result<String, ErroLista> {
    let limpo: String = bruto.chars().filter(|c| !invisivel(*c)).collect();
    let limpo = limpo.trim().to_string();
    if limpo.is_empty() {
        return Err(ErroLista::TopicoVazio(numero));
    }
    let veio = limpo.chars().count();
    if veio > MAX_TITULO {
        return Err(ErroLista::TopicoGrande {
            veio,
            limite: MAX_TITULO,
        });
    }
    Ok(limpo)
}

/// Texto do tópico se a linha for uma linha de tópico (`TEXTO:` ou `Sideboard`).
fn texto_do_topico(l: &str) -> Option<&str> {
    if l.eq_ignore_ascii_case("sideboard") {
        return Some(l);
    }
    let antes = l.strip_suffix(':')?.trim();
    if antes.is_empty() || tirar_quantidade(l).is_some() {
        return None;
    }
    Some(antes)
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

    let mut cartas: Vec<Entrada> = Vec::new();
    let mut indice: HashMap<Chave, usize> = HashMap::new();
    let mut topico: Option<(String, usize)> = None;
    let mut topicos = 0usize;
    let mut cartas_no_topico = 0usize;
    for (i, bruta) in texto.lines().enumerate() {
        let numero = i + 1;
        let linha = bruta.trim_start_matches('\u{FEFF}').trim();
        let mut l = sem_comentario(linha).trim();
        let mut sb = false;
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if comeca_com_ci(l, "sb:") && !l[3..].trim().is_empty() {
            l = l[3..].trim();
            sb = true;
        }
        if let Some(t) = texto_do_topico(l).filter(|_| !sb) {
            if let Some((nome, n)) = &topico {
                if cartas_no_topico == 0 {
                    return Err(ErroLista::TopicoSemCarta {
                        topico: nome.clone(),
                        numero: *n,
                    });
                }
            }
            topico = Some((limpar_topico(t, numero)?, numero));
            topicos += 1;
            cartas_no_topico = 0;
            continue;
        }
        if let Some(resto) = tirar_quantidade(l) {
            l = resto;
        }
        if l.is_empty() {
            continue;
        }
        let Some((nome_topico, _)) = &topico else {
            return Err(ErroLista::CartaAntesDeTopico {
                linha: linha.chars().take(MAX_TITULO).collect(),
                numero,
            });
        };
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
        let chave = (topicos, nome.to_lowercase(), set.clone(), num.clone());
        if let Some(&i) = indice.get(&chave) {
            cartas[i].linhas.push(numero);
            cartas_no_topico += 1;
            continue;
        }
        if cartas.len() >= MAX_CARTAS {
            return Err(ErroLista::CartasDemais {
                numero,
                limite: MAX_CARTAS,
            });
        }
        indice.insert(chave, cartas.len());
        cartas_no_topico += 1;
        cartas.push(Entrada {
            topico: nome_topico.clone(),
            nome,
            set,
            numero: num,
            linhas: vec![numero],
        });
    }
    if let Some((nome, n)) = topico {
        if cartas_no_topico == 0 {
            return Err(ErroLista::TopicoSemCarta {
                topico: nome,
                numero: n,
            });
        }
    }
    if cartas.is_empty() {
        return Err(ErroLista::SemCartas);
    }
    Ok(Lista { cartas })
}

fn ascii_de(c: char) -> Option<&'static str> {
    Some(match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => "a",
        'é' | 'è' | 'ê' | 'ë' => "e",
        'í' | 'ì' | 'î' | 'ï' => "i",
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => "o",
        'ú' | 'ù' | 'û' | 'ü' => "u",
        'ç' => "c",
        'æ' => "ae",
        'ß' => "ss",
        'œ' => "oe",
        'ø' => "o",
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

    fn topicos(l: &Lista) -> Vec<(&str, &str)> {
        l.cartas
            .iter()
            .map(|c| (c.topico.as_str(), c.nome.as_str()))
            .collect()
    }

    #[test]
    fn formatos_basicos() {
        let l = ok(
            "Meu Deck:\n4 Lightning Bolt\n2x Counterspell\nBrainstorm\nForce of Will (ALL) 28\n",
        );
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
        assert!(l.cartas.iter().all(|c| c.topico == "Meu Deck"));
        assert_eq!(l.cartas[3].set.as_deref(), Some("all"));
        assert_eq!(l.cartas[3].numero.as_deref(), Some("28"));
        assert_eq!(l.cartas[0].set, None);
    }

    #[test]
    fn topicos_agrupam_cartas() {
        let l = ok("BASE:\nBolt\nGoblin Lackey\n\nFLEX SLOTS:\nCounterspell\n");
        assert_eq!(
            topicos(&l),
            [
                ("BASE", "Bolt"),
                ("BASE", "Goblin Lackey"),
                ("FLEX SLOTS", "Counterspell")
            ]
        );
    }

    #[test]
    fn topico_com_espaco_e_dois_pontos_colado() {
        let l = ok("  Meu  tópico  :  \nBolt");
        assert_eq!(l.cartas[0].topico, "Meu  tópico");
    }

    #[test]
    fn sideboard_e_topico_normal() {
        let l = ok("Main:\nBolt\nSideboard\nPyroblast\nSideboard:\nBrainstorm\n");
        assert_eq!(
            topicos(&l),
            [
                ("Main", "Bolt"),
                ("Sideboard", "Pyroblast"),
                ("Sideboard", "Brainstorm")
            ]
        );
    }

    #[test]
    fn prefixo_sb_ainda_e_ignorado_e_comentarios_e_vazias() {
        let l = ok("T:\n// c\n# c\n\nSB: 2 Pyroblast\n4 Bolt # fim\n");
        assert_eq!(topicos(&l), [("T", "Pyroblast"), ("T", "Bolt")]);
    }

    #[test]
    fn carta_dupla_mantem_as_barras() {
        let l = ok("T:\nFire // Ice\n2 Fire // Ice (MMA) 1 # nota\n// comentário\n  // outro\n");
        assert_eq!(topicos(&l), [("T", "Fire // Ice"), ("T", "Fire // Ice")]);
        assert_eq!(l.cartas[1].set.as_deref(), Some("mma"));
        assert_eq!(nome_arquivo("Fire // Ice").unwrap(), "fire_ice");
    }

    #[test]
    fn sb_com_dois_pontos_e_carta_e_sb_sozinho_nao_quebra() {
        let l = ok("T:\nSB: Foo:\nsb: 2 Pyroblast\n");
        assert_eq!(topicos(&l), [("T", "Foo:"), ("T", "Pyroblast")]);
    }

    #[test]
    fn edicoes_diferentes_sao_entradas_separadas() {
        let l = ok("T:\nBolt (LEA) 161\nBolt (2ED) 1\nbolt (lea) 161\nBolt\n");
        assert_eq!(l.cartas.len(), 3);
        assert_eq!(l.cartas[0].linhas, vec![2, 4]);
        assert_eq!(l.cartas[1].set.as_deref(), Some("2ed"));
        assert_eq!(l.cartas[2].set, None);
    }

    #[test]
    fn ligaduras_em_nome_arquivo() {
        assert_eq!(nome_arquivo("Æther Vial").unwrap(), "aether_vial");
        assert_eq!(nome_arquivo("Straße Œuvre Ø").unwrap(), "strasse_oeuvre_o");
    }

    #[test]
    fn linha_de_carta_com_dois_pontos_no_fim_e_carta() {
        let l = ok("T:\n4 Bolt:\n2x Foo:\n");
        assert_eq!(topicos(&l), [("T", "Bolt:"), ("T", "Foo:")]);
    }

    #[test]
    fn carta_antes_de_topico() {
        let e = parse("// x\n4 Lightning Bolt\nA:\nBolt").unwrap_err();
        assert_eq!(
            e.to_string(),
            "carta antes de qualquer tópico: 4 Lightning Bolt (linha 2); comece com uma linha como 'BASE:'"
        );
        assert!(matches!(
            parse("Lightning Bolt").unwrap_err(),
            ErroLista::CartaAntesDeTopico { numero: 1, .. }
        ));
    }

    #[test]
    fn topico_sem_carta() {
        assert_eq!(
            parse("A:\nB:\nBolt").unwrap_err(),
            ErroLista::TopicoSemCarta {
                topico: "A".into(),
                numero: 1
            }
        );
        assert_eq!(
            parse("A:\nBolt\n\nB:\n// nada\n").unwrap_err(),
            ErroLista::TopicoSemCarta {
                topico: "B".into(),
                numero: 4
            }
        );
    }

    #[test]
    fn sem_cartas() {
        assert_eq!(parse("\n// x\n").unwrap_err(), ErroLista::SemCartas);
        assert_eq!(parse("").unwrap_err(), ErroLista::SemCartas);
        assert_eq!(
            parse("\u{202E}\u{200B}:\nBolt").unwrap_err(),
            ErroLista::TopicoVazio(1)
        );
    }

    #[test]
    fn repetidas_no_mesmo_topico_juntam_linhas() {
        let l = ok("T:\n4 Bolt\nBrainstorm\n2 bolt\n");
        assert_eq!(l.cartas.len(), 2);
        assert_eq!(l.cartas[0].nome, "Bolt");
        assert_eq!(l.cartas[0].linhas, vec![2, 4]);
    }

    #[test]
    fn mesma_carta_em_dois_topicos_gera_duas_entradas() {
        let l = ok("A:\nBolt\nB:\nbolt\nBrainstorm\n");
        assert_eq!(
            topicos(&l),
            [("A", "Bolt"), ("B", "bolt"), ("B", "Brainstorm")]
        );
    }

    #[test]
    fn topico_limpa_controles_e_bidi() {
        let l = ok("  De\u{202E}ck\u{200B}\u{0}\t:\nBolt");
        assert_eq!(l.cartas[0].topico, "Deck");
    }

    #[test]
    fn topico_de_10kb() {
        let t = format!("{}:\nBolt", "a".repeat(10 * 1024));
        assert!(matches!(
            parse(&t).unwrap_err(),
            ErroLista::TopicoGrande { .. }
        ));
        assert!(parse(&format!("{}:\nBolt", "a".repeat(120))).is_ok());
    }

    #[test]
    fn limites_de_linhas_e_cartas() {
        let mut t = String::from("T:\n");
        t.push_str(&"Bolt\n".repeat(1999));
        assert!(parse(&t).is_ok());
        t.push_str("Bolt\n");
        let e = parse(&t).unwrap_err();
        assert!(matches!(e, ErroLista::LinhasDemais { veio: 2001, .. }));
        assert!(e.to_string().contains("2000"));

        let mk = |n: usize| {
            let mut t = String::from("T:\n");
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
        let t = format!("T:\n{}", "#".repeat(MAX_BYTES));
        assert!(matches!(
            parse(&t).unwrap_err(),
            ErroLista::TextoGrande { .. }
        ));
    }

    #[test]
    fn nome_hostil() {
        assert!(matches!(
            parse(&format!("T:\n{}", "x".repeat(151))).unwrap_err(),
            ErroLista::NomeGrande { veio: 151, .. }
        ));
        assert!(matches!(
            parse("T:\nBo\0lt").unwrap_err(),
            ErroLista::NomeInvalido(2)
        ));
        assert!(matches!(
            parse("T:\nBo\u{202E}lt").unwrap_err(),
            ErroLista::NomeInvalido(2)
        ));
        assert!(matches!(
            parse("T:\nBo\tlt").unwrap_err(),
            ErroLista::NomeInvalido(2)
        ));
        let l = ok("T:\n../../etc/passwd");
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
            let _ = parse(&format!("T:\n{s}"));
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
