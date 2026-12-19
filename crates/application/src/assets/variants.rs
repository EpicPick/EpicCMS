//! Derived files are immutable and addressed by their own digest. Never use a
//! request parameter to construct a storage key before checking the manifest.
use super::*;
use image::codecs::{avif::AvifEncoder, jpeg::JpegDecoder, png::PngDecoder, webp::WebPEncoder};
use image::{DynamicImage, ImageDecoder, ImageEncoder, Limits, imageops::FilterType};
use serde::{Deserialize, Serialize};
use std::io::Cursor;

const PIXELS: u64 = 24_000_000;
const MAX_INPUT: i64 = 32 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct File {
    format: String,
    width: u32,
    height: u32,
    size: i64,
    hash: String,
}

fn files(a: &AssetRow) -> Vec<File> {
    a.variants
        .as_ref()
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default()
}

pub(crate) fn links(a: &AssetRow, url: &str) -> Vec<ImageVariant> {
    let sep = if url.contains('?') { '&' } else { '?' };
    files(a)
        .into_iter()
        .map(|f| ImageVariant {
            mime: format!("image/{}", f.format),
            url: format!("{url}{sep}format={}", f.format),
            width: f.width,
            height: f.height,
            size: f.size,
        })
        .collect()
}

fn key(a: &AssetRow, f: &File) -> String {
    format!("{}.{}.{}", a.object_key, f.hash, f.format)
}

pub(crate) fn select(mut a: AssetRow, requested: Option<&str>) -> AppResult<AssetRow> {
    let Some(format) = requested else {
        return Ok(a);
    };
    if !matches!(format, "avif" | "webp") {
        return Err(AppError::bad("format must be avif or webp"));
    }
    let f = files(&a)
        .into_iter()
        .find(|f| f.format == format)
        .ok_or_else(|| AppError::not_found("variant"))?;
    a.object_key = key(&a, &f);
    a.mime = Some(format!("image/{format}"));
    a.filename = format!("{}.{format}", a.id);
    a.sha256 = Some(f.hash);
    a.size_bytes = Some(f.size);
    a.width = Some(f.width as i32);
    a.height = Some(f.height as i32);
    Ok(a)
}

fn decode(mut decoder: impl ImageDecoder) -> Option<DynamicImage> {
    let (w, h) = decoder.dimensions();
    if w == 0
        || h == 0
        || u64::from(w) * u64::from(h) > PIXELS
        || decoder.total_bytes() > 96 * 1024 * 1024
    {
        return None;
    }
    let orientation = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    Some(image)
}

fn encode(input: &[u8], side: u32) -> Option<Vec<(File, Bytes)>> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE as u32);
    limits.max_image_height = Some(MAX_SIDE as u32);
    limits.max_alloc = Some(128 * 1024 * 1024);
    let reader = Cursor::new(input);
    let image = match image::guess_format(input).ok()? {
        image::ImageFormat::Png => {
            let decoder = PngDecoder::with_limits(reader, limits).ok()?;
            if decoder.is_apng().ok()? {
                return None;
            }
            decode(decoder)?
        }
        image::ImageFormat::Jpeg => {
            let mut decoder = JpegDecoder::new(reader).ok()?;
            decoder.set_limits(limits).ok()?;
            decode(decoder)?
        }
        _ => return None,
    };
    let image = if image.width().max(image.height()) > side {
        image.resize(side, side, FilterType::Triangle)
    } else {
        image
    };
    let rgba = image.into_rgba8();
    let (width, height) = rgba.dimensions();
    let mut webp = Vec::new();
    let mut avif = Vec::new();
    WebPEncoder::new_lossless(&mut webp)
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .ok()?;
    AvifEncoder::new_with_speed_quality(&mut avif, 10, 75)
        .with_num_threads(Some(1))
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(
        [("avif", avif), ("webp", webp)]
            .into_iter()
            .map(|(format, data)| {
                let file = File {
                    format: format.into(),
                    width,
                    height,
                    size: data.len() as i64,
                    hash: sha256_hex(&data),
                };
                (file, Bytes::from(data))
            })
            .collect(),
    )
}

/// One image at a time per worker. Storage failures leave the lease for retry.
pub async fn process_one(app: &App) -> AppResult<bool> {
    let lease = Uuid::now_v7();
    let Some(a) = repo::claim_image(&app.db, lease).await? else {
        return Ok(false);
    };
    let side = app.config.image_max_side.clamp(1, 2048);
    let mut manifest = Vec::new();
    if a.size_bytes.is_some_and(|n| n <= MAX_INPUT) {
        let data = app.storage.get(&a.object_key).await?;
        let outputs = tokio::task::spawn_blocking(move || encode(&data, side))
            .await
            .map_err(|_| AppError::Internal("image encoder failed".into()))?;
        for (f, data) in outputs.unwrap_or_default() {
            app.storage.put(&key(&a, &f), data).await?;
            manifest.push(f);
        }
    }
    let mut tx = app.db.begin().await?;
    if !repo::finish_image(&mut *tx, a.space_id, a.id, lease, json!(manifest)).await? {
        return Ok(true);
    }
    audit::record(
        &mut *tx,
        &Actor::system("images"),
        Some(a.space_id),
        "asset.variants_processed",
        Some(("asset", a.id)),
        json!({"count":manifest.len()}),
    )
    .await?;
    if manifest.is_empty() {
        tx.commit().await?;
    } else {
        let generation = epiccms_persistence::spaces::bump_generation(&mut *tx, a.space_id).await?;
        outbox::emit(
            &mut *tx,
            a.space_id,
            events::ASSET_VARIANTS_READY,
            json!({"assetId":a.id,"generation":generation}),
        )
        .await?;
        tx.commit().await?;
        app.cache.set_generation(a.space_id, generation).await;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_static_images_only() {
        assert!(encode(b"not an image", 64).is_none());
        for format in [image::ImageFormat::Png, image::ImageFormat::Jpeg] {
            let mut data = Cursor::new(Vec::new());
            DynamicImage::new_rgb8(80, 40)
                .write_to(&mut data, format)
                .unwrap();
            for side in [32, 128] {
                let variants = encode(data.get_ref(), side).unwrap();
                assert_eq!(variants.len(), 2);
                for (file, bytes) in variants {
                    let size = imagesize::blob_size(&bytes).unwrap();
                    let width = side.min(80) as usize;
                    assert_eq!((size.width, size.height), (width, width / 2));
                    assert_eq!(
                        infer::get(&bytes).unwrap().mime_type(),
                        format!("image/{}", file.format)
                    );
                }
            }
        }
    }
}
