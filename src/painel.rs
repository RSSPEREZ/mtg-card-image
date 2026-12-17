//! Lógica pura da janela (sem egui): resumo da lista, pasta de destino e habilitação do botão.

use std::path::{Path, PathBuf};

use crate::lista::{self, nome_arquivo};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResumoLista {
    pub topicos: usize,
    pub cartas: usize,
    pub erro: Option<String>,
}

/// Tópicos com campo próprio na janela, na ordem em que aparecem.
pub const TOPICOS_FIXOS: [&str; 4] = ["BASE", "FLEX SLOTS", "SIDEBOARD", "MANABASE"];

/// Nomes iniciais dos quatro tópicos.
pub fn nomes_padrao() -> [String; 4] {
    TOPICOS_FIXOS.map(String::from)
}

fn nome_limpo(nome: &str) -> &str {
    nome.trim()
        .trim_end_matches(|c: char| c == ':' || c.is_whitespace())
}

/// Junta os campos da janela numa lista com as linhas `NOME:`; campo vazio é pulado.
pub fn montar_lista(nomes: &[String; 4], campos: &[String; 4]) -> String {
    let mut texto = String::new();
    for (nome, campo) in nomes.iter().zip(campos) {
        let campo = campo.trim_end();
        if campo.trim().is_empty() {
            continue;
        }
        texto.push_str(nome_limpo(nome));
        texto.push_str(":\n");
        texto.push_str(campo);
        texto.push_str("\n\n");
    }
    texto
}

/// Primeiro problema nos nomes dos campos que têm cartas; campo vazio é ignorado.
pub fn validar_nomes(nomes: &[String; 4], campos: &[String; 4]) -> Option<String> {
    for (i, (nome, campo)) in nomes.iter().zip(campos).enumerate() {
        if campo.trim().is_empty() {
            continue;
        }
        let nome = nome_limpo(nome);
        if nome.is_empty() {
            return Some(format!("dê um nome ao tópico {}", i + 1));
        }
        if nome.chars().count() > lista::MAX_TITULO {
            return Some(format!(
                "o nome do tópico {} passa de {} caracteres",
                i + 1,
                lista::MAX_TITULO
            ));
        }
        let lido = lista::parse(&format!("{nome}:\nIsland\n"))
            .ok()
            .and_then(|l| l.cartas.first().map(|e| e.topico.clone()));
        if lido.as_deref() != Some(nome) {
            return Some(format!(
                "o nome do tópico {} não é lido como tópico (evite número seguido de espaço, \" #\", \"//\" ou \"sb:\" no começo)",
                i + 1
            ));
        }
    }
    None
}

pub fn resumo_lista(texto: &str) -> ResumoLista {
    if texto.trim().is_empty() {
        return ResumoLista::default();
    }
    match lista::parse(texto) {
        Ok(l) => {
            let mut topicos: Vec<&str> = l.cartas.iter().map(|e| e.topico.as_str()).collect();
            topicos.sort_unstable();
            topicos.dedup();
            ResumoLista {
                topicos: topicos.len(),
                cartas: l.cartas.len(),
                erro: None,
            }
        }
        Err(e) => ResumoLista {
            topicos: 0,
            cartas: 0,
            erro: Some(e.to_string()),
        },
    }
}

pub fn pasta_destino(base: &Path, nome: &str) -> Result<PathBuf, String> {
    if nome.trim().is_empty() {
        return Err("dê um nome à lista".to_string());
    }
    match nome_arquivo(nome) {
        Ok(n) => Ok(base.join(n)),
        Err(_) => Err("o nome precisa ter letras ou números".to_string()),
    }
}

pub fn pode_gerar(nome: &str, texto: &str, gerando: bool) -> bool {
    if gerando || pasta_destino(Path::new(""), nome).is_err() {
        return false;
    }
    let r = resumo_lista(texto);
    r.erro.is_none() && r.cartas >= 1
}
