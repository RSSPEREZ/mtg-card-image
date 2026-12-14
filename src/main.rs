#![forbid(unsafe_code)]

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;
use image::codecs::jpeg::JpegEncoder;
use mtg_card_image::lista::{self, nome_arquivo, Lista, MAX_BYTES};
use mtg_card_image::render;
use mtg_card_image::scryfall::{cache_padrao, Cliente, Config, ErroCarta, Idioma, TransporteUreq};

/// Gera uma imagem por carta de Magic a partir de uma lista .txt.
#[derive(Parser)]
#[command(version, about)]
struct Args {
    /// Arquivo .txt: linhas `TÓPICO:` seguidas de uma carta por linha.
    arquivo: PathBuf,
    /// Diretório de saída (padrão: Downloads/<nome do arquivo>).
    #[arg(long)]
    saida: Option<PathBuf>,
    /// Sobrescreve imagens já existentes.
    #[arg(long)]
    sobrescrever: bool,
    /// Não usa o cache de respostas e imagens.
    #[arg(long)]
    sem_cache: bool,
}

const MAX_NOME_ARQUIVO: usize = 120;

fn main() -> ExitCode {
    match executar(Args::parse()) {
        Ok(codigo) => ExitCode::from(codigo),
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::from(2)
        }
    }
}

fn ler_lista(caminho: &Path) -> Result<Lista, String> {
    let arquivo = File::open(caminho)
        .map_err(|e| format!("não foi possível abrir {}: {e}", caminho.display()))?;
    let mut bytes = Vec::new();
    arquivo
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("não foi possível ler {}: {e}", caminho.display()))?;
    if bytes.len() > MAX_BYTES {
        return Err(format!(
            "arquivo grande demais (limite {} KiB)",
            MAX_BYTES / 1024
        ));
    }
    let texto = String::from_utf8(bytes).map_err(|_| "o arquivo não é UTF-8 válido".to_string())?;
    lista::parse(&texto).map_err(|e| e.to_string())
}

fn dir_padrao(arquivo: &Path) -> Result<PathBuf, String> {
    let base = match std::env::var_os("XDG_DOWNLOAD_DIR").filter(|v| !v.is_empty()) {
        Some(d) => PathBuf::from(d),
        None => {
            let home = std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .ok_or("HOME não definido; use --saida")?;
            PathBuf::from(home).join("Downloads")
        }
    };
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

fn preparar_saida(dir: &Path) -> Result<(), String> {
    if e_symlink(dir) {
        return Err(format!(
            "o diretório de saída é um link simbólico: {}",
            dir.display()
        ));
    }
    fs::create_dir_all(dir)
        .map_err(|e| format!("não foi possível criar {}: {e}", dir.display()))?;
    if !dir.is_dir() {
        return Err(format!("a saída não é um diretório: {}", dir.display()));
    }
    Ok(())
}

fn conferir_alvo(alvo: &Path, sobrescrever: bool) -> Result<(), String> {
    match fs::symlink_metadata(alvo) {
        Err(_) => Ok(()),
        Ok(m) if m.file_type().is_symlink() => Err(format!(
            "o arquivo de saída é um link simbólico: {}",
            alvo.display()
        )),
        Ok(m) if !m.is_file() => Err(format!(
            "o destino existe e não é arquivo: {}",
            alvo.display()
        )),
        Ok(_) if !sobrescrever => Err(format!(
            "já existe: {} (use --sobrescrever)",
            alvo.display()
        )),
        Ok(_) => Ok(()),
    }
}

fn gravar_atomico(alvo: &Path, jpeg: &[u8]) -> Result<(), String> {
    let nome = alvo
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("nome de saída inválido")?;
    let tmp = alvo.with_file_name(format!(".{nome}.tmp"));
    let escrever = || -> std::io::Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)?;
        f.write_all(jpeg)?;
        f.sync_all()?;
        fs::rename(&tmp, alvo)
    };
    escrever().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("não foi possível gravar {}: {e}", alvo.display())
    })
}

fn codificar(img: &image::RgbImage) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    JpegEncoder::new_with_quality(&mut buf, 90)
        .encode_image(img)
        .map_err(|e| format!("falha ao codificar JPEG: {e}"))?;
    Ok(buf)
}

fn executar(args: Args) -> Result<u8, String> {
    let lista = ler_lista(&args.arquivo)?;
    let dir = match args.saida {
        Some(d) => d,
        None => dir_padrao(&args.arquivo)?,
    };
    preparar_saida(&dir)?;

    let largura = if lista.cartas.len() > 99 { 3 } else { 2 };
    let mut alvos = Vec::new();
    for (i, e) in lista.cartas.iter().enumerate() {
        let nome = nome_arquivo(&e.nome)
            .map_err(|err| format!("nome de carta inutilizável ({}): {err}", e.nome))?;
        let topico = nome_arquivo(&e.topico)
            .map_err(|err| format!("tópico inutilizável ({}): {err}", e.topico))?;
        let prefixo = format!("{:0largura$}_{topico}_", i + 1);
        let mut nome = nome;
        let sobra = MAX_NOME_ARQUIVO.saturating_sub(prefixo.len() + ".jpg".len());
        nome.truncate(sobra);
        let nome = nome.trim_end_matches('_');
        let alvo = dir.join(format!("{prefixo}{nome}.jpg"));
        conferir_alvo(&alvo, args.sobrescrever)?;
        alvos.push(alvo);
    }

    let config = Config {
        cache: if args.sem_cache { None } else { cache_padrao() },
        ..Config::default()
    };
    let cliente = Cliente::novo(TransporteUreq::novo(), config);

    let mut faltaram = false;
    let mut geradas = 0usize;
    for (e, alvo) in lista.cartas.iter().zip(&alvos) {
        let carta = match cliente.carta(e) {
            Ok(c) => c,
            Err(ErroCarta::NaoEncontrada(_)) => {
                let linha = e.linhas.first().copied().unwrap_or(0);
                eprintln!("{}: não encontrada (linha {linha})", e.nome);
                faltaram = true;
                continue;
            }
            Err(err) => return Err(format!("{}: {err}", e.nome)),
        };
        let arte = cliente
            .imagem(&carta)
            .map_err(|err| format!("{}: {err}", e.nome))?;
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
        if notas.is_empty() {
            eprintln!("{}: ok", carta.nome);
        } else {
            eprintln!("{}: ok ({})", carta.nome, notas.join("; "));
        }
        for aviso in &desenho.avisos {
            eprintln!("{}: {aviso}", carta.nome);
        }
        println!("{}", alvo.display());
        geradas += 1;
    }
    eprintln!(
        "{geradas} imagens em {} (cache: {})",
        dir.display(),
        cliente.acertos_cache()
    );
    Ok(if faltaram { 1 } else { 0 })
}
