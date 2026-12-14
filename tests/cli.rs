//! Testes da CLI sem rede: todos falham antes de qualquer requisição.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Tmp(PathBuf);

impl Tmp {
    fn novo(nome: &str) -> Self {
        let p = std::env::temp_dir().join(format!("mtg-cli-{}-{nome}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn rodar(args: &[&std::ffi::OsStr], tmp: &Tmp) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mtg-card-image"))
        .args(args)
        .env("XDG_DOWNLOAD_DIR", tmp.0.join("dl"))
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9")
        .output()
        .unwrap()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn arquivo_inexistente_sai_com_2() {
    let t = Tmp::novo("inexistente");
    let o = rodar(&[t.0.join("nao-existe.txt").as_os_str()], &t);
    assert_eq!(o.status.code(), Some(2));
    assert!(stderr(&o).contains("não foi possível abrir"));
}

#[test]
fn carta_sem_topico_sai_com_2() {
    let t = Tmp::novo("carta");
    let f = t.0.join("l.txt");
    fs::write(&f, "Lightning Bolt\n").unwrap();
    let o = rodar(&[f.as_os_str()], &t);
    assert_eq!(o.status.code(), Some(2));
    assert!(
        stderr(&o).contains("carta antes de qualquer tópico"),
        "{}",
        stderr(&o)
    );
}

#[test]
fn arquivo_acima_de_256_kib_sai_com_2() {
    let t = Tmp::novo("grande");
    let f = t.0.join("l.txt");
    fs::write(&f, "a\n".repeat(128 * 1024 + 1)).unwrap();
    let o = rodar(&[f.as_os_str()], &t);
    assert_eq!(o.status.code(), Some(2));
    assert!(stderr(&o).contains("grande demais"), "{}", stderr(&o));
}

#[test]
fn destino_existente_sem_sobrescrever_sai_com_2_antes_da_rede() {
    let t = Tmp::novo("existe");
    let f = t.0.join("l.txt");
    fs::write(&f, "Titulo:\n1 Lightning Bolt\n").unwrap();
    let saida = t.0.join("saida");
    fs::create_dir_all(&saida).unwrap();
    fs::write(saida.join("01_titulo_lightning_bolt.jpg"), b"antigo").unwrap();
    let o = rodar(&[f.as_os_str(), "--saida".as_ref(), saida.as_os_str()], &t);
    assert_eq!(o.status.code(), Some(2));
    assert!(stderr(&o).contains("já existe"), "{}", stderr(&o));
    assert_eq!(
        fs::read(saida.join("01_titulo_lightning_bolt.jpg")).unwrap(),
        b"antigo"
    );
}

#[cfg(unix)]
#[test]
fn saida_symlink_sai_com_2() {
    let t = Tmp::novo("symlink");
    let f = t.0.join("l.txt");
    fs::write(&f, "Titulo:\n1 Lightning Bolt\n").unwrap();
    let real = t.0.join("real");
    fs::create_dir_all(&real).unwrap();
    let link = t.0.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let o = rodar(&[f.as_os_str(), "--saida".as_ref(), link.as_os_str()], &t);
    assert_eq!(o.status.code(), Some(2));
    assert!(stderr(&o).contains("link simbólico"), "{}", stderr(&o));
}

#[cfg(unix)]
#[test]
fn arquivo_alvo_symlink_sai_com_2_mesmo_com_sobrescrever() {
    let t = Tmp::novo("alvo-symlink");
    let f = t.0.join("l.txt");
    fs::write(&f, "Titulo:\n1 Lightning Bolt\n").unwrap();
    let saida = t.0.join("saida");
    fs::create_dir_all(&saida).unwrap();
    std::os::unix::fs::symlink(
        t.0.join("outro"),
        saida.join("01_titulo_lightning_bolt.jpg"),
    )
    .unwrap();
    let o = rodar(
        &[
            f.as_os_str(),
            "--saida".as_ref(),
            saida.as_os_str(),
            "--sobrescrever".as_ref(),
        ],
        &t,
    );
    assert_eq!(o.status.code(), Some(2));
    assert!(stderr(&o).contains("link simbólico"), "{}", stderr(&o));
}

#[test]
fn topico_so_com_emoji_usa_topico_no_nome_do_arquivo() {
    let t = Tmp::novo("emoji");
    let f = t.0.join("l.txt");
    fs::write(&f, "🔥:\nÆther Vial\n").unwrap();
    let saida = t.0.join("saida");
    fs::create_dir_all(&saida).unwrap();
    fs::write(saida.join("01_topico_aether_vial.jpg"), b"antigo").unwrap();
    let o = rodar(&[f.as_os_str(), "--saida".as_ref(), saida.as_os_str()], &t);
    assert_eq!(o.status.code(), Some(2));
    assert!(
        stderr(&o).contains("01_topico_aether_vial.jpg"),
        "{}",
        stderr(&o)
    );
}
