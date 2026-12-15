#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use clap::Parser;
use mtg_card_image::gerar::{self, dir_padrao, ler_lista, planejar, Evento, Resultado};
use mtg_card_image::scryfall::{cache_padrao, Cliente, Config, TransporteUreq};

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

fn main() -> ExitCode {
    match executar(Args::parse()) {
        Ok(codigo) => ExitCode::from(codigo),
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::from(2)
        }
    }
}

fn executar(args: Args) -> Result<u8, gerar::ErroGerar> {
    let lista = ler_lista(&args.arquivo)?;
    let dir = match args.saida {
        Some(d) => d,
        None => dir_padrao(&args.arquivo)?,
    };
    let alvos = planejar(&lista, &dir, args.sobrescrever)?;

    let config = Config {
        cache: if args.sem_cache { None } else { cache_padrao() },
        ..Config::default()
    };
    let cliente = Cliente::novo(TransporteUreq::novo(), config);
    let cancelar = AtomicBool::new(false);

    let resumo = gerar::gerar(&cliente, &lista, &alvos, &dir, &cancelar, |ev| {
        if let Evento::Carta {
            nome, resultado, ..
        } = ev
        {
            match resultado {
                Resultado::NaoEncontrada { linha } => {
                    eprintln!("{nome}: não encontrada (linha {linha})");
                }
                Resultado::Gerada {
                    caminho,
                    notas,
                    avisos,
                } => {
                    if notas.is_empty() {
                        eprintln!("{nome}: ok");
                    } else {
                        eprintln!("{nome}: ok ({})", notas.join("; "));
                    }
                    for aviso in &avisos {
                        eprintln!("{nome}: {aviso}");
                    }
                    println!("{}", caminho.display());
                }
            }
        }
    })?;
    eprintln!("{} imagens em {}", resumo.geradas, resumo.dir.display());
    Ok(if resumo.faltaram { 1 } else { 0 })
}
