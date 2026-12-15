use std::path::Path;

use mtg_card_image::painel::{pasta_destino, pode_gerar, resumo_lista, ResumoLista};

const LISTA: &str = "BASE:\nAltar of Dementia\nIsland\nEXTRA:\nBrainstorm\n";

#[test]
fn texto_vazio_zera_sem_erro() {
    assert_eq!(resumo_lista(""), ResumoLista::default());
    assert_eq!(resumo_lista("  \n\n"), ResumoLista::default());
}

#[test]
fn lista_valida_conta_topicos_e_cartas() {
    let r = resumo_lista(LISTA);
    assert_eq!((r.topicos, r.cartas), (2, 3));
    assert_eq!(r.erro, None);
}

#[test]
fn carta_antes_do_topico_traz_a_linha() {
    let r = resumo_lista("Island\nBASE:\nForest\n");
    let erro = r.erro.expect("deveria ter erro");
    assert!(erro.contains("linha 1"), "{erro}");
    assert_eq!((r.topicos, r.cartas), (0, 0));
}

#[test]
fn pasta_junta_base_e_nome_limpo() {
    let p = pasta_destino(Path::new("/tmp/x"), "Minha Lista!").unwrap();
    assert_eq!(p, Path::new("/tmp/x/minha_lista"));
}

#[test]
fn acentos_viram_ascii() {
    let p = pasta_destino(Path::new("/b"), "Coração Café").unwrap();
    assert_eq!(p, Path::new("/b/coracao_cafe"));
}

#[test]
fn nome_vazio_ou_so_simbolos_falha() {
    assert!(pasta_destino(Path::new("/b"), "").is_err());
    assert!(pasta_destino(Path::new("/b"), "   ").is_err());
    assert!(pasta_destino(Path::new("/b"), "!!! ???").is_err());
}

#[test]
fn pode_gerar_exige_nome_lista_e_ocioso() {
    assert!(pode_gerar("deck", LISTA, false));
    assert!(!pode_gerar("deck", LISTA, true));
    assert!(!pode_gerar("", LISTA, false));
    assert!(!pode_gerar("###", LISTA, false));
    assert!(!pode_gerar("deck", "", false));
    assert!(!pode_gerar("deck", "Island\n", false));
}
