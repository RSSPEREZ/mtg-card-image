//! Testes da geração com transporte falso (nenhum acesso à rede externa).

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use mtg_card_image::gerar::{gerar, planejar, ErroGerar, Evento, Resultado};
use mtg_card_image::lista::{Entrada, Lista};
use mtg_card_image::scryfall::{Cliente, Config, ErroRede, Resposta, Transporte};

fn fixture(nome: &str) -> Vec<u8> {
    let p = format!("{}/tests/fixtures/{nome}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&p).unwrap_or_else(|e| panic!("fixture {p}: {e}"))
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(w, h)
        .write_to(&mut buf, image::ImageFormat::Png)
        .unwrap();
    buf.into_inner()
}

type Roteiro = Vec<(u16, Vec<u8>)>;

#[derive(Clone, Default)]
struct Falso {
    rotas: Rc<RefCell<Vec<(String, Roteiro)>>>,
}

impl Falso {
    fn rota(self, trecho: &str, respostas: Roteiro) -> Self {
        self.rotas
            .borrow_mut()
            .push((trecho.to_string(), respostas));
        self
    }
    fn ok(self, trecho: &str, arquivo: &str) -> Self {
        self.rota(trecho, vec![(200, fixture(arquivo))])
    }
}

impl Transporte for Falso {
    fn get(&self, url: &str, _limite: usize) -> Result<Resposta, ErroRede> {
        let mut rotas = self.rotas.borrow_mut();
        for (trecho, respostas) in rotas.iter_mut() {
            if url.contains(trecho.as_str()) {
                let (status, corpo) = if respostas.len() > 1 {
                    respostas.remove(0)
                } else {
                    respostas[0].clone()
                };
                return Ok(Resposta {
                    status,
                    corpo,
                    retry_after: None,
                });
            }
        }
        Ok(Resposta {
            status: 404,
            corpo: fixture("nao_encontrada.json"),
            retry_after: None,
        })
    }
}

fn falso() -> Falso {
    Falso::default()
        .ok(
            "11111111-2222-3333-4444-555555555555",
            "counterspell_edicao.json",
        )
        .ok("/cards/named?exact=Lightning%20Bolt", "bolt.json")
        .ok("border%3Ablack", "bolt_edicao.json")
        .ok("lang%3Apt", "bolt_pt.json")
        .ok("/cards/named?exact=Counterspell", "counterspell.json")
        .rota("cards.scryfall.io/", vec![(200, png(8, 8))])
}

fn entrada(nome: &str, linha: usize) -> Entrada {
    Entrada {
        topico: "T".to_string(),
        nome: nome.to_string(),
        set: None,
        numero: None,
        linhas: vec![linha],
    }
}

fn lista(nomes: &[&str]) -> Lista {
    Lista {
        cartas: nomes
            .iter()
            .enumerate()
            .map(|(i, n)| entrada(n, i + 2))
            .collect(),
    }
}

fn cli() -> Cliente<Falso> {
    Cliente::novo(falso(), Config::sem_esperas())
}

fn arquivos(dir: &Path) -> usize {
    std::fs::read_dir(dir).map(|d| d.count()).unwrap_or(0)
}

#[test]
fn eventos_na_ordem_com_duas_cartas() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("saida");
    let l = lista(&["Lightning Bolt", "Counterspell"]);
    let alvos = planejar(&l, &dir, false).unwrap();
    let mut eventos = Vec::new();
    let r = gerar(&cli(), &l, &alvos, &dir, &AtomicBool::new(false), |e| {
        eventos.push(e)
    })
    .unwrap();
    assert_eq!((r.geradas, r.faltaram, r.cancelado), (2, false, false));
    assert_eq!(r.dir, dir);
    assert_eq!(eventos.len(), 3);
    assert_eq!(eventos[0], Evento::Inicio { total: 2 });
    match &eventos[1] {
        Evento::Carta {
            indice: 0,
            nome,
            resultado: Resultado::Gerada { caminho, notas, .. },
        } => {
            assert_eq!(nome, "Lightning Bolt");
            assert_eq!(caminho, &alvos[0]);
            assert!(notas.is_empty());
        }
        e => panic!("{e:?}"),
    }
    match &eventos[2] {
        Evento::Carta {
            indice: 1,
            nome,
            resultado: Resultado::Gerada { caminho, notas, .. },
        } => {
            assert_eq!(nome, "Counterspell");
            assert_eq!(caminho, &alvos[1]);
            assert_eq!(notas, &["inglês: sem texto em PT".to_string()]);
        }
        e => panic!("{e:?}"),
    }
    assert!(alvos.iter().all(|a| a.is_file()));
}

#[test]
fn carta_nao_encontrada_gera_evento_e_faltaram() {
    let tmp = tempfile::tempdir().unwrap();
    let l = lista(&["Carta Inexistente", "Lightning Bolt"]);
    let alvos = planejar(&l, tmp.path(), false).unwrap();
    let mut eventos = Vec::new();
    let r = gerar(
        &cli(),
        &l,
        &alvos,
        tmp.path(),
        &AtomicBool::new(false),
        |e| eventos.push(e),
    )
    .unwrap();
    assert_eq!((r.geradas, r.faltaram), (1, true));
    assert_eq!(
        eventos[1],
        Evento::Carta {
            indice: 0,
            nome: "Carta Inexistente".to_string(),
            resultado: Resultado::NaoEncontrada { linha: 2 },
        }
    );
}

#[test]
fn cancelar_desde_o_inicio_nao_gera_nada() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("saida");
    let l = lista(&["Lightning Bolt", "Counterspell"]);
    let alvos = planejar(&l, &dir, false).unwrap();
    let r = gerar(&cli(), &l, &alvos, &dir, &AtomicBool::new(true), |_| {}).unwrap();
    assert_eq!((r.geradas, r.cancelado), (0, true));
    assert_eq!(arquivos(&dir), 0);
}

#[test]
fn cancelar_apos_a_primeira_carta_para_ali() {
    let tmp = tempfile::tempdir().unwrap();
    let l = lista(&["Lightning Bolt", "Counterspell"]);
    let alvos = planejar(&l, tmp.path(), false).unwrap();
    let cancelar = AtomicBool::new(false);
    let r = gerar(&cli(), &l, &alvos, tmp.path(), &cancelar, |e| {
        if matches!(e, Evento::Carta { .. }) {
            cancelar.store(true, Ordering::SeqCst);
        }
    })
    .unwrap();
    assert_eq!((r.geradas, r.cancelado), (1, true));
    assert!(alvos[0].is_file());
    assert!(!alvos[1].exists());
}

#[test]
fn planejar_com_arquivo_existente_devolve_ja_existe() {
    let tmp = tempfile::tempdir().unwrap();
    let l = lista(&["Lightning Bolt"]);
    let alvos = planejar(&l, tmp.path(), false).unwrap();
    std::fs::write(&alvos[0], b"x").unwrap();
    match planejar(&l, tmp.path(), false) {
        Err(ErroGerar::JaExiste(p)) => assert_eq!(p, alvos[0]),
        o => panic!("{o:?}"),
    }
    let msg = planejar(&l, tmp.path(), false).unwrap_err().to_string();
    assert_eq!(
        msg,
        format!("já existe: {} (use --sobrescrever)", alvos[0].display())
    );
}

#[test]
fn planejar_com_sobrescrever_aceita_existente() {
    let tmp = tempfile::tempdir().unwrap();
    let l = lista(&["Lightning Bolt"]);
    let alvos = planejar(&l, tmp.path(), false).unwrap();
    std::fs::write(&alvos[0], b"x").unwrap();
    assert_eq!(planejar(&l, tmp.path(), true).unwrap(), alvos);
}
