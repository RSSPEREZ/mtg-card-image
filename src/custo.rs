//! Conversão do custo de mana do Scryfall (`{4}{U}{U}`) para texto compacto (`4UU`).

fn simbolo(conteudo: &str, saida: &mut String) {
    let simples = !conteudo.is_empty()
        && (conteudo.bytes().all(|b| b.is_ascii_digit())
            || matches!(
                conteudo,
                "X" | "Y" | "Z" | "W" | "U" | "B" | "R" | "G" | "C" | "S"
            ));
    if simples {
        saida.push_str(conteudo);
    } else {
        saida.push('(');
        saida.push_str(conteudo);
        saida.push(')');
    }
}

fn parte(texto: &str) -> String {
    let mut saida = String::new();
    let mut resto = texto.trim();
    while let Some(i) = resto.find('{') {
        saida.push_str(resto[..i].trim());
        let depois = &resto[i + 1..];
        match depois.find('}') {
            Some(f) => {
                simbolo(depois[..f].trim(), &mut saida);
                resto = &depois[f + 1..];
            }
            None => {
                saida.push_str(depois.trim());
                resto = "";
            }
        }
    }
    saida.push_str(resto.trim());
    saida
}

/// Formata um `mana_cost` do Scryfall. Nunca panica; vazio vira `—`.
pub fn formatar(mana_cost: &str) -> String {
    if mana_cost.trim().is_empty() {
        return "—".to_string();
    }
    let partes: Vec<String> = mana_cost.split("//").map(parte).collect();
    if partes.iter().all(String::is_empty) {
        return "—".to_string();
    }
    partes.join(" // ")
}

#[cfg(test)]
mod testes {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn casos() {
        assert_eq!(formatar("{4}{U}{U}"), "4UU");
        assert_eq!(formatar("{X}{R}"), "XR");
        assert_eq!(formatar("{W/U}"), "(W/U)");
        assert_eq!(formatar("{2/W}"), "(2/W)");
        assert_eq!(formatar("{G/P}"), "(G/P)");
        assert_eq!(formatar("{C}"), "C");
        assert_eq!(formatar("{S}"), "S");
        assert_eq!(formatar("{R} // {1}{U}"), "R // 1U");
        assert_eq!(formatar(""), "—");
        assert_eq!(formatar("  "), "—");
        assert_eq!(formatar("{0}"), "0");
        assert_eq!(formatar("{12}"), "12");
    }

    #[test]
    fn desconhecidos_e_quebrados() {
        assert_eq!(formatar("{Q}"), "(Q)");
        assert_eq!(formatar("{}"), "()");
        assert_eq!(formatar("{R"), "R");
        assert_eq!(formatar("{{R}}"), "({R)}");
        assert_eq!(formatar("//"), "—");
    }

    proptest! {
        #[test]
        fn nunca_panica(s in any::<String>()) {
            let _ = formatar(&s);
        }

        #[test]
        fn nunca_panica_com_chaves(s in "[{}/ A-Z0-9é]{0,60}") {
            let _ = formatar(&s);
        }
    }
}
