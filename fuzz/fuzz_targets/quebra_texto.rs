#![no_main]

use libfuzzer_sys::fuzz_target;
use mtg_card_image::render::{fontes, quebrar};

fuzz_target!(|dados: &[u8]| {
    if let Ok(texto) = std::str::from_utf8(dados) {
        if let Ok(f) = fontes() {
            let _ = quebrar(texto, &f.regular, 17.0, 360.0);
        }
    }
});
