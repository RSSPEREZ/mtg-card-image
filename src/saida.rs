//! Gravação atômica das imagens de saída.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

/// Grava via arquivo temporário exclusivo + rename; nunca segue symlink no temporário.
pub fn gravar_atomico(alvo: &Path, dados: &[u8]) -> Result<(), String> {
    let nome = alvo
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("nome de saída inválido")?;
    let tmp = alvo.with_file_name(format!(".{nome}.tmp"));
    let escrever = || -> std::io::Result<()> {
        match fs::symlink_metadata(&tmp) {
            Ok(m) if m.is_dir() => {
                return Err(std::io::Error::other("temporário é um diretório"));
            }
            Ok(_) => fs::remove_file(&tmp)?,
            Err(_) => {}
        }
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(dados)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, alvo)
    };
    escrever().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("não foi possível gravar {}: {e}", alvo.display())
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn dir(nome: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("mtg-saida-{}-{nome}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn grava_e_sobrescreve() {
        let d = dir("basico");
        let alvo = d.join("01_a_b.jpg");
        gravar_atomico(&alvo, b"um").unwrap();
        gravar_atomico(&alvo, b"dois").unwrap();
        assert_eq!(fs::read(&alvo).unwrap(), b"dois");
        assert!(!d.join(".01_a_b.jpg.tmp").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn temporario_symlink_nao_e_seguido() {
        let d = dir("symlink");
        let fora = d.join("fora.txt");
        fs::write(&fora, b"intacto").unwrap();
        let alvo = d.join("01_a_b.jpg");
        std::os::unix::fs::symlink(&fora, d.join(".01_a_b.jpg.tmp")).unwrap();
        gravar_atomico(&alvo, b"jpeg").unwrap();
        assert_eq!(fs::read(&fora).unwrap(), b"intacto");
        let m = fs::symlink_metadata(&alvo).unwrap();
        assert!(m.is_file() && !m.file_type().is_symlink());
        assert_eq!(fs::read(&alvo).unwrap(), b"jpeg");
        assert!(fs::symlink_metadata(d.join(".01_a_b.jpg.tmp")).is_err());
        let _ = fs::remove_dir_all(&d);
    }
}
