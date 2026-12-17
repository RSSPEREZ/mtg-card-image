fn main() {
    println!("cargo:rerun-if-changed=assets/icone-groselha.ico");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows");
    if windows && std::env::var_os("CARGO_FEATURE_JANELA").is_some() {
        embutir_icone();
    }
}

#[cfg(windows)]
fn embutir_icone() {
    let mut recurso = winresource::WindowsResource::new();
    recurso.set_icon("assets/icone-groselha.ico");
    if let Err(erro) = recurso.compile() {
        println!("cargo:warning=ícone do .exe não embutido: {erro}");
    }
}

#[cfg(not(windows))]
fn embutir_icone() {
    println!(
        "cargo:warning=ícone do .exe só é embutido compilando no Windows; este .exe sai sem ícone"
    );
}
