#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|dados: &[u8]| {
    if let Ok(texto) = std::str::from_utf8(dados) {
        let _ = mtg_card_image::custo::formatar(texto);
    }
});
