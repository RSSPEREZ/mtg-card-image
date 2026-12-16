//! Testes do cliente Scryfall com transporte falso (nenhum acesso à rede externa).

use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::rc::Rc;

use mtg_card_image::lista::Entrada;
use mtg_card_image::scryfall::{
    hash_fnv1a, Cliente, Config, ErroCarta, ErroRede, Idioma, Resposta, Transporte, TransporteUreq,
};

fn fixture(nome: &str) -> Vec<u8> {
    let p = format!("{}/tests/fixtures/{nome}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&p).unwrap_or_else(|e| panic!("fixture {p}: {e}"))
}

type Roteiro = Vec<(u16, Vec<u8>)>;

/// Mapeia "trecho da URL" -> respostas em sequência (a última se repete).
/// URL sem rota responde 404.
#[derive(Clone, Default)]
struct Falso {
    rotas: Rc<RefCell<Vec<(String, Roteiro)>>>,
    chamadas: Rc<RefCell<Vec<String>>>,
    /// `Retry-After` devolvido em respostas 429.
    retry_after: Option<u64>,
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
    fn nao(self, trecho: &str) -> Self {
        self.rota(trecho, vec![(404, fixture("nao_encontrada.json"))])
    }
    fn chamadas(&self) -> Vec<String> {
        self.chamadas.borrow().clone()
    }
    fn contar(&self, trecho: &str) -> usize {
        self.chamadas()
            .iter()
            .filter(|u| u.contains(trecho))
            .count()
    }
}

impl Transporte for Falso {
    fn get(&self, url: &str, _limite: usize) -> Result<Resposta, ErroRede> {
        self.chamadas.borrow_mut().push(url.to_string());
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
                    retry_after: if status == 429 {
                        self.retry_after
                    } else {
                        None
                    },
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

fn entrada(nome: &str) -> Entrada {
    Entrada {
        topico: "T".to_string(),
        nome: nome.to_string(),
        set: None,
        numero: None,
        linhas: vec![2],
    }
}

fn cliente(f: &Falso) -> Cliente<Falso> {
    Cliente::novo(f.clone(), Config::sem_esperas())
}

const BOLT_EXATO: &str = "/cards/named?exact=Lightning%20Bolt";
const BOLT_ID: &str = "oracleid%3A4457ed35-7c10-48c8-9776-456485fdf070";

fn falso_bolt() -> Falso {
    Falso::default()
        .ok(BOLT_EXATO, "bolt.json")
        .ok("border%3Ablack", "bolt_edicao.json")
        .ok("lang%3Apt", "bolt_pt.json")
}

#[test]
fn bolt_em_portugues_com_edicao_antiga() {
    let f = falso_bolt();
    let c = cliente(&f).carta(&entrada("Lightning Bolt")).unwrap();
    assert_eq!(c.nome, "Lightning Bolt");
    assert_eq!(c.idioma, Idioma::Pt);
    assert_eq!(c.tipo, "Mágica Instantânea");
    assert_eq!(c.texto, "Relâmpago causa 3 pontos de dano a qualquer alvo.");
    assert_eq!(c.custo, "R");
    assert_eq!(c.pt, None);
    assert_eq!(c.set, "lea");
    assert_eq!(
        c.url_imagem,
        "https://cards.scryfall.io/large/front/a/b/bolt-lea.jpg?1"
    );
    assert_eq!(c.corrigida_de, None);

    let urls = f.chamadas();
    assert_eq!(urls.len(), 3);
    assert!(urls[0].ends_with(BOLT_EXATO));
    assert!(urls[1].starts_with("https://api.scryfall.com/cards/search?q="));
    for parte in [
        BOLT_ID,
        "game%3Apaper",
        "-is%3Apromo",
        "-st%3Amemorabilia",
        "-st%3Afunny",
        "border%3Ablack",
        "unique=prints",
        "order=released&dir=asc",
    ] {
        assert!(urls[1].contains(parte), "{parte} em {}", urls[1]);
    }
    assert!(urls[2].contains("include_multilingual=true"));
}

#[test]
fn counterspell_so_em_ingles_cai_para_busca_sem_borda_preta() {
    let f = Falso::default()
        .ok("/cards/named?exact=Counterspell", "counterspell.json")
        .nao("border%3Ablack")
        .ok(
            "oracleid%3A11111111-2222-3333-4444-555555555555%20game",
            "counterspell_edicao.json",
        )
        .nao("lang%3Apt");
    let c = cliente(&f).carta(&entrada("Counterspell")).unwrap();
    assert_eq!(c.idioma, Idioma::En);
    assert_eq!(c.tipo, "Instant");
    assert_eq!(c.texto, "Counter target spell.");
    assert_eq!(c.custo, "UU");
    assert_eq!(c.set, "lea");
    assert_eq!(f.chamadas().len(), 4);
}

#[test]
fn sem_nenhuma_edicao_usa_a_carta_do_passo_1() {
    let f = Falso::default().ok("/cards/named?exact=Counterspell", "counterspell.json");
    let c = cliente(&f).carta(&entrada("Counterspell")).unwrap();
    assert_eq!(c.set, "7ed");
    assert!(c.url_imagem.ends_with("counter.jpg?1"));
    assert_eq!(c.idioma, Idioma::En);
}

#[test]
fn criatura_com_poder_e_resistencia() {
    let f = Falso::default().ok("/cards/named?exact=Goblin%20Lackey", "goblin_lackey.json");
    let c = cliente(&f).carta(&entrada("Goblin Lackey")).unwrap();
    assert_eq!(c.pt.as_deref(), Some("1/1"));
    assert_eq!(c.tipo, "Creature — Goblin");
    assert_eq!(c.custo, "R");
}

#[test]
fn carta_reversivel_usa_a_face_zero() {
    let f = Falso::default()
        .ok("/cards/named?exact=Delver", "reversivel.json")
        .ok("border%3Ablack", "reversivel_edicao.json");
    let c = cliente(&f).carta(&entrada("Delver")).unwrap();
    assert_eq!(c.nome, "Delver of Secrets");
    assert_eq!(c.custo, "U");
    assert_eq!(c.pt.as_deref(), Some("1/1"));
    assert_eq!(c.tipo, "Creature — Human Wizard");
    assert_eq!(
        c.url_imagem,
        "https://cards.scryfall.io/large/front/d/e/delver-isd.jpg?1"
    );
    assert!(f.contar("oracleid%3A33333333-4444-5555-6666-777777777777") >= 1);
}

#[test]
fn exato_404_cai_para_fuzzy_e_marca_correcao() {
    let f = Falso::default()
        .nao("exact=Goblin%20Lakey")
        .ok("fuzzy=Goblin%20Lakey", "goblin_lackey.json");
    let c = cliente(&f).carta(&entrada("Goblin Lakey")).unwrap();
    assert_eq!(c.nome, "Goblin Lackey");
    assert_eq!(c.corrigida_de.as_deref(), Some("Goblin Lakey"));
}

#[test]
fn fuzzy_tambem_404_vira_nao_encontrada() {
    let f = Falso::default();
    let e = cliente(&f).carta(&entrada("Xyzzy")).unwrap_err();
    assert!(matches!(e, ErroCarta::NaoEncontrada(_)), "{e}");
    assert_eq!(f.chamadas().len(), 2);
}

#[test]
fn set_e_numero_vao_direto_e_pulam_a_busca_de_edicao() {
    let f = Falso::default()
        .ok("/cards/lea/161", "bolt.json")
        .ok("lang%3Apt", "bolt_pt.json");
    let e = Entrada {
        set: Some("lea".into()),
        numero: Some("161".into()),
        ..entrada("Lightning Bolt")
    };
    let c = cliente(&f).carta(&e).unwrap();
    assert_eq!(c.set, "lea");
    assert_eq!(c.idioma, Idioma::Pt);
    assert_eq!(f.contar("border"), 0);
    assert_eq!(f.contar("-is%3Apromo"), 0);
    assert_eq!(f.contar("/cards/named"), 0);
}

#[test]
fn http_429_seguido_de_200_funciona() {
    let f = Falso::default().rota(
        "/cards/named?exact=Goblin%20Lackey",
        vec![(429, vec![]), (200, fixture("goblin_lackey.json"))],
    );
    let c = cliente(&f).carta(&entrada("Goblin Lackey")).unwrap();
    assert_eq!(c.nome, "Goblin Lackey");
    assert_eq!(f.contar("exact=Goblin%20Lackey"), 2);
}

#[test]
fn http_500_em_todas_as_tentativas_e_erro() {
    let f = Falso::default().rota("/cards/named", vec![(500, b"boom".to_vec())]);
    let e = cliente(&f).carta(&entrada("Goblin Lackey")).unwrap_err();
    assert!(matches!(e, ErroCarta::Http { status: 500, .. }), "{e}");
    assert_eq!(f.chamadas().len(), 4);
}

#[test]
fn http_429_persistente_vira_erro_de_limite() {
    let f = Falso::default().rota("/cards/named", vec![(429, vec![])]);
    let e = cliente(&f).carta(&entrada("Goblin Lackey")).unwrap_err();
    assert!(matches!(e, ErroCarta::LimiteScryfall), "{e}");
    assert_eq!(f.chamadas().len(), 4);
}

#[test]
fn retry_after_acima_do_teto_desiste_sem_esperar() {
    let f = Falso {
        retry_after: Some(600),
        ..Falso::default()
    }
    .rota("/cards/named", vec![(429, vec![])]);
    let inicio = std::time::Instant::now();
    let e = cliente(&f).carta(&entrada("Goblin Lackey")).unwrap_err();
    assert!(matches!(e, ErroCarta::LimiteScryfall), "{e}");
    assert_eq!(f.chamadas().len(), 1);
    assert!(inicio.elapsed() < std::time::Duration::from_secs(1));
}

#[test]
fn retry_after_e_respeitado_e_cancelavel() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let f = Falso {
        retry_after: Some(60),
        ..Falso::default()
    }
    .rota("/cards/named", vec![(429, vec![])]);
    let cancelar = Arc::new(AtomicBool::new(false));
    let cli = Cliente::novo(f.clone(), Config::sem_esperas()).com_cancelar(cancelar.clone());
    let c2 = cancelar.clone();
    let t = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        c2.store(true, Ordering::SeqCst);
    });
    let inicio = std::time::Instant::now();
    let e = cli.carta(&entrada("Goblin Lackey")).unwrap_err();
    t.join().unwrap();
    let passou = inicio.elapsed();
    assert!(matches!(e, ErroCarta::Cancelado), "{e}");
    assert!(
        passou >= std::time::Duration::from_millis(300),
        "{passou:?}"
    );
    assert!(passou < std::time::Duration::from_secs(2), "{passou:?}");
    assert_eq!(f.chamadas().len(), 1);
}

#[test]
fn intervalo_da_api_separa_chamadas_a_api() {
    let f = falso_bolt();
    let cfg = Config {
        intervalo_api: std::time::Duration::from_millis(150),
        ..Config::sem_esperas()
    };
    let inicio = std::time::Instant::now();
    Cliente::novo(f.clone(), cfg)
        .carta(&entrada("Lightning Bolt"))
        .unwrap();
    let n = f.contar("api.scryfall.com") as u32;
    assert!(n >= 2);
    assert!(inicio.elapsed() >= std::time::Duration::from_millis(150) * (n - 1));
}

#[test]
fn status_inesperado_nao_tem_retry() {
    let f = Falso::default().rota("/cards/named", vec![(403, vec![])]);
    let e = cliente(&f).carta(&entrada("X")).unwrap_err();
    assert!(matches!(e, ErroCarta::Http { status: 403, .. }));
    assert_eq!(f.chamadas().len(), 1);
}

#[test]
fn url_de_imagem_em_outro_host_e_proibida() {
    let f = Falso::default().ok("/cards/named?exact=Mal", "host_proibido.json");
    let cli = cliente(&f);
    let c = cli.carta(&entrada("Mal")).unwrap();
    assert_eq!(c.url_imagem, "https://evil.example.com/large/x.jpg");
    let antes = f.chamadas().len();
    let e = cli.imagem(&c).unwrap_err();
    assert!(matches!(e, ErroCarta::HostProibido(_)), "{e}");
    assert_eq!(f.chamadas().len(), antes, "não pode ter feito requisição");
}

#[test]
fn json_malformado_da_erro_com_contexto() {
    let f = Falso::default().rota("/cards/named", vec![(200, fixture("malformado.json"))]);
    let e = cliente(&f).carta(&entrada("Quebrada")).unwrap_err();
    assert!(matches!(e, ErroCarta::Json { .. }), "{e}");
    assert!(e.to_string().contains("/cards/named?exact=Quebrada"));
}

#[test]
fn corpo_acima_do_limite_e_erro() {
    let f = Falso::default().rota("/cards/named", vec![(200, vec![b' '; 2 * 1024 * 1024 + 1])]);
    let e = cliente(&f).carta(&entrada("Grande")).unwrap_err();
    assert!(
        matches!(e, ErroCarta::Rede(ErroRede::LimiteExcedido(_))),
        "{e}"
    );
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(w, h)
        .write_to(&mut buf, image::ImageFormat::Png)
        .unwrap();
    buf.into_inner()
}

#[test]
fn imagem_baixa_do_host_de_imagens() {
    let img = png(4, 4);
    let f = falso_bolt().rota("cards.scryfall.io/", vec![(200, img.clone())]);
    let cli = cliente(&f);
    let c = cli.carta(&entrada("Lightning Bolt")).unwrap();
    assert_eq!(cli.imagem(&c).unwrap(), img);
}

#[test]
fn carta_split_junta_texto_das_duas_faces() {
    let f = Falso::default().ok("/cards/named?exact=Fire%20%2F%2F%20Ice", "fire_ice.json");
    let c = cliente(&f).carta(&entrada("Fire // Ice")).unwrap();
    assert_eq!(c.nome, "Fire // Ice");
    assert_eq!(c.tipo, "Instant // Instant");
    assert_eq!(c.custo, "1R // 1U");
    assert_eq!(
        c.texto,
        "Fire: Fire deals 2 damage divided as you choose among one or two targets.\n\nIce: Tap target permanent.\nDraw a card."
    );
    assert_eq!(c.pt, None);
    assert_eq!(c.idioma, Idioma::En);
}

#[test]
fn carta_split_em_portugues_usa_printed_text_das_faces() {
    let f = Falso::default()
        .ok("/cards/named?exact=Fire%20%2F%2F%20Ice", "fire_ice.json")
        .ok("lang%3Apt", "fire_ice_pt.json");
    let c = cliente(&f).carta(&entrada("Fire // Ice")).unwrap();
    assert_eq!(c.idioma, Idioma::Pt);
    assert_eq!(c.tipo, "Mágica Instantânea // Mágica Instantânea");
    assert!(c.texto.contains("Fire: Fogo causa 2 pontos"), "{}", c.texto);
    assert!(
        c.texto.contains("\n\nIce: Vire um permanente"),
        "{}",
        c.texto
    );
}

#[test]
fn so_tipo_em_portugues_fica_tudo_em_ingles() {
    let f = Falso::default()
        .ok(BOLT_EXATO, "bolt.json")
        .ok("lang%3Apt", "bolt_pt_so_tipo.json");
    let c = cliente(&f).carta(&entrada("Lightning Bolt")).unwrap();
    assert_eq!(c.idioma, Idioma::En);
    assert_eq!(c.tipo, "Instant");
    assert_eq!(c.texto, "Lightning Bolt deals 3 damage to any target.");
}

#[test]
fn resposta_200_que_nao_e_imagem_vira_erro_e_nao_entra_no_cache() {
    let t = Temp::novo();
    let f = falso_bolt().rota(
        "cards.scryfall.io/",
        vec![(200, b"<html>oops</html>".to_vec())],
    );
    let cli = Cliente::novo(f.clone(), config_cache(&t));
    let c = cli.carta(&entrada("Lightning Bolt")).unwrap();
    let e = cli.imagem(&c).unwrap_err();
    assert!(matches!(e, ErroCarta::Dados(_)), "{e}");
    let n = std::fs::read_dir(t.0.join("cache/img")).map_or(0, Iterator::count);
    assert_eq!(n, 0);
}

#[test]
fn imagem_acima_de_4096_px_e_recusada() {
    let f = falso_bolt().rota("cards.scryfall.io/", vec![(200, png(4097, 1))]);
    let cli = cliente(&f);
    let c = cli.carta(&entrada("Lightning Bolt")).unwrap();
    assert!(matches!(cli.imagem(&c), Err(ErroCarta::Dados(_))));
}

#[test]
fn cache_de_imagem_com_lixo_e_apagado_e_baixa_de_novo() {
    let t = Temp::novo();
    let img = png(3, 3);
    let f = falso_bolt().rota("cards.scryfall.io/", vec![(200, img.clone())]);
    let cli = Cliente::novo(f.clone(), config_cache(&t));
    let c = cli.carta(&entrada("Lightning Bolt")).unwrap();
    let arq =
        t.0.join("cache/img")
            .join(format!("{}.jpg", hash_fnv1a(&c.url_imagem)));
    std::fs::create_dir_all(arq.parent().unwrap()).unwrap();
    std::fs::write(&arq, b"lixo").unwrap();
    assert_eq!(cli.imagem(&c).unwrap(), img);
    assert_eq!(f.contar("cards.scryfall.io/"), 1);
    assert_eq!(std::fs::read(&arq).unwrap(), img);
}

struct Temp(PathBuf, #[allow(dead_code)] tempfile::TempDir);

impl Temp {
    fn novo() -> Self {
        let d = tempfile::Builder::new()
            .prefix("mtg-card-image-teste-")
            .tempdir()
            .unwrap();
        Temp(d.path().to_path_buf(), d)
    }
}

fn config_cache(t: &Temp) -> Config {
    Config {
        cache: Some(t.0.join("cache")),
        ..Config::sem_esperas()
    }
}

#[test]
fn cache_em_disco_evita_novas_requisicoes() {
    let t = Temp::novo();
    let f1 = falso_bolt().rota("cards.scryfall.io/", vec![(200, png(2, 2))]);
    let cli1 = Cliente::novo(f1.clone(), config_cache(&t));
    let c = cli1.carta(&entrada("Lightning Bolt")).unwrap();
    cli1.imagem(&c).unwrap();
    assert_eq!(cli1.acertos_cache(), 0);
    assert_eq!(f1.chamadas().len(), 4);

    let url = "https://api.scryfall.com/cards/named?exact=Lightning%20Bolt";
    let arq =
        t.0.join("cache/json")
            .join(format!("{}.json", hash_fnv1a(url)));
    assert!(arq.is_file());
    let img =
        t.0.join("cache/img")
            .join(format!("{}.jpg", hash_fnv1a(&c.url_imagem)));
    assert!(img.is_file());

    let f2 = Falso::default();
    let cli2 = Cliente::novo(f2.clone(), config_cache(&t));
    let c2 = cli2.carta(&entrada("Lightning Bolt")).unwrap();
    assert_eq!(cli2.imagem(&c2).unwrap(), png(2, 2));
    assert_eq!(c2, c);
    assert_eq!(f2.chamadas().len(), 0);
    assert_eq!(cli2.acertos_cache(), 4);
}

#[test]
fn nao_cacheia_respostas_que_nao_sao_200() {
    let t = Temp::novo();
    let f = Falso::default();
    let cli = Cliente::novo(f.clone(), config_cache(&t));
    assert!(cli.carta(&entrada("Nada")).is_err());
    let json = t.0.join("cache/json");
    let n = std::fs::read_dir(&json).map_or(0, Iterator::count);
    assert_eq!(n, 0);
}

#[cfg(unix)]
#[test]
fn cache_nao_segue_symlink() {
    let t = Temp::novo();
    let alvo = t.0.join("alvo-sensivel.txt");
    std::fs::write(&alvo, b"intacto").unwrap();
    let url = "https://api.scryfall.com/cards/named?exact=Goblin%20Lackey";
    let json = t.0.join("cache/json");
    std::fs::create_dir_all(&json).unwrap();
    let arq = json.join(format!("{}.json", hash_fnv1a(url)));
    std::os::unix::fs::symlink(&alvo, &arq).unwrap();

    let f = Falso::default().ok("exact=Goblin%20Lackey", "goblin_lackey.json");
    let cli = Cliente::novo(f.clone(), config_cache(&t));
    let c = cli.carta(&entrada("Goblin Lackey")).unwrap();
    assert_eq!(c.nome, "Goblin Lackey");
    assert_eq!(
        cli.acertos_cache(),
        0,
        "symlink não pode ser lido como cache"
    );
    assert_eq!(std::fs::read(&alvo).unwrap(), b"intacto");
    let meta = std::fs::symlink_metadata(&arq).unwrap();
    assert!(meta.is_file() && !meta.file_type().is_symlink());
}

fn servidor(corpo: Vec<u8>) -> (String, std::thread::JoinHandle<String>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/x", l.local_addr().unwrap());
    let h = std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut req = Vec::new();
        let mut buf = [0u8; 1024];
        while !req.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = s.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            req.extend_from_slice(&buf[..n]);
        }
        let cab = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            corpo.len()
        );
        let _ = s.write_all(cab.as_bytes());
        let _ = s.write_all(&corpo);
        String::from_utf8_lossy(&req).into_owned()
    });
    (url, h)
}

#[test]
fn transporte_real_envia_cabecalhos_e_respeita_limite() {
    let (url, h) = servidor(b"ola".to_vec());
    let r = TransporteUreq::novo().get(&url, 10).unwrap();
    assert_eq!((r.status, r.corpo.as_slice()), (200, &b"ola"[..]));
    let req = h.join().unwrap().to_ascii_lowercase();
    assert!(req.contains(&format!(
        "user-agent: mtg-card-image/{}",
        env!("CARGO_PKG_VERSION")
    )));
    assert!(req.contains("accept: application/json;q=0.9,*/*;q=0.8"));

    let (url, h) = servidor(vec![b'a'; 5000]);
    let e = TransporteUreq::novo().get(&url, 100).unwrap_err();
    assert!(matches!(e, ErroRede::LimiteExcedido(100)), "{e}");
    let _ = h.join();
}
