use anyhow::{Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use hayro::{RenderSettings, hayro_interpret::InterpreterSettings, hayro_syntax::Pdf};
use image::{
    DynamicImage, GenericImageView as _, ImageFormat, ImageReader, Limits, Pixel as _, codecs::jpeg::JpegEncoder,
};
use serde::{Deserialize, Serialize};
use std::io::Cursor;

pub(super) const MAX_IMAGE: usize = 384 * 1024;

#[derive(Deserialize, Serialize)]
pub(super) struct Frame {
    pub(super) label: String,
    pub(super) data: String,
}

pub(super) fn image_format(extension: &str) -> Option<ImageFormat> {
    match extension {
        "jpg" | "jpeg" => Some(ImageFormat::Jpeg),
        "png" => Some(ImageFormat::Png),
        "gif" => Some(ImageFormat::Gif),
        "webp" => Some(ImageFormat::WebP),
        _ => None,
    }
}

pub(super) fn image(format: ImageFormat, bytes: &[u8]) -> Result<(String, Frame)> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode()?;
    let (width, height) = image.dimensions();
    let label = format!("Imagem ({width} × {height} pixels)");
    let frame = frame(&image, label.clone())?;
    Ok((label, frame))
}

pub(super) fn frame(image: &DynamicImage, label: String) -> Result<Frame> {
    let opaque = |image: &DynamicImage| {
        if !image.color().has_alpha() {
            return image.to_rgb8();
        }
        let rgba = image.to_rgba8();
        image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
            let mut white = image::Rgba([255; 4]);
            white.blend(rgba.get_pixel(x, y));
            white.to_rgb()
        })
    };
    let mut pixels = if image.width() > 1024 || image.height() > 1024 {
        opaque(&image.thumbnail(1024, 1024))
    } else {
        opaque(image)
    };
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, 78).encode_image(&pixels)?;
    if bytes.len() > MAX_IMAGE {
        pixels = opaque(&image.thumbnail(768, 768));
        bytes.clear();
        JpegEncoder::new_with_quality(&mut bytes, 65).encode_image(&pixels)?;
    }
    ensure!(bytes.len() <= MAX_IMAGE, "prévia visual grande demais");
    Ok(Frame { label, data: STANDARD.encode(bytes) })
}

pub(super) fn pdf_frames(bytes: Vec<u8>, pages: &[u32]) -> Result<Vec<(u32, Frame)>> {
    let pdf = Pdf::new(std::sync::Arc::new(bytes)).map_err(|_| anyhow::anyhow!("PDF inválido para renderização"))?;
    let interpreter = InterpreterSettings::default();
    let mut frames = Vec::new();
    for &number in pages {
        let Some(page) = pdf.pages().get(number.saturating_sub(1) as usize) else { continue };
        let (width, height) = page.render_dimensions();
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            continue;
        }
        let scale = 1.5f32.min(1024.0 / width.max(height));
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a dimensão é limitada a 1–1024")]
        let pixels = |dimension: f32| (dimension * scale).ceil().clamp(1.0, 1024.0) as u16;
        let pixmap = hayro::render(
            page,
            &interpreter,
            &RenderSettings {
                x_scale: scale,
                y_scale: scale,
                width: Some(pixels(width)),
                height: Some(pixels(height)),
                bg_color: hayro::vello_cpu::color::palette::css::WHITE,
            },
        );
        let Some(image) = image::RgbaImage::from_raw(
            u32::from(pixmap.width()),
            u32::from(pixmap.height()),
            pixmap.data_as_u8_slice().to_vec(),
        ) else {
            continue;
        };
        if let Ok(preview) = frame(&DynamicImage::ImageRgba8(image), format!("Página {number} do PDF")) {
            frames.push((number, preview));
        }
    }
    Ok(frames)
}
