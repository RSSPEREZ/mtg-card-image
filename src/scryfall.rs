//! Cliente Scryfall: transporte HTTP com limites, validação de host, retry e cache em disco.

use std::cell::Cell;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde::Deserialize;
use thiserror::Error;

use crate::custo;
use crate::lista::Entrada;

pub const HOST_API: &str = "api.scryfall.com";
pub const HOST_IMAGEM: &str = "cards.scryfall.io";
pub const LIMITE_JSON: usize = 2 * 1024 * 1024;
pub const LIMITE_IMAGEM: usize = 8 * 1024 * 1024;
const TENTATIVAS: u32 = 4;
const MAX_LADO: u32 = 4096;
/// O Scryfall pune excesso com `Retry-After: 60`; esperar menos só renova o 429.
const RETRY_AFTER_MAX: Duration = Duration::from_secs(120);
/// Fatia das esperas longas, para o cancelamento ser atendido logo.
const FATIA_ESPERA: Duration = Duration::from_millis(200);

#[derive(Debug, Clone)]
pub struct Resposta {
    pub status: u16,
    pub corpo: Vec<u8>,
    /// Valor de `Retry-After` em segundos, se o servidor mandou.
    pub retry_after: Option<u64>,
}

#[derive(Debug, Error)]
pub enum ErroRede {
    #[error("corpo da resposta passou do limite de {0} bytes")]
    LimiteExcedido(usize),
    #[error("falha de rede: {0}")]
    Outro(String),
}

pub trait Transporte {
    fn get(&self, url: &str, limite_bytes: usize) -> Result<Resposta, ErroRede>;
}

#[derive(Debug, Error)]
pub enum ErroCarta {
    #[error("host proibido na URL: {0}")]
    HostProibido(String),
    #[error("não encontrada: {0}")]
    NaoEncontrada(String),
    #[error("resposta HTTP {status} de {url}")]
    Http { status: u16, url: String },
    #[error("o Scryfall limitou as requisições (HTTP 429); espere alguns minutos e tente de novo")]
    LimiteScryfall,
    #[error("cancelado")]
    Cancelado,
    #[error(transparent)]
    Rede(#[from] ErroRede),
    #[error("JSON inválido em {contexto}: {fonte}")]
    Json {
        contexto: String,
        fonte: serde_json::Error,
    },
    #[error("resposta sem dado esperado: {0}")]
    Dados(String),
}

/// Transporte real: ureq 3 com rustls (ring) e raízes webpki.
pub struct TransporteUreq {
    agente: ureq::Agent,
}

impl TransporteUreq {
    // O provedor ring é o escolhido pelo projeto (sem compilador C); o aviso de
    // depreciação do rustls é só sobre algoritmos pós-quânticos.
    #[allow(deprecated)]
    pub fn novo() -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::Rustls)
            .root_certs(ureq::tls::RootCerts::WebPki)
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .build();
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .user_agent(format!("mtg-card-image/{}", env!("CARGO_PKG_VERSION")))
            .accept("application/json;q=0.9,*/*;q=0.8")
            .tls_config(tls)
            .build();
        Self {
            agente: ureq::Agent::new_with_config(config),
        }
    }
}

impl Default for TransporteUreq {
    fn default() -> Self {
        Self::novo()
    }
}

impl Transporte for TransporteUreq {
    fn get(&self, url: &str, limite_bytes: usize) -> Result<Resposta, ErroRede> {
        let resp = self
            .agente
            .get(url)
            .call()
            .map_err(|e| ErroRede::Outro(e.to_string()))?;
        let status = resp.status().as_u16();
        let retry_after = resp
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok());
        let mut corpo = Vec::new();
        resp.into_body()
            .into_reader()
            .take(limite_bytes as u64 + 1)
            .read_to_end(&mut corpo)
            .map_err(|e| ErroRede::Outro(e.to_string()))?;
        if corpo.len() > limite_bytes {
            return Err(ErroRede::LimiteExcedido(limite_bytes));
        }
        Ok(Resposta {
            status,
            corpo,
            retry_after,
        })
    }
}

/// Percent-encoding RFC 3986: só os caracteres "unreserved" passam crus.
pub fn codificar_componente(s: &str) -> String {
    let mut saida = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            saida.push(b as char);
        } else {
            saida.push_str(&format!("%{b:02X}"));
        }
    }
    saida
}

/// FNV-1a de 64 bits em hexadecimal (16 dígitos).
pub fn hash_fnv1a(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn validar_url(url: &str, host: &str) -> Result<(), ErroCarta> {
    let proibido = || ErroCarta::HostProibido(url.chars().take(200).collect());
    if url.bytes().any(|b| b <= 0x20 || b >= 0x7f || b == b'\\') {
        return Err(proibido());
    }
    let resto = url.strip_prefix("https://").ok_or_else(proibido)?;
    let fim = resto.find(['/', '?', '#']).unwrap_or(resto.len());
    if &resto[..fim] == host {
        Ok(())
    } else {
        Err(proibido())
    }
}

/// Diretório de cache padrão: `$XDG_CACHE_HOME/mtg-card-image`, `~/.cache/mtg-card-image`
/// ou, no Windows, `%LOCALAPPDATA%\mtg-card-image`.
pub fn cache_padrao() -> Option<PathBuf> {
    let var = |n: &str| {
        std::env::var_os(n)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = var("XDG_CACHE_HOME")
        .or_else(|| {
            if cfg!(windows) {
                var("LOCALAPPDATA")
            } else {
                None
            }
        })
        .or_else(|| var("HOME").map(|h| h.join(".cache")))?;
    Some(base.join("mtg-card-image"))
}

#[derive(Debug, Clone)]
pub struct Config {
    /// Intervalo mínimo entre chamadas a api.scryfall.com. Os endpoints usados
    /// (`/cards/named` e `/cards/search`) aceitam no máximo 2 por segundo.
    pub intervalo_api: Duration,
    /// Intervalo mínimo entre downloads em cards.scryfall.io (sem limite publicado).
    pub intervalo_imagem: Duration,
    pub espera_base: Duration,
    pub cache: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            intervalo_api: Duration::from_millis(600),
            intervalo_imagem: Duration::from_millis(100),
            espera_base: Duration::from_secs(1),
            cache: cache_padrao(),
        }
    }
}

impl Config {
    /// Sem esperas e sem cache, para testes.
    pub fn sem_esperas() -> Self {
        Self {
            intervalo_api: Duration::ZERO,
            intervalo_imagem: Duration::ZERO,
            espera_base: Duration::ZERO,
            cache: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Idioma {
    Pt,
    En,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carta {
    pub nome: String,
    pub tipo: String,
    pub texto: String,
    pub custo: String,
    pub pt: Option<String>,
    pub idioma: Idioma,
    pub url_imagem: String,
    pub set: String,
    pub corrigida_de: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct ImagensJson {
    #[serde(default)]
    large: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct CartaJson {
    #[serde(default)]
    name: String,
    #[serde(default)]
    oracle_id: Option<String>,
    #[serde(default)]
    mana_cost: Option<String>,
    #[serde(default)]
    type_line: Option<String>,
    #[serde(default)]
    oracle_text: Option<String>,
    #[serde(default)]
    printed_text: Option<String>,
    #[serde(default)]
    printed_type_line: Option<String>,
    #[serde(default)]
    power: Option<String>,
    #[serde(default)]
    toughness: Option<String>,
    #[serde(default)]
    set: Option<String>,
    #[serde(default)]
    image_uris: Option<ImagensJson>,
    #[serde(default)]
    card_faces: Vec<CartaJson>,
}

#[derive(Debug, Default, Deserialize)]
struct BuscaJson {
    #[serde(default)]
    data: Vec<CartaJson>,
}

fn nao_vazio(o: &Option<String>) -> Option<&str> {
    o.as_deref().filter(|s| !s.trim().is_empty())
}

impl CartaJson {
    /// Cartas sem `image_uris` no topo (reversíveis) usam a face 0 como base.
    fn base(&self) -> &CartaJson {
        match (&self.image_uris, self.card_faces.first()) {
            (None, Some(f)) => f,
            _ => self,
        }
    }

    fn oracle_id(&self) -> Option<&str> {
        nao_vazio(&self.oracle_id).or_else(|| {
            self.card_faces
                .first()
                .and_then(|f| nao_vazio(&f.oracle_id))
        })
    }

    fn custo(&self) -> &str {
        nao_vazio(&self.base().mana_cost)
            .or_else(|| nao_vazio(&self.mana_cost))
            .or_else(|| {
                self.card_faces
                    .first()
                    .and_then(|f| nao_vazio(&f.mana_cost))
            })
            .unwrap_or("")
    }

    fn imagem(&self) -> Option<&str> {
        self.base()
            .image_uris
            .as_ref()
            .and_then(|i| nao_vazio(&i.large))
    }

    /// Campo de texto da base; se vazio, junta o das faces (cartas split/flip).
    fn campo(&self, campo: fn(&CartaJson) -> &Option<String>, separador: &str) -> String {
        let b = self.base();
        if let Some(t) = nao_vazio(campo(b)) {
            return t.to_string();
        }
        let varias = b.card_faces.len() > 1;
        b.card_faces
            .iter()
            .filter_map(|f| {
                let t = nao_vazio(campo(f))?;
                Some(if varias && separador == "\n\n" {
                    format!("{}: {t}", f.name)
                } else {
                    t.to_string()
                })
            })
            .collect::<Vec<_>>()
            .join(separador)
    }

    fn texto_oracle(&self) -> String {
        self.campo(|c| &c.oracle_text, "\n\n")
    }

    fn texto_impresso(&self) -> String {
        self.campo(|c| &c.printed_text, "\n\n")
    }

    fn tipo_oracle(&self) -> String {
        self.campo(|c| &c.type_line, " // ")
    }

    fn tipo_impresso(&self) -> String {
        self.campo(|c| &c.printed_type_line, " // ")
    }

    fn forca(&self) -> Option<String> {
        let b = self.base();
        let f0 = b.card_faces.first();
        let pega = |c: fn(&CartaJson) -> &Option<String>| {
            nao_vazio(c(b)).or_else(|| f0.and_then(|f| nao_vazio(c(f))))
        };
        Some(format!(
            "{}/{}",
            pega(|c| &c.power)?,
            pega(|c| &c.toughness)?
        ))
    }

    fn tem_texto_impresso(&self) -> bool {
        !self.texto_impresso().is_empty()
    }
}

fn oracle_id_valido(id: &str) -> bool {
    !id.is_empty() && id.len() <= 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

#[derive(Clone, Copy)]
enum Dir {
    Json,
    Img,
}

impl Dir {
    fn pasta(self) -> &'static str {
        match self {
            Dir::Json => "json",
            Dir::Img => "img",
        }
    }
    fn ext(self) -> &'static str {
        match self {
            Dir::Json => "json",
            Dir::Img => "jpg",
        }
    }
}

pub struct Cliente<T: Transporte> {
    transporte: T,
    config: Config,
    ultima_api: Cell<Option<Instant>>,
    ultima_imagem: Cell<Option<Instant>>,
    acertos: Cell<usize>,
    cancelar: Option<Arc<AtomicBool>>,
}

impl<T: Transporte> Cliente<T> {
    pub fn novo(transporte: T, config: Config) -> Self {
        Self {
            transporte,
            config,
            ultima_api: Cell::new(None),
            ultima_imagem: Cell::new(None),
            acertos: Cell::new(0),
            cancelar: None,
        }
    }

    /// Faz as esperas longas (429) pararem quando a flag for ligada.
    pub fn com_cancelar(mut self, cancelar: Arc<AtomicBool>) -> Self {
        self.cancelar = Some(cancelar);
        self
    }

    fn cancelado(&self) -> bool {
        self.cancelar
            .as_ref()
            .is_some_and(|c| c.load(Ordering::SeqCst))
    }

    fn esperar(&self, d: Duration) -> Result<(), ErroCarta> {
        let fim = Instant::now() + d;
        loop {
            if self.cancelado() {
                return Err(ErroCarta::Cancelado);
            }
            let falta = fim.saturating_duration_since(Instant::now());
            if falta.is_zero() {
                return Ok(());
            }
            std::thread::sleep(falta.min(FATIA_ESPERA));
        }
    }

    pub fn acertos_cache(&self) -> usize {
        self.acertos.get()
    }

    fn respeitar_intervalo(&self, host: &str) -> Result<(), ErroCarta> {
        let (ultima, intervalo) = if host == HOST_API {
            (&self.ultima_api, self.config.intervalo_api)
        } else {
            (&self.ultima_imagem, self.config.intervalo_imagem)
        };
        if let Some(t) = ultima.get() {
            let decorrido = t.elapsed();
            if decorrido < intervalo {
                self.esperar(intervalo - decorrido)?;
            }
        }
        ultima.set(Some(Instant::now()));
        Ok(())
    }

    fn baixar(&self, url: &str, host: &str, limite: usize) -> Result<Vec<u8>, ErroCarta> {
        validar_url(url, host)?;
        for tentativa in 1..=TENTATIVAS {
            self.respeitar_intervalo(host)?;
            let r = self.transporte.get(url, limite)?;
            if r.corpo.len() > limite {
                return Err(ErroRede::LimiteExcedido(limite).into());
            }
            match r.status {
                200 => return Ok(r.corpo),
                404 => return Err(ErroCarta::NaoEncontrada(url.to_string())),
                429 | 500..=599 if tentativa < TENTATIVAS => {
                    let espera = match r.retry_after {
                        Some(s) if Duration::from_secs(s) > RETRY_AFTER_MAX => {
                            return Err(ErroCarta::LimiteScryfall);
                        }
                        Some(s) => Duration::from_secs(s),
                        None => self.config.espera_base * 2u32.pow(tentativa - 1),
                    };
                    self.esperar(espera)?;
                }
                429 => return Err(ErroCarta::LimiteScryfall),
                status => {
                    return Err(ErroCarta::Http {
                        status,
                        url: url.to_string(),
                    })
                }
            }
        }
        // O laço sempre retorna na última tentativa.
        Err(ErroCarta::Dados(format!("sem resposta de {url}")))
    }

    fn caminho_cache(&self, url: &str, dir: Dir) -> Option<PathBuf> {
        let base = self.config.cache.as_ref()?;
        Some(
            base.join(dir.pasta())
                .join(format!("{}.{}", hash_fnv1a(url), dir.ext())),
        )
    }

    fn ler_cache(&self, url: &str, dir: Dir, limite: usize) -> Option<Vec<u8>> {
        let p = self.caminho_cache(url, dir)?;
        let meta = fs::symlink_metadata(&p).ok()?;
        if !meta.is_file() || meta.len() > limite as u64 {
            return None;
        }
        fs::read(&p).ok()
    }

    fn gravar_cache(&self, url: &str, dir: Dir, dados: &[u8]) {
        let Some(p) = self.caminho_cache(url, dir) else {
            return;
        };
        // Cache é otimização: falhas de disco não derrubam a execução.
        let _ = gravar_atomico(&p, dados);
    }

    fn json<D: DeserializeOwned>(&self, url: &str) -> Result<D, ErroCarta> {
        validar_url(url, HOST_API)?;
        if let Some(b) = self.ler_cache(url, Dir::Json, LIMITE_JSON) {
            if let Ok(d) = serde_json::from_slice(&b) {
                self.acertos.set(self.acertos.get() + 1);
                return Ok(d);
            }
        }
        let corpo = self.baixar(url, HOST_API, LIMITE_JSON)?;
        let d = serde_json::from_slice(&corpo).map_err(|fonte| ErroCarta::Json {
            contexto: url.to_string(),
            fonte,
        })?;
        self.gravar_cache(url, Dir::Json, &corpo);
        Ok(d)
    }

    fn json_opcional<D: DeserializeOwned>(&self, url: &str) -> Result<Option<D>, ErroCarta> {
        match self.json(url) {
            Ok(d) => Ok(Some(d)),
            Err(ErroCarta::NaoEncontrada(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn identificar(&self, e: &Entrada) -> Result<(CartaJson, Option<String>), ErroCarta> {
        if let (Some(set), Some(num)) = (&e.set, &e.numero) {
            let url = format!(
                "https://{HOST_API}/cards/{}/{}",
                codificar_componente(set),
                codificar_componente(num)
            );
            return Ok((self.json(&url)?, None));
        }
        let nome = codificar_componente(&e.nome);
        let exato = format!("https://{HOST_API}/cards/named?exact={nome}");
        match self.json(&exato) {
            Ok(c) => Ok((c, None)),
            Err(ErroCarta::NaoEncontrada(_)) => {
                let aprox = format!("https://{HOST_API}/cards/named?fuzzy={nome}");
                Ok((self.json(&aprox)?, Some(e.nome.clone())))
            }
            Err(err) => Err(err),
        }
    }

    fn busca(&self, consulta: &str, extra: &str) -> Result<Option<BuscaJson>, ErroCarta> {
        let url = format!(
            "https://{HOST_API}/cards/search?q={}{extra}",
            codificar_componente(consulta)
        );
        self.json_opcional(&url)
    }

    /// Resolve uma entrada da lista nos dados da carta (edição, texto em português).
    pub fn carta(&self, e: &Entrada) -> Result<Carta, ErroCarta> {
        let (inicial, corrigida_de) = self.identificar(e)?;
        let por_edicao = e.set.is_some() && e.numero.is_some();
        let oracle = inicial.oracle_id().map(str::to_string);
        if let Some(id) = oracle.as_deref() {
            if !oracle_id_valido(id) {
                return Err(ErroCarta::Dados(format!("oracle_id inválido: {id}")));
            }
        }

        let mut escolhida = inicial;
        let mut pt_json = None;
        if let Some(id) = oracle.as_deref() {
            if !por_edicao {
                let resto = "&order=released&dir=asc&unique=prints";
                let base = format!("oracleid:{id} game:paper -is:promo -st:memorabilia -st:funny");
                let mut achada = None;
                for q in [format!("{base} border:black"), base.clone()] {
                    if let Some(b) = self.busca(&q, resto)? {
                        if let Some(primeira) = b.data.into_iter().next() {
                            achada = Some(primeira);
                            break;
                        }
                    }
                }
                if let Some(a) = achada {
                    escolhida = a;
                }
            }
            let q = format!("oracleid:{id} lang:pt");
            let resto = "&unique=prints&include_multilingual=true&order=released&dir=asc";
            if let Some(b) = self.busca(&q, resto)? {
                pt_json = b.data.into_iter().find(CartaJson::tem_texto_impresso);
            }
        }

        let base = escolhida.base();
        let url_imagem = escolhida
            .imagem()
            .ok_or_else(|| ErroCarta::Dados(format!("{} sem image_uris.large", base.name)))?
            .to_string();
        let (tipo, texto, idioma) = match pt_json.as_ref() {
            Some(p) => {
                let tipo = Some(p.tipo_impresso()).filter(|t| !t.is_empty());
                (
                    tipo.unwrap_or_else(|| escolhida.tipo_oracle()),
                    p.texto_impresso(),
                    Idioma::Pt,
                )
            }
            None => (
                escolhida.tipo_oracle(),
                escolhida.texto_oracle(),
                Idioma::En,
            ),
        };
        let pt = escolhida.forca();
        Ok(Carta {
            nome: base.name.clone(),
            tipo,
            texto,
            custo: custo::formatar(escolhida.custo()),
            pt,
            idioma,
            url_imagem,
            set: escolhida.set.clone().unwrap_or_default(),
            corrigida_de,
        })
    }

    /// Baixa a imagem da carta (host validado, limite de 8 MiB, com cache).
    pub fn imagem(&self, c: &Carta) -> Result<Vec<u8>, ErroCarta> {
        validar_url(&c.url_imagem, HOST_IMAGEM)?;
        if let Some(b) = self.ler_cache(&c.url_imagem, Dir::Img, LIMITE_IMAGEM) {
            if imagem_valida(&b) {
                self.acertos.set(self.acertos.get() + 1);
                return Ok(b);
            }
            if let Some(p) = self.caminho_cache(&c.url_imagem, Dir::Img) {
                let _ = fs::remove_file(p);
            }
        }
        let corpo = self.baixar(&c.url_imagem, HOST_IMAGEM, LIMITE_IMAGEM)?;
        if !imagem_valida(&corpo) {
            return Err(ErroCarta::Dados(format!(
                "a resposta não é uma imagem JPEG/PNG válida: {}",
                c.url_imagem
            )));
        }
        self.gravar_cache(&c.url_imagem, Dir::Img, &corpo);
        Ok(corpo)
    }
}

/// Confere só o cabeçalho: formato JPEG/PNG e dimensões de até 4096 px.
fn imagem_valida(dados: &[u8]) -> bool {
    let mut limites = image::Limits::default();
    limites.max_image_width = Some(MAX_LADO);
    limites.max_image_height = Some(MAX_LADO);
    let Ok(mut leitor) = image::ImageReader::new(std::io::Cursor::new(dados)).with_guessed_format()
    else {
        return false;
    };
    leitor.limits(limites);
    if !matches!(
        leitor.format(),
        Some(image::ImageFormat::Jpeg | image::ImageFormat::Png)
    ) {
        return false;
    }
    leitor
        .into_dimensions()
        .is_ok_and(|(w, h)| w > 0 && h > 0 && w <= MAX_LADO && h <= MAX_LADO)
}

fn remover_se_existe(p: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => Err(std::io::Error::other("caminho de cache é diretório")),
        Ok(_) => fs::remove_file(p),
        Err(_) => Ok(()),
    }
}

/// Grava via arquivo temporário + rename; nunca segue symlink no destino.
fn gravar_atomico(destino: &Path, dados: &[u8]) -> std::io::Result<()> {
    let pai = destino
        .parent()
        .ok_or_else(|| std::io::Error::other("sem diretório pai"))?;
    fs::create_dir_all(pai)?;
    if fs::symlink_metadata(destino).is_ok_and(|m| m.file_type().is_symlink()) {
        fs::remove_file(destino)?;
    }
    let tmp = destino.with_extension(format!("{}.tmp", std::process::id()));
    remover_se_existe(&tmp)?;
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let r = f.write_all(dados).and_then(|()| f.flush());
    drop(f);
    if let Err(e) = r {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    fs::rename(&tmp, destino).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn codifica_rfc3986() {
        assert_eq!(codificar_componente("AZaz09-._~"), "AZaz09-._~");
        assert_eq!(codificar_componente("a b"), "a%20b");
        assert_eq!(
            codificar_componente("é/?#&=:+%"),
            "%C3%A9%2F%3F%23%26%3D%3A%2B%25"
        );
        assert_eq!(codificar_componente("Fire // Ice"), "Fire%20%2F%2F%20Ice");
        assert_eq!(codificar_componente(""), "");
    }

    #[test]
    fn fnv1a_vetores_conhecidos() {
        assert_eq!(hash_fnv1a(""), "cbf29ce484222325");
        assert_eq!(hash_fnv1a("a"), "af63dc4c8601ec8c");
        assert_eq!(hash_fnv1a("foobar"), "85944171f73967e8");
    }

    #[test]
    fn valida_hosts() {
        let api = |u| validar_url(u, HOST_API).is_ok();
        assert!(api("https://api.scryfall.com/cards/named?exact=x"));
        assert!(api("https://api.scryfall.com"));
        assert!(!api("http://api.scryfall.com/x"));
        assert!(!api("https://api.scryfall.com.evil.com/x"));
        assert!(!api("https://evil.com/api.scryfall.com/x"));
        assert!(!api("https://api.scryfall.com@evil.com/x"));
        assert!(!api("https://evil.com@api.scryfall.com/x"));
        assert!(!api("https://api.scryfall.com:8443/x"));
        assert!(!api("https://api.scryfall.com\\@evil.com/x"));
        assert!(!api("https://api.scryfall.com/x y"));
        assert!(!api("https://cards.scryfall.io/x"));
        assert!(validar_url("https://cards.scryfall.io/a.jpg?1", HOST_IMAGEM).is_ok());
    }
}
