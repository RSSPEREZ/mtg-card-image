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

/// Junta os campos da janela numa lista com as linhas `TÓPICO:`; campo vazio é pulado.
pub fn montar_lista(campos: &[String; 4]) -> String {
    let mut texto = String::new();
    for (topico, campo) in TOPICOS_FIXOS.iter().zip(campos) {
        let campo = campo.trim_end();
        if campo.trim().is_empty() {
            continue;
        }
        texto.push_str(topico);
        texto.push_str(":\n");
        texto.push_str(campo);
        texto.push_str("\n\n");
    }
    texto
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
