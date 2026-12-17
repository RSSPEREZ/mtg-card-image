//! Ícone do programa (logo do Groselha Crew), embutido no binário.

const PNG: &[u8] = include_bytes!("../assets/icone-groselha.png");

/// Decodifica o ícone embutido em RGBA8: `(pixels, largura, altura)`.
pub fn decodificar() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory_with_format(PNG, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let (largura, altura) = img.dimensions();
    Some((img.into_raw(), largura, altura))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn icone_embutido_decodifica_em_256x256() {
        let (pixels, largura, altura) = decodificar().expect("PNG embutido deve decodificar");
        assert_eq!((largura, altura), (256, 256));
        assert_eq!(pixels.len(), 256 * 256 * 4);
        assert!(
            pixels.iter().skip(3).step_by(4).any(|&a| a > 0),
            "sem pixels opacos"
        );
        assert_eq!(pixels[3], 0, "canto deve ser transparente");
    }
}
