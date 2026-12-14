#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|dados: &[u8]| {
    if let Ok(texto) = std::str::from_utf8(dados) {
        if let Ok(nome) = mtg_card_image::lista::nome_arquivo(texto) {
            assert!(nome
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'));
        }
    }
});
