//! Desenho da imagem de cada carta no layout do template (1920x1080).

use std::io::Cursor;

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use image::imageops::FilterType;
use image::{ImageFormat, ImageReader, Limits, Rgb, RgbImage};
use thiserror::Error;

use crate::scryfall::Carta;

pub const LARGURA: u32 = 1920;
pub const ALTURA: u32 = 1080;

const CAIXA_X: u32 = 68;
const CAIXA_Y: u32 = 127;
const CAIXA_W: u32 = 636;
const CAIXA_H: u32 = 853;
const MAX_LADO_ARTE: u32 = 4096;
const MAX_ALLOC_ARTE: u64 = 64 * 1024 * 1024;

const PAINEL_X: f32 = 784.0;
const PAINEL_W: f32 = 1068.0;
const COL_ESQ_X: f32 = PAINEL_X;
const COL_ESQ_W: f32 = 691.0;
const COL_DIR_X: f32 = 1513.0;
const COL_DIR_W: f32 = 339.0;
const NOME_Y: f32 = 134.0;
const LINHA1_Y: f32 = 268.0;
const LINHA2_Y: f32 = 398.0;
const FOLGA_TIPO: f32 = 41.0;
const LIMITE_Y: f32 = 980.0;
/// Texto curto cresce até aqui para ocupar o painel; o nome (66 px) continua maior.
const PX_CORPO_MAX: u32 = 59;
/// Teto dos rótulos e de TIPO/CUSTO/P/T, que não crescem com o texto.
const PX_CAB_MAX: f32 = 41.0;
const PX_CORPO_MIN: u32 = 25;
const ENTRELINHA: f32 = 1.35;

const GROSELHA: Rgb<u8> = Rgb([0xDA, 0x09, 0x4B]);
const FAISCA: Rgb<u8> = Rgb([0xED, 0xBA, 0x00]);
const BRANCO: Rgb<u8> = Rgb([0xFE, 0xFE, 0xFE]);

/// Cores da imagem (Groselha Crew).
struct Tema {
    fundo_topo: Rgb<u8>,
    fundo_base: Rgb<u8>,
    texto: Rgb<u8>,
    rotulo: Rgb<u8>,
    rodape: Rgb<u8>,
}

fn tema() -> Tema {
    Tema {
        fundo_topo: GROSELHA,
        fundo_base: Rgb([0x7A, 0x06, 0x31]),
        texto: BRANCO,
        rotulo: BRANCO,
        rodape: BRANCO,
    }
}

fn retangulo(img: &mut RgbImage, x: u32, y: u32, w: u32, h: u32, cor: Rgb<u8>) {
    for yy in y..(y + h).min(img.height()) {
        for xx in x..(x + w).min(img.width()) {
            img.put_pixel(xx, yy, cor);
        }
    }
}

fn degrade_vertical(img: &mut RgbImage, de: Rgb<u8>, ate: Rgb<u8>) {
    let h = img.height();
    for y in 0..h {
        let t = y as f32 / (h - 1) as f32;
        let mut c = [0u8; 3];
        for i in 0..3 {
            c[i] =
                (f32::from(de.0[i]) + (f32::from(ate.0[i]) - f32::from(de.0[i])) * t).round() as u8;
        }
        for x in 0..img.width() {
            img.put_pixel(x, y, Rgb(c));
        }
    }
}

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
    px_cab: f32,
    altura_cab: f32,
    topo_pt: f32,
    y2: f32,
    topo_texto: f32,
    tipo: Vec<String>,
    custo: Vec<String>,
    texto: Vec<String>,
    pt: Vec<String>,
}

fn disposicao(f: &Fontes, carta: &Carta, px: u32) -> Corpo {
    let px_texto = px as f32;
    let px = px_texto.min(PX_CAB_MAX);
    let altura_linha = px * ENTRELINHA;
    let esq = COL_ESQ_W - 6.0;
    let dir = COL_DIR_W - 6.0;
    let larg_texto = PAINEL_W - 6.0;
    let tipo = quebrar(&format!("TIPO: {}", carta.tipo), &f.regular, px, esq);
    let custo_valor = if carta.custo.is_empty() {
        "—"
    } else {
        &carta.custo
    };
    let custo = quebrar(&format!("CUSTO: {custo_valor}"), &f.regular, px, dir);
    let topo_pt = LINHA1_Y + (custo.len() as f32 + 0.5) * altura_linha;
    let pt = carta
        .pt
        .as_ref()
        .map(|v| quebrar(&format!("P/T: {v}"), &f.regular, px, dir))
        .unwrap_or_default();
    let fim_dir = if pt.is_empty() {
        LINHA1_Y + custo.len() as f32 * altura_linha
    } else {
        topo_pt + pt.len() as f32 * altura_linha
    };
    let fim_esq = LINHA1_Y + tipo.len() as f32 * altura_linha;
    let y2 = LINHA2_Y.max(fim_esq.max(fim_dir) + FOLGA_TIPO);
    let texto = quebrar(&carta.texto, &f.regular, px_texto, larg_texto);
    Corpo {
        px: px_texto,
        altura_linha: px_texto * ENTRELINHA,
        px_cab: px,
        altura_cab: altura_linha,
        topo_pt,
        y2,
        topo_texto: y2 + altura_linha,
        tipo,
        custo,
        texto,
        pt,
    }
}

#[allow(clippy::too_many_arguments)]
fn bloco(
    img: &mut RgbImage,
    f: &Fontes,
    px: f32,
    altura: f32,
    x: f32,
    topo: f32,
    rotulo: &str,
    linhas: &[String],
    t: &Tema,
) {
    let ascent = f.regular.as_scaled(PxScale::from(px)).ascent();
    for (i, linha) in linhas.iter().enumerate() {
        let base = topo + ascent + i as f32 * altura;
        match linha.strip_prefix(rotulo) {
            Some(resto) if i == 0 => {
                let w = texto_em(img, &f.semibold, px, x, base, rotulo, t.rotulo);
                texto_em(img, &f.regular, px, x + w, base, resto, t.texto);
            }
            _ => {
                texto_em(img, &f.regular, px, x, base, linha, t.texto);
            }
        }
    }
}

/// Desenha a imagem final de uma carta. O título vem de fora (um por lista).
pub fn desenhar(titulo: &str, carta: &Carta, arte: &[u8]) -> Result<Desenho, ErroRender> {
    let f = fontes()?;
    let t = tema();
    let arte = decodificar(arte)?;
    let mut avisos = Vec::new();
    let mut img = RgbImage::from_pixel(LARGURA, ALTURA, t.fundo_topo);
    degrade_vertical(&mut img, t.fundo_topo, t.fundo_base);

    // Tópico centralizado com filete Amarelo Faísca.
    let centro = LARGURA as f32 / 2.0;
    let (px, tit) = ajustar(
        &f.semibold,
        52,
        27,
        LARGURA as f32 - 2.0 * CAIXA_X as f32,
        titulo,
    );
    let asc_t = f.semibold.as_scaled(PxScale::from(px)).ascent();
    centralizado(
        &mut img,
        &f.semibold,
        px,
        centro,
        32.0 + asc_t,
        &tit,
        t.texto,
    );
    retangulo(&mut img, LARGURA / 2 - 68, 98, 136, 6, FAISCA);

    desenhar_carta(&mut img, &arte);

    let (px, nome) = ajustar(&f.semibold, 66, 34, PAINEL_W, &carta.nome);
    let asc = f.semibold.as_scaled(PxScale::from(px)).ascent();
    texto_em(
        &mut img,
        &f.semibold,
        px,
        PAINEL_X,
        NOME_Y + asc,
        &nome,
        t.texto,
    );
    retangulo(
        &mut img,
        PAINEL_X as u32,
        NOME_Y as u32 + 98,
        109,
        6,
        FAISCA,
    );

    let mut corpo = disposicao(&f, carta, PX_CORPO_MAX);
    for px in (PX_CORPO_MIN..PX_CORPO_MAX).rev() {
        let cabe = corpo.topo_texto + corpo.texto.len() as f32 * corpo.altura_linha <= LIMITE_Y;
        if cabe {
            break;
        }
        corpo = disposicao(&f, carta, px);
    }
    let maximo = ((LIMITE_Y - corpo.topo_texto) / corpo.altura_linha)
        .floor()
        .max(1.0) as usize;
    if corpo.texto.len() > maximo {
        corpo.texto.truncate(maximo);
        if let Some(ultima) = corpo.texto.last_mut() {
            *ultima = cortar(&f.regular, corpo.px, ultima, PAINEL_W - 6.0);
        }
        avisos.push(format!(
            "texto cortado: não coube em {PX_CORPO_MIN}px na área da carta"
        ));
    }

    let c = &corpo;
    let (pc, ac) = (c.px_cab, c.altura_cab);
    bloco(
        &mut img, &f, pc, ac, COL_ESQ_X, LINHA1_Y, "TIPO:", &c.tipo, &t,
    );
    bloco(
        &mut img, &f, pc, ac, COL_DIR_X, LINHA1_Y, "CUSTO:", &c.custo, &t,
    );
    bloco(
        &mut img,
        &f,
        pc,
        ac,
        COL_ESQ_X,
        c.y2,
        "TEXTO:",
        &["TEXTO:".to_string()],
        &t,
    );
    bloco(
        &mut img,
        &f,
        c.px,
        c.altura_linha,
        COL_ESQ_X,
        c.topo_texto,
        "\u{0}",
        &c.texto,
        &t,
    );
    bloco(
        &mut img, &f, pc, ac, COL_DIR_X, c.topo_pt, "P/T:", &c.pt, &t,
    );

    let (px, legal) = ajustar(&f.regular, 16, 11, 1706.0, LEGAL);
    centralizado(&mut img, &f.regular, px, centro, 1037.0, &legal, t.rodape);
    centralizado(
        &mut img, &f.regular, 16.0, centro, 1062.0, CREDITO, t.rodape,
    );

    Ok(Desenho {
        imagem: img,
        avisos,
    })
}
