use std::path::Path;

use mtg_card_image::painel::{
    montar_lista, nomes_padrao, pasta_destino, pode_gerar, resumo_lista, validar_nomes, ResumoLista,
};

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
fn carta_antes_do_topico_vai_para_base() {
    let r = resumo_lista("Island\nFLEX SLOTS:\nForest\n");
    assert_eq!(r.erro, None);
    assert_eq!((r.topicos, r.cartas), (2, 2));
}

#[test]
fn campos_fixos_viram_lista_com_topicos() {
    let campos = [
        "Lightning Bolt\n".to_string(),
        "  \n".to_string(),
        "Pyroblast".to_string(),
        "Mountain\n".to_string(),
    ];
    let texto = montar_lista(&nomes_padrao(), &campos);
    assert_eq!(
        texto,
        "BASE:\nLightning Bolt\n\nSIDEBOARD:\nPyroblast\n\nMANABASE:\nMountain\n\n"
    );
    let r = resumo_lista(&texto);
    assert_eq!((r.topicos, r.cartas, r.erro), (3, 3, None));
    assert_eq!(montar_lista(&nomes_padrao(), &Default::default()), "");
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
    assert!(pode_gerar("deck", "Island\n", false));
    assert!(!pode_gerar("deck", "BASE:\n", false));
}

fn campos_com(i: usize) -> [String; 4] {
    let mut c: [String; 4] = Default::default();
    c[i] = "Island\n".to_string();
    c
}

fn nomes_com(i: usize, n: &str) -> [String; 4] {
    let mut v = nomes_padrao();
    v[i] = n.to_string();
    v
}

#[test]
fn montar_lista_usa_nome_editado_limpo() {
    let t = montar_lista(&nomes_com(0, "  COMBO:: "), &campos_com(0));
    assert_eq!(t, "COMBO:\nIsland\n\n");
    assert_eq!(resumo_lista(&t).erro, None);
}

#[test]
fn nome_vazio_com_cartas_pede_nome_do_topico() {
    let msg = validar_nomes(&nomes_com(2, "  "), &campos_com(2));
    assert_eq!(msg.as_deref(), Some("dê um nome ao tópico 3"));
    assert_eq!(
        validar_nomes(&nomes_com(3, ":"), &campos_com(3)).as_deref(),
        Some("dê um nome ao tópico 4")
    );
}

#[test]
fn campo_vazio_com_nome_vazio_e_pulado() {
    let mut nomes = nomes_padrao();
    nomes[1] = String::new();
    assert_eq!(validar_nomes(&nomes, &campos_com(0)), None);
}

#[test]
fn nome_longo_demais_e_recusado() {
    let longo = "A".repeat(121);
    assert!(validar_nomes(&nomes_com(0, &longo), &campos_com(0)).is_some());
    assert_eq!(
        validar_nomes(&nomes_com(0, &"A".repeat(120)), &campos_com(0)),
        None
    );
}

#[test]
fn nome_que_o_parser_nao_leria_e_recusado() {
    for n in ["4 Bolt", "A #b", "#x", "sb: x", "//x"] {
        assert!(
            validar_nomes(&nomes_com(0, n), &campos_com(0)).is_some(),
            "{n}"
        );
    }
    assert_eq!(validar_nomes(&nomes_padrao(), &campos_com(1)), None);
    assert_eq!(
        validar_nomes(&nomes_com(0, "Combo Final"), &campos_com(0)),
        None
    );
}

#[test]
fn nome_com_dois_pontos_e_espacos_finais_fica_limpo() {
    let nomes = nomes_com(0, "COMBO: :");
    let t = montar_lista(&nomes, &campos_com(0));
    assert_eq!(t, "COMBO:\nIsland\n\n");
    assert_eq!(validar_nomes(&nomes, &campos_com(0)), None);
}

#[test]
fn dois_campos_com_o_mesmo_nome_valido() {
    let mut nomes = nomes_padrao();
    nomes[1] = "BASE".to_string();
    let mut campos: [String; 4] = Default::default();
    campos[0] = "Island\n".to_string();
    campos[1] = "Forest\n".to_string();
    assert_eq!(validar_nomes(&nomes, &campos), None);
    let r = resumo_lista(&montar_lista(&nomes, &campos));
    assert_eq!((r.erro, r.cartas), (None, 2));
}
