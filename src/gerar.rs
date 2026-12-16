//! Geração das imagens a partir de uma lista, reutilizável pela CLI e pela janela.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use image::codecs::jpeg::JpegEncoder;
use thiserror::Error;

use crate::lista::{self, nome_arquivo, Lista, MAX_BYTES};
use crate::render;
use crate::saida::gravar_atomico;
use crate::scryfall::{Cliente, ErroCarta, Idioma, Transporte};

pub const MAX_NOME_ARQUIVO: usize = 120;

#[derive(Debug, Error)]
pub enum ErroGerar {
    #[error("já existe: {} (use --sobrescrever)", .0.display())]
    JaExiste(PathBuf),
    #[error("{0}")]
    Msg(String),
}

impl From<String> for ErroGerar {
    fn from(s: String) -> Self {
        ErroGerar::Msg(s)
    }
}

impl From<&str> for ErroGerar {
    fn from(s: &str) -> Self {
        ErroGerar::Msg(s.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resultado {
    Gerada {
        caminho: PathBuf,
        notas: Vec<String>,
        avisos: Vec<String>,
    },
    NaoEncontrada {
        linha: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Evento {
    Inicio {
        total: usize,
    },
    Carta {
        indice: usize,
        nome: String,
        resultado: Resultado,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resumo {
    pub geradas: usize,
    pub faltaram: bool,
    pub cancelado: bool,
    pub dir: PathBuf,
}

pub fn ler_lista(caminho: &Path) -> Result<Lista, ErroGerar> {
    let arquivo = File::open(caminho)
        .map_err(|e| format!("não foi possível abrir {}: {e}", caminho.display()))?;
    let mut bytes = Vec::new();
    arquivo
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("não foi possível ler {}: {e}", caminho.display()))?;
    if bytes.len() > MAX_BYTES {
        return Err(format!("arquivo grande demais (limite {} KiB)", MAX_BYTES / 1024).into());
    }
    let texto = String::from_utf8(bytes).map_err(|_| "o arquivo não é UTF-8 válido".to_string())?;
    Ok(lista::parse(&texto).map_err(|e| e.to_string())?)
}

pub fn dir_downloads() -> Result<PathBuf, ErroGerar> {
    match std::env::var_os("XDG_DOWNLOAD_DIR").filter(|v| !v.is_empty()) {
        Some(d) => Ok(PathBuf::from(d)),
        None => {
            // USERPROFILE é o equivalente de HOME no Windows.
            let home = ["HOME", "USERPROFILE"]
                .iter()
                .find_map(|n| std::env::var_os(n).filter(|v| !v.is_empty()))
                .ok_or_else(|| ErroGerar::Msg("HOME não definido; use --saida".to_string()))?;
            Ok(PathBuf::from(home).join("Downloads"))
        }
    }
}

pub fn dir_padrao(arquivo: &Path) -> Result<PathBuf, ErroGerar> {
    let base = dir_downloads()?;
    let stem = arquivo
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("nome do arquivo inutilizável como pasta; use --saida")?;
    let nome = nome_arquivo(stem)
        .map_err(|e| format!("nome do arquivo inutilizável como pasta ({e}); use --saida"))?;
    Ok(base.join(nome))
}

fn e_symlink(p: &Path) -> bool {
    fs::symlink_metadata(p)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

fn conferir_saida(dir: &Path) -> Result<(), ErroGerar> {
    if e_symlink(dir) {
        return Err(format!(
            "o diretório de saída é um link simbólico: {}",
            dir.display()
        )
        .into());
    }
    Ok(())
}

fn criar_saida(dir: &Path) -> Result<(), ErroGerar> {
    fs::create_dir_all(dir)
        .map_err(|e| format!("não foi possível criar {}: {e}", dir.display()))?;
    if !dir.is_dir() {
        return Err(format!("a saída não é um diretório: {}", dir.display()).into());
    }
    Ok(())
}

fn conferir_alvo(alvo: &Path, sobrescrever: bool) -> Result<(), ErroGerar> {
    match fs::symlink_metadata(alvo) {
        Err(_) => Ok(()),
        Ok(m) if m.file_type().is_symlink() => {
            Err(format!("o arquivo de saída é um link simbólico: {}", alvo.display()).into())
        }
        Ok(m) if !m.is_file() => {
            Err(format!("o destino existe e não é arquivo: {}", alvo.display()).into())
        }
        Ok(_) if !sobrescrever => Err(ErroGerar::JaExiste(alvo.to_path_buf())),
        Ok(_) => Ok(()),
    }
}

fn codificar(img: &image::RgbImage) -> Result<Vec<u8>, ErroGerar> {
    let mut buf = Vec::new();
    JpegEncoder::new_with_quality(&mut buf, 90)
        .encode_image(img)
        .map_err(|e| format!("falha ao codificar JPEG: {e}"))?;
    Ok(buf)
}

/// Confere a saída e monta os caminhos de destino, sem tocar na rede.
pub fn planejar(lista: &Lista, dir: &Path, sobrescrever: bool) -> Result<Vec<PathBuf>, ErroGerar> {
    conferir_saida(dir)?;
    let largura = if lista.cartas.len() > 99 { 3 } else { 2 };
    let mut alvos = Vec::new();
    for (i, e) in lista.cartas.iter().enumerate() {
        let nome = nome_arquivo(&e.nome).unwrap_or_else(|_| "carta".to_string());
        let topico = nome_arquivo(&e.topico).unwrap_or_else(|_| "topico".to_string());
        let prefixo = format!("{:0largura$}_{topico}_", i + 1);
        let mut nome = nome;
        let sobra = MAX_NOME_ARQUIVO.saturating_sub(prefixo.len() + ".jpg".len());
        nome.truncate(sobra);
        let nome = nome.trim_end_matches('_');
        let alvo = dir.join(format!("{prefixo}{nome}.jpg"));
        conferir_alvo(&alvo, sobrescrever)?;
        alvos.push(alvo);
    }
    Ok(alvos)
}

/// Busca, renderiza e grava cada carta. `cancelar` é checado antes de cada carta.
pub fn gerar<T: Transporte>(
    cliente: &Cliente<T>,
    lista: &Lista,
    alvos: &[PathBuf],
    dir: &Path,
    cancelar: &AtomicBool,
    mut ao_evento: impl FnMut(Evento),
) -> Result<Resumo, ErroGerar> {
    criar_saida(dir)?;
    ao_evento(Evento::Inicio {
        total: lista.cartas.len(),
    });

    let mut faltaram = false;
    let mut cancelado = false;
    let mut geradas = 0usize;
    for (indice, (e, alvo)) in lista.cartas.iter().zip(alvos).enumerate() {
        if cancelar.load(Ordering::SeqCst) {
            cancelado = true;
            break;
        }
        let carta = match cliente.carta(e) {
            Ok(c) => c,
            Err(ErroCarta::NaoEncontrada(_)) => {
                let linha = e.linhas.first().copied().unwrap_or(0);
                faltaram = true;
                ao_evento(Evento::Carta {
                    indice,
                    nome: e.nome.clone(),
                    resultado: Resultado::NaoEncontrada { linha },
                });
                continue;
            }
            Err(_) if cancelar.load(Ordering::SeqCst) => {
                cancelado = true;
                break;
            }
            Err(err) => return Err(format!("{}: {err}", e.nome).into()),
        };
        let arte = match cliente.imagem(&carta) {
            Ok(a) => a,
            Err(_) if cancelar.load(Ordering::SeqCst) => {
                cancelado = true;
                break;
            }
            Err(err) => return Err(format!("{}: {err}", e.nome).into()),
        };
        let desenho = render::desenhar(&e.topico, &carta, &arte)
            .map_err(|err| format!("{}: {err}", e.nome))?;
        let jpeg = codificar(&desenho.imagem)?;
        gravar_atomico(alvo, &jpeg)?;

        let mut notas = Vec::new();
        if carta.idioma == Idioma::En {
            notas.push("inglês: sem texto em PT".to_string());
        }
        if let Some(x) = &carta.corrigida_de {
            notas.push(format!("corrigida de \"{x}\""));
        }
        geradas += 1;
        ao_evento(Evento::Carta {
            indice,
            nome: carta.nome.clone(),
            resultado: Resultado::Gerada {
                caminho: alvo.clone(),
                notas,
                avisos: desenho.avisos.clone(),
            },
        });
    }
    Ok(Resumo {
        geradas,
        faltaram,
        cancelado,
        dir: dir.to_path_buf(),
    })
}
