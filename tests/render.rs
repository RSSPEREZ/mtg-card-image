//! Testes do desenho da carta (sem rede).

use image::{ImageFormat, Rgb, RgbImage};
use mtg_card_image::render::{desenhar, fontes, largura, quebrar, ErroRender};
use mtg_card_image::scryfall::{Carta, Idioma};
use proptest::prelude::*;
use std::io::Cursor;

fn carta(texto: &str) -> Carta {
    Carta {
        nome: "Lightning Bolt".into(),
        tipo: "Mágica instantânea".into(),
        texto: texto.into(),
        custo: "{R}".into(),
        pt: Some("1/1".into()),
        idioma: Idioma::Pt,
        url_imagem: String::new(),
        set: "lea".into(),
        corrigida_de: None,
    }
}

fn png_solido(w: u32, h: u32) -> Vec<u8> {
    let img = RgbImage::from_pixel(w, h, Rgb([200, 30, 30]));
    let mut buf = Vec::new();
    img.write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
        .unwrap();
    buf
}

fn crc32(dados: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in dados {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn png_so_cabecalho(w: u32, h: u32) -> Vec<u8> {
    let mut ihdr = b"IHDR".to_vec();
    ihdr.extend(w.to_be_bytes());
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    png.extend(13u32.to_be_bytes());
    png.extend(&ihdr);
    png.extend(crc32(&ihdr).to_be_bytes());
    png
}

#[test]
fn imagem_tem_tamanho_do_template_e_fundo_groselha() {
    let d = desenhar("Lista", &carta("Causa 3 de dano."), &png_solido(300, 420)).unwrap();
    assert_eq!(d.imagem.dimensions(), (1920, 1080));
    // Degradê começa no Groselha Original #DA094B.
    let [r, g, b] = d.imagem.get_pixel(10, 0).0;
    assert!(r.abs_diff(0xDA) <= 2 && g.abs_diff(0x09) <= 2 && b.abs_diff(0x4B) <= 2);
    let [r2, ..] = d.imagem.get_pixel(10, 949).0;
    assert!(r2 < r, "fundo escurece para baixo");
    assert!(d.avisos.is_empty());
}

#[test]
fn centro_da_area_da_carta_nao_e_preto() {
    let d = desenhar("Lista", &carta("x"), &png_solido(300, 420)).unwrap();
    let c = d.imagem.get_pixel(60 + 280, 112 + 375).0;
    assert!(c[0] > 190 && c[1] < 40 && c[2] < 40, "{c:?}");
}

#[test]
fn canto_da_carta_fica_arredondado() {
    // 506x730 vira 520x750 na caixa (60,112,560,750): canto em (80,112).
    let d = desenhar("Lista", &carta("x"), &png_solido(506, 730)).unwrap();
    assert_eq!(d.imagem.get_pixel(80, 112).0, d.imagem.get_pixel(50, 112).0);
    assert_ne!(
        d.imagem.get_pixel(80 + 260, 112 + 375).0,
        d.imagem.get_pixel(50, 112).0
    );
}

#[test]
fn arte_invalida_da_erro() {
    let e = desenhar("L", &carta("x"), b"isto nao e imagem")
        .err()
        .unwrap();
    assert!(matches!(
        e,
        ErroRender::Formato | ErroRender::Decodificar(_)
    ));
}

#[test]
fn formato_fora_de_jpeg_png_e_recusado() {
    let buf = b"GIF89a\x01\x00\x01\x00\x00\x00\x00;".to_vec();
    assert!(matches!(
        desenhar("L", &carta("x"), &buf).err().unwrap(),
        ErroRender::Formato
    ));
}

#[test]
fn imagem_declarada_gigante_estoura_limite() {
    let e = desenhar("L", &carta("x"), &png_so_cabecalho(10_000, 10_000))
        .err()
        .unwrap();
    assert!(matches!(e, ErroRender::Limite), "{e:?}");
}

#[test]
fn texto_enorme_gera_aviso_de_corte() {
    let texto = "palavra ".repeat(2000);
    let d = desenhar("L", &carta(&texto), &png_solido(100, 140)).unwrap();
    assert!(
        d.avisos.iter().any(|a| a.contains("cortado")),
        "{:?}",
        d.avisos
    );
}

#[test]
fn titulo_e_nome_gigantes_nao_estouram() {
    let mut c = carta("x");
    c.nome = "N".repeat(500);
    let d = desenhar(&"T".repeat(500), &c, &png_solido(100, 140)).unwrap();
    assert_eq!(d.imagem.dimensions(), (1920, 1080));
}

#[test]
fn quebrar_respeita_largura_e_preserva_paragrafos() {
    let f = fontes().unwrap();
    let texto =
        "Causa 3 de dano a qualquer alvo.\nSegundo parágrafo bem comprido com várias palavras";
    let linhas = quebrar(texto, &f.regular, 17.0, 200.0);
    assert!(linhas.len() >= 4);
    assert!(linhas.iter().all(|l| largura(&f.regular, 17.0, l) <= 200.0));
    assert_eq!(linhas[0].chars().next(), Some('C'));
}

#[test]
fn quebrar_vazio_e_palavra_gigante() {
    let f = fontes().unwrap();
    assert!(quebrar("", &f.regular, 17.0, 200.0).is_empty());
    let linhas = quebrar(&"W".repeat(100), &f.regular, 17.0, 200.0);
    assert!(linhas.len() > 1);
    assert!(linhas.iter().all(|l| largura(&f.regular, 17.0, l) <= 200.0));
}

proptest! {
    #[test]
    fn quebrar_nunca_panica(texto in "\\PC{0,300}", px in 8.0f32..40.0, larg in 0.0f32..500.0) {
        let f = fontes().unwrap();
        let _ = quebrar(&texto, &f.regular, px, larg);
    }

    #[test]
    fn quebrar_cabe_na_largura(texto in "[a-zA-Z0-9 \\n.,]{0,300}", larg in 80.0f32..500.0) {
        let f = fontes().unwrap();
        for l in quebrar(&texto, &f.regular, 17.0, larg) {
            prop_assert!(largura(&f.regular, 17.0, &l) <= larg);
        }
    }
}

fn png_com_cantos(w: u32, h: u32, lado: u32, canto: Rgb<u8>) -> Vec<u8> {
    let mut img = RgbImage::from_pixel(w, h, Rgb([200, 30, 30]));
    for y in 0..h {
        for x in 0..w {
            if (x < lado || x >= w - lado) && (y < lado || y >= h - lado) {
                img.put_pixel(x, y, canto);
            }
        }
    }
    let mut buf = Vec::new();
    img.write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
        .unwrap();
    buf
}

// Arte 488x680 vira 612x853 centrada na caixa (68,127,636,853): offset x = 12.
const CAIXA_X: u32 = 68 + 12;
const ARTE_Y: u32 = 127;
const ARTE_W: u32 = 612;
const ARTE_H: u32 = 853;

#[test]
fn cantos_brancos_viram_pretos_e_centro_continua() {
    let d = desenhar(
        "L",
        &carta("x"),
        &png_com_cantos(488, 680, 30, Rgb([255, 255, 255])),
    )
    .unwrap();
    let (cx, cy) = (CAIXA_X + ARTE_W / 2, ARTE_Y + ARTE_H / 2);
    for (x, y) in [
        (CAIXA_X + 15, ARTE_Y + 15),
        (CAIXA_X + ARTE_W - 16, ARTE_Y + 15),
        (CAIXA_X + 15, ARTE_Y + ARTE_H - 16),
        (CAIXA_X + ARTE_W - 16, ARTE_Y + ARTE_H - 16),
    ] {
        assert_eq!(d.imagem.get_pixel(x, y).0, [0, 0, 0], "canto {x},{y}");
    }
    let c = d.imagem.get_pixel(cx, cy).0;
    assert!(c[0] > 190 && c[1] < 40 && c[2] < 40, "{c:?}");
}

#[test]
fn cantos_escuros_ficam_como_antes() {
    let d = desenhar(
        "L",
        &carta("x"),
        &png_com_cantos(488, 680, 30, Rgb([20, 20, 20])),
    )
    .unwrap();
    let p = d.imagem.get_pixel(CAIXA_X + 15, ARTE_Y + 15).0;
    assert!(p.iter().all(|&v| (15..=25).contains(&v)), "{p:?}");
}

#[test]
fn arte_sem_cantos_claros_nao_muda() {
    let d = desenhar("L", &carta("x"), &png_solido(488, 680)).unwrap();
    let p = d.imagem.get_pixel(CAIXA_X + 15, ARTE_Y + 15).0;
    assert!(p[0] > 190 && p[1] < 40, "{p:?}");
}
