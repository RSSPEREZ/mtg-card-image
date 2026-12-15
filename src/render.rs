//! Desenho da imagem de cada carta no layout do template (1600x950).

use std::io::Cursor;

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use image::imageops::FilterType;
use image::{ImageFormat, ImageReader, Limits, Rgb, RgbImage};
use thiserror::Error;

use crate::scryfall::Carta;

pub const LARGURA: u32 = 1600;
pub const ALTURA: u32 = 950;

const CAIXA_X: u32 = 66;
const CAIXA_Y: u32 = 118;
const CAIXA_W: u32 = 506;
const CAIXA_H: u32 = 730;
const MAX_LADO_ARTE: u32 = 4096;
const MAX_ALLOC_ARTE: u64 = 64 * 1024 * 1024;

const COL_ESQ_X: f32 = 736.0;
const COL_ESQ_W: f32 = 360.0;
const COL_DIR_X: f32 = 1138.0;
const COL_DIR_W: f32 = 400.0;
const LINHA1_Y: f32 = 250.0;
const LINHA2_Y: f32 = 375.0;
const FOLGA_TIPO: f32 = 40.0;
const LIMITE_Y: f32 = 880.0;
const PX_CORPO_MAX: u32 = 17;
const PX_CORPO_MIN: u32 = 12;
const ENTRELINHA: f32 = 1.35;

const BRANCO: Rgb<u8> = Rgb([255, 255, 255]);
const CLARO: Rgb<u8> = Rgb([0xE6, 0xE6, 0xE6]);
const CINZA: Rgb<u8> = Rgb([0x8A, 0x8A, 0x8A]);

const LEGAL: &str = "Conteúdo de fã não oficial, permitido pela Fan Content Policy. Não aprovado/endossado pela Wizards. Partes dos materiais usados são propriedade da Wizards of the Coast. ©Wizards of the Coast LLC.";
const CREDITO: &str = "Imagens e dados: Scryfall";

static REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
static SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");

#[derive(Debug, Error)]
pub enum ErroRender {
    #[error("fonte embutida inválida: {0}")]
    Fonte(String),
    #[error("imagem da carta não é JPEG nem PNG")]
    Formato,
    #[error("imagem da carta passa dos limites (4096x4096, 64 MiB de memória)")]
    Limite,
    #[error("imagem da carta ilegível: {0}")]
    Decodificar(String),
}

pub struct Fontes {
    pub regular: FontRef<'static>,
    pub semibold: FontRef<'static>,
}

pub fn fontes() -> Result<Fontes, ErroRender> {
    let carregar =
        |b: &'static [u8]| FontRef::try_from_slice(b).map_err(|e| ErroRender::Fonte(e.to_string()));
    Ok(Fontes {
        regular: carregar(REGULAR)?,
        semibold: carregar(SEMIBOLD)?,
    })
}

pub struct Desenho {
    pub imagem: RgbImage,
    pub avisos: Vec<String>,
}

/// Largura em pixels de `s` na fonte e tamanho dados.
pub fn largura(fonte: &FontRef<'_>, px: f32, s: &str) -> f32 {
    let sc = fonte.as_scaled(PxScale::from(px));
    let mut w = 0.0;
    let mut anterior = None;
    for c in s.chars() {
        let id = sc.glyph_id(c);
        if let Some(a) = anterior {
            w += sc.kern(a, id);
        }
        w += sc.h_advance(id);
        anterior = Some(id);
    }
    w
}

/// Quebra por palavras preservando `\n`; palavra maior que a largura é quebrada por caractere.
/// Todo caractere vai para alguma linha, mesmo que sozinho passe da largura.
pub fn quebrar(texto: &str, fonte: &FontRef<'_>, px: f32, largura_max: f32) -> Vec<String> {
    if texto.is_empty() {
        return Vec::new();
    }
    let cabe = |s: &str| largura(fonte, px, s) <= largura_max;
    let mut saida = Vec::new();
    for paragrafo in texto.split('\n') {
        let mut atual = String::new();
        for palavra in paragrafo.split_whitespace() {
            if !atual.is_empty() {
                let candidata = format!("{atual} {palavra}");
                if cabe(&candidata) {
                    atual = candidata;
                    continue;
                }
                saida.push(std::mem::take(&mut atual));
            }
            if cabe(palavra) {
                atual = palavra.to_string();
                continue;
            }
            for c in palavra.chars() {
                let mut candidata = atual.clone();
                candidata.push(c);
                if !atual.is_empty() && !cabe(&candidata) {
                    saida.push(std::mem::replace(&mut atual, c.to_string()));
                } else {
                    atual = candidata;
                }
            }
        }
        saida.push(atual);
    }
    saida
}

fn cortar(fonte: &FontRef<'_>, px: f32, linha: &str, largura_max: f32) -> String {
    let mut s = linha.trim_end().to_string();
    while !s.is_empty() && largura(fonte, px, &format!("{s}…")) > largura_max {
        s.pop();
    }
    s.push('…');
    s
}

/// Encolhe de `max` até `min` px; se ainda passar, corta com reticências.
fn ajustar(
    fonte: &FontRef<'_>,
    max: u32,
    min: u32,
    largura_max: f32,
    texto: &str,
) -> (f32, String) {
    for px in (min..=max).rev() {
        if largura(fonte, px as f32, texto) <= largura_max {
            return (px as f32, texto.to_string());
        }
    }
    let px = min as f32;
    (px, cortar(fonte, px, texto, largura_max))
}

fn misturar(img: &mut RgbImage, x: i64, y: i64, cor: Rgb<u8>, cobertura: f32) {
    if x < 0 || y < 0 || x >= i64::from(img.width()) || y >= i64::from(img.height()) {
        return;
    }
    let c = cobertura.clamp(0.0, 1.0);
    let p = img.get_pixel_mut(x as u32, y as u32);
    for i in 0..3 {
        let fundo = f32::from(p.0[i]);
        let frente = f32::from(cor.0[i]);
        p.0[i] = (fundo + (frente - fundo) * c).round().clamp(0.0, 255.0) as u8;
    }
}

/// Desenha `texto` com a linha de base em `base`; devolve a largura desenhada.
fn texto_em(
    img: &mut RgbImage,
    fonte: &FontRef<'_>,
    px: f32,
    x: f32,
    base: f32,
    texto: &str,
    cor: Rgb<u8>,
) -> f32 {
    let sc = fonte.as_scaled(PxScale::from(px));
    let mut cx = x;
    let mut anterior = None;
    for c in texto.chars() {
        let id = sc.glyph_id(c);
        if let Some(a) = anterior {
            cx += sc.kern(a, id);
        }
        let glifo = id.with_scale_and_position(PxScale::from(px), point(cx, base));
        if let Some(contorno) = fonte.outline_glyph(glifo) {
            let b = contorno.px_bounds();
            let (bx, by) = (b.min.x as i64, b.min.y as i64);
            contorno.draw(|gx, gy, cob| {
                misturar(img, bx + i64::from(gx), by + i64::from(gy), cor, cob);
            });
        }
        cx += sc.h_advance(id);
        anterior = Some(id);
    }
    cx - x
}

fn centralizado(
    img: &mut RgbImage,
    fonte: &FontRef<'_>,
    px: f32,
    centro: f32,
    base: f32,
    texto: &str,
    cor: Rgb<u8>,
) {
    let w = largura(fonte, px, texto);
    texto_em(img, fonte, px, centro - w / 2.0, base, texto, cor);
}

fn decodificar(arte: &[u8]) -> Result<RgbImage, ErroRender> {
    let mut leitor = ImageReader::new(Cursor::new(arte))
        .with_guessed_format()
        .map_err(|e| ErroRender::Decodificar(e.to_string()))?;
    match leitor.format() {
        Some(ImageFormat::Jpeg | ImageFormat::Png) => {}
        _ => return Err(ErroRender::Formato),
    }
    let mut limites = Limits::default();
    limites.max_image_width = Some(MAX_LADO_ARTE);
    limites.max_image_height = Some(MAX_LADO_ARTE);
    limites.max_alloc = Some(MAX_ALLOC_ARTE);
    leitor.limits(limites);
    leitor.decode().map(|i| i.to_rgb8()).map_err(|e| match e {
        image::ImageError::Limits(_) => ErroRender::Limite,
        outro => ErroRender::Decodificar(outro.to_string()),
    })
}

fn claro_de_fundo(p: &Rgb<u8>) -> bool {
    let [r, g, b] = p.0;
    let (min, max) = (r.min(g).min(b), r.max(g).max(b));
    min >= 200 && max - min <= 40
}

/// Pinta de preto o fundo claro que scans antigos deixam nos cantos (flood fill em 4-vizinhança
/// a partir de cada canto, dentro de uma caixa de 12% da largura).
fn escurecer_cantos(img: &mut RgbImage) {
    let (w, h) = img.dimensions();
    let lado = ((w as f32 * 0.12).round() as u32).max(1);
    let (cw, ch) = (lado.min(w), lado.min(h));
    for (cx, cy) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
        let x0 = if cx == 0 { 0 } else { w - cw };
        let y0 = if cy == 0 { 0 } else { h - ch };
        let dentro = |x: u32, y: u32| x >= x0 && x < x0 + cw && y >= y0 && y < y0 + ch;
        let mut pilha = vec![(cx, cy)];
        while let Some((x, y)) = pilha.pop() {
            if !dentro(x, y) || !claro_de_fundo(img.get_pixel(x, y)) {
                continue;
            }
            img.put_pixel(x, y, Rgb([0, 0, 0]));
            if x > 0 {
                pilha.push((x - 1, y));
            }
            if y > 0 {
                pilha.push((x, y - 1));
            }
            pilha.push((x + 1, y));
            pilha.push((x, y + 1));
        }
    }
}

fn desenhar_carta(canvas: &mut RgbImage, arte: &RgbImage) {
    let (w, h) = arte.dimensions();
    let escala = (CAIXA_W as f32 / w as f32).min(CAIXA_H as f32 / h as f32);
    let nw = ((w as f32 * escala).round() as u32).clamp(1, CAIXA_W);
    let nh = ((h as f32 * escala).round() as u32).clamp(1, CAIXA_H);
    let mut pequena = image::imageops::resize(arte, nw, nh, FilterType::Lanczos3);
    escurecer_cantos(&mut pequena);
    let ox = CAIXA_X + (CAIXA_W - nw) / 2;
    let oy = CAIXA_Y + (CAIXA_H - nh) / 2;
    let raio = (nw as f32 * 0.042).max(1.0);
    for (x, y, p) in pequena.enumerate_pixels() {
        let dx = (raio - (x as f32 + 0.5)).max((x as f32 + 0.5) - (nw as f32 - raio));
        let dy = (raio - (y as f32 + 0.5)).max((y as f32 + 0.5) - (nh as f32 - raio));
        let cobertura = if dx > 0.0 && dy > 0.0 {
            (raio - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0)
        } else {
            1.0
        };
        misturar(canvas, i64::from(ox + x), i64::from(oy + y), *p, cobertura);
    }
}

struct Corpo {
    px: f32,
    altura_linha: f32,
    y2: f32,
    tipo: Vec<String>,
    custo: Vec<String>,
    texto: Vec<String>,
    pt: Vec<String>,
}

fn disposicao(f: &Fontes, carta: &Carta, px: u32) -> Corpo {
    let px = px as f32;
    let altura_linha = px * ENTRELINHA;
    let esq = COL_ESQ_W - 6.0;
    let dir = COL_DIR_W - 6.0;
    let tipo = quebrar(&format!("TIPO: {}", carta.tipo), &f.regular, px, esq);
    let custo_valor = if carta.custo.is_empty() {
        "—"
    } else {
        &carta.custo
    };
    let custo = quebrar(&format!("CUSTO: {custo_valor}"), &f.regular, px, dir);
    let y2 = LINHA2_Y.max(LINHA1_Y + tipo.len() as f32 * altura_linha + FOLGA_TIPO);
    let texto = quebrar(&format!("TEXTO:\n{}", carta.texto), &f.regular, px, esq);
    let pt = carta
        .pt
        .as_ref()
        .map(|v| quebrar(&format!("P/T: {v}"), &f.regular, px, dir))
        .unwrap_or_default();
    Corpo {
        px,
        altura_linha,
        y2,
        tipo,
        custo,
        texto,
        pt,
    }
}

fn bloco(
    img: &mut RgbImage,
    f: &Fontes,
    c: &Corpo,
    x: f32,
    topo: f32,
    rotulo: &str,
    linhas: &[String],
) {
    let ascent = f.regular.as_scaled(PxScale::from(c.px)).ascent();
    for (i, linha) in linhas.iter().enumerate() {
        let base = topo + ascent + i as f32 * c.altura_linha;
        match linha.strip_prefix(rotulo) {
            Some(resto) if i == 0 => {
                let w = texto_em(img, &f.semibold, c.px, x, base, rotulo, CLARO);
                texto_em(img, &f.regular, c.px, x + w, base, resto, CLARO);
            }
            _ => {
                texto_em(img, &f.regular, c.px, x, base, linha, CLARO);
            }
        }
    }
}

/// Desenha a imagem final de uma carta. O título vem de fora (um por lista).
pub fn desenhar(titulo: &str, carta: &Carta, arte: &[u8]) -> Result<Desenho, ErroRender> {
    let f = fontes()?;
    let arte = decodificar(arte)?;
    let mut avisos = Vec::new();
    let mut img = RgbImage::from_pixel(LARGURA, ALTURA, Rgb([0, 0, 0]));

    let (px, t) = ajustar(&f.semibold, 30, 18, 1500.0, titulo);
    centralizado(&mut img, &f.semibold, px, 800.0, 72.0, &t, BRANCO);

    desenhar_carta(&mut img, &arte);

    let (px, nome) = ajustar(&f.semibold, 32, 18, 760.0, &carta.nome);
    let asc = f.semibold.as_scaled(PxScale::from(px)).ascent();
    centralizado(
        &mut img,
        &f.semibold,
        px,
        1100.0,
        140.0 + asc,
        &nome,
        BRANCO,
    );

    let mut corpo = disposicao(&f, carta, PX_CORPO_MAX);
    for px in (PX_CORPO_MIN..PX_CORPO_MAX).rev() {
        let cabe = corpo.y2 + corpo.texto.len() as f32 * corpo.altura_linha <= LIMITE_Y;
        if cabe {
            break;
        }
        corpo = disposicao(&f, carta, px);
    }
    let maximo = ((LIMITE_Y - corpo.y2) / corpo.altura_linha)
        .floor()
        .max(1.0) as usize;
    if corpo.texto.len() > maximo {
        corpo.texto.truncate(maximo);
        if let Some(ultima) = corpo.texto.last_mut() {
            *ultima = cortar(&f.regular, corpo.px, ultima, COL_ESQ_W - 6.0);
        }
        avisos.push(format!(
            "texto cortado: não coube em {PX_CORPO_MIN}px na área da carta"
        ));
    }

    bloco(
        &mut img,
        &f,
        &corpo,
        COL_ESQ_X,
        LINHA1_Y,
        "TIPO:",
        &corpo.tipo,
    );
    bloco(
        &mut img,
        &f,
        &corpo,
        COL_DIR_X,
        LINHA1_Y,
        "CUSTO:",
        &corpo.custo,
    );
    bloco(
        &mut img,
        &f,
        &corpo,
        COL_ESQ_X,
        corpo.y2,
        "TEXTO:",
        &corpo.texto,
    );
    bloco(&mut img, &f, &corpo, COL_DIR_X, corpo.y2, "P/T:", &corpo.pt);

    let (px, legal) = ajustar(&f.regular, 11, 8, 1500.0, LEGAL);
    centralizado(&mut img, &f.regular, px, 800.0, 925.0, &legal, CINZA);
    centralizado(&mut img, &f.regular, 11.0, 800.0, 940.0, CREDITO, CINZA);

    Ok(Desenho {
        imagem: img,
        avisos,
    })
}
