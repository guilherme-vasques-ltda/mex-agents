use super::media::{self, Frame};
use anyhow::{Context, Result, ensure};
use mp4::{Mp4Reader, TrackType};
use rusty_h264_decoder::{Decoder, Sps};
use std::io::Cursor;

#[expect(clippy::cast_precision_loss, reason = "os tempos são aproximados e mostrados com uma casa decimal")]
pub(super) fn preview(bytes: &[u8]) -> Result<(String, Vec<Frame>)> {
    let mut file = Mp4Reader::read_header(Cursor::new(bytes), bytes.len() as u64)?;
    let (&id, track) = file
        .tracks()
        .iter()
        .filter(|(_, track)| matches!(track.track_type(), Ok(TrackType::Video)))
        .min_by_key(|(id, _)| *id)
        .context("vídeo sem faixa visual")?;
    let scale = track.timescale();
    ensure!(scale != 0, "escala de tempo inválida");
    let duration = track.trak.mdia.mdhd.duration as f64 / f64::from(scale);
    let text = format!("Vídeo: {:.1} s, {} × {} px. Sem áudio.", duration, track.width(), track.height());
    let table = &track.trak.mdia.minf.stbl;
    let Some(avc) = &table.stsd.avc1 else { return Ok((text, Vec::new())) };
    let count = table.stsz.sample_count;
    if count == 0 || !track.trafs.is_empty() {
        return Ok((text, Vec::new()));
    }
    let keys = table.stss.as_ref().map(|s| s.entries.as_slice()).filter(|keys| !keys.is_empty());
    let samples =
        keys.map_or([1, count.div_ceil(2), count], |keys| [keys[0], keys[keys.len() / 2], keys[keys.len() - 1]]);
    let length = usize::from((avc.avcc.length_size_minus_one & 3) + 1);
    let mut parameters = Vec::new();
    for nal in avc.avcc.sequence_parameter_sets.iter().chain(&avc.avcc.picture_parameter_sets) {
        if push_nal(&mut parameters, &nal.bytes).is_err() {
            return Ok((text, Vec::new()));
        }
    }
    let mut frames = Vec::new();
    for (i, sample) in samples.into_iter().enumerate() {
        if sample == 0 || sample > count || samples[..i].contains(&sample) {
            continue;
        }
        let Ok(Some(sample)) = file.read_sample(id, sample) else { continue };
        if !sample.is_sync || sample.bytes.len() > 2 * 1024 * 1024 {
            continue;
        }
        let timestamp = sample.start_time.saturating_add_signed(i64::from(sample.rendering_offset));
        let label = format!("Quadro do vídeo em {:.1} s", timestamp as f64 / f64::from(scale));
        if let Ok(frame) = decode(&parameters, length, &sample.bytes, label) {
            frames.push(frame);
        }
    }
    Ok((text, frames))
}

fn push_nal(out: &mut Vec<u8>, nal: &[u8]) -> Result<()> {
    let header = *nal.first().context("NAL vazio")?;
    if header & 31 == 7 {
        ensure!(nal.len() <= 1024, "parâmetros do vídeo acima do limite");
        let mut rbsp = Vec::new();
        let mut zeros = 0;
        for &byte in &nal[1..] {
            if zeros >= 2 && byte == 3 {
                zeros = 0;
                continue;
            }
            zeros = if byte == 0 { zeros + 1 } else { 0 };
            rbsp.push(byte);
        }
        let sps = Sps::parse(&rbsp).map_err(|_| anyhow::anyhow!("parâmetros do vídeo não suportados"))?;
        ensure!(
            sps.coded_width() <= 1920
                && sps.coded_height() <= 1920
                && sps.coded_width() * sps.coded_height() <= 1920 * 1088,
            "dimensões do vídeo acima do limite"
        );
    }
    out.extend_from_slice(b"\0\0\0\x01");
    out.extend_from_slice(nal);
    Ok(())
}

fn decode(parameters: &[u8], length: usize, mut sample: &[u8], label: String) -> Result<Frame> {
    let mut stream = parameters.to_vec();
    let mut count = 0;
    while !sample.is_empty() {
        ensure!(sample.len() >= length && count < 128, "amostra de vídeo inválida");
        let size = sample[..length].iter().fold(0usize, |size, byte| (size << 8) | usize::from(*byte));
        sample = &sample[length..];
        ensure!(size > 0 && sample.len() >= size, "amostra de vídeo inválida");
        push_nal(&mut stream, &sample[..size])?;
        sample = &sample[size..];
        count += 1;
    }
    let picture = Decoder::new()
        .decode(&stream)
        .map_err(|_| anyhow::anyhow!("quadro não decodificado"))?
        .context("quadro não disponível")?;
    ensure!(
        picture.width > 0 && picture.height > 0 && picture.width <= 1920 && picture.height <= 1920,
        "quadro inválido"
    );
    let rgb = image::RgbImage::from_fn(u32::try_from(picture.width)?, u32::try_from(picture.height)?, |x, y| {
        let (x, y) = (x as usize, y as usize);
        let chroma = (y / 2) * (picture.width / 2) + x / 2;
        let cb = i32::from(picture.u.get(chroma).copied().unwrap_or(128)) - 128;
        let cr = i32::from(picture.v.get(chroma).copied().unwrap_or(128)) - 128;
        let luma = (i32::from(picture.y[y * picture.width + x]) - 16) * 298;
        let channel = |delta: i32| u8::try_from(((luma + delta + 128) >> 8).clamp(0, 255)).unwrap_or_default();
        image::Rgb([channel(409 * cr), channel(-100 * cb - 208 * cr), channel(516 * cb)])
    });
    media::frame(&image::DynamicImage::ImageRgb8(rgb), label)
}
