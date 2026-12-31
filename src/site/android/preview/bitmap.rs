//! Sample only the WebView's current pixels. Cropping, compression and
//! decoding happen off the Android UI thread.
use crate::site::cache::record::{Crop, Still};
use base64::{Engine, engine::general_purpose::STANDARD};
use nsh::jni::{
    JNIEnv,
    errors::Result,
    objects::{GlobalRef, JByteArray, JObject, JValue},
};
use nsh_core::{
    element::ImageSrc,
    geometry::{Size, px},
    picker,
};

const MAX_PIXELS: i32 = 2_100_000;

pub(super) struct Bitmap {
    bitmap: GlobalRef,
    width: i32,
    height: i32,
}

pub(super) fn draw(
    env: &mut JNIEnv<'_>,
    page: &JObject<'_>,
    scroll: i32,
) -> Result<Option<Bitmap>> {
    let w = env.call_method(page, "getWidth", "()I", &[])?.i()?;
    let h = env.call_method(page, "getHeight", "()I", &[])?.i()?;
    if w < 1 || h < 1 {
        return Ok(None);
    }
    let scale = (MAX_PIXELS as f64 / w as f64 / h as f64).sqrt().min(1.);
    let width = (w as f64 * scale) as i32;
    let height = (h as f64 * scale) as i32;
    let config = env
        .get_static_field(
            "android/graphics/Bitmap$Config",
            "ARGB_8888",
            "Landroid/graphics/Bitmap$Config;",
        )?
        .l()?;
    let bitmap = env
        .call_static_method(
            "android/graphics/Bitmap",
            "createBitmap",
            "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
            &[
                JValue::Int(width),
                JValue::Int(height),
                JValue::Object(&config),
            ],
        )?
        .l()?;
    let canvas = env.new_object(
        "android/graphics/Canvas",
        "(Landroid/graphics/Bitmap;)V",
        &[JValue::Object(&bitmap)],
    )?;
    env.call_method(
        &canvas,
        "scale",
        "(FF)V",
        &[JValue::Float(scale as f32), JValue::Float(scale as f32)],
    )?;
    // View.draw itself doesn't translate the canvas for a scrolled child.
    env.call_method(
        &canvas,
        "translate",
        "(FF)V",
        &[JValue::Float(0.), JValue::Float(-(scroll as f32))],
    )?;
    env.call_method(
        page,
        "draw",
        "(Landroid/graphics/Canvas;)V",
        &[JValue::Object(&canvas)],
    )?;
    Ok(Some(Bitmap {
        bitmap: env.new_global_ref(bitmap)?,
        width,
        height,
    }))
}

fn jpeg(env: &mut JNIEnv<'_>, bitmap: &JObject<'_>, quality: i32) -> Result<Option<Vec<u8>>> {
    let format = env
        .get_static_field(
            "android/graphics/Bitmap$CompressFormat",
            "JPEG",
            "Landroid/graphics/Bitmap$CompressFormat;",
        )?
        .l()?;
    let output = env.new_object("java/io/ByteArrayOutputStream", "()V", &[])?;
    let success = env
        .call_method(
            bitmap,
            "compress",
            "(Landroid/graphics/Bitmap$CompressFormat;ILjava/io/OutputStream;)Z",
            &[
                JValue::Object(&format),
                JValue::Int(quality),
                JValue::Object(&output),
            ],
        )?
        .z()?;
    if !success {
        return Ok(None);
    }
    let bytes = env.call_method(output, "toByteArray", "()[B", &[])?.l()?;
    Ok(Some(env.convert_byte_array(JByteArray::from(bytes))?))
}

pub(super) fn encode_still(env: &mut JNIEnv<'_>, still: &Still) -> Result<Option<String>> {
    let (w, h) = (i32::from(still.w), i32::from(still.h));
    let Ok(bytes) = STANDARD.decode(&still.data) else {
        return Ok(None);
    };
    if bytes.len() != (w * h * 4) as usize {
        return Ok(None);
    }
    let (rgba, _) = bytes.as_chunks::<4>();
    let colors: Vec<_> = rgba
        .iter()
        .map(|&[r, g, b, _]| i32::from_be_bytes([255, r, g, b]))
        .collect();
    let pixels = env.new_int_array(w * h)?;
    env.set_int_array_region(&pixels, 0, &colors)?;
    let config = env
        .get_static_field(
            "android/graphics/Bitmap$Config",
            "ARGB_8888",
            "Landroid/graphics/Bitmap$Config;",
        )?
        .l()?;
    let bitmap = env
        .call_static_method(
            "android/graphics/Bitmap",
            "createBitmap",
            "([IIILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
            &[
                JValue::Object(&pixels),
                JValue::Int(w),
                JValue::Int(h),
                JValue::Object(&config),
            ],
        )?
        .l()?;
    let encoded = jpeg(env, &bitmap, 85)?;
    env.call_method(bitmap, "recycle", "()V", &[])?;
    Ok(encoded.map(|bytes| STANDARD.encode(bytes)))
}

impl Bitmap {
    pub fn full(&self, env: &mut JNIEnv<'_>) -> Result<Option<Vec<u8>>> {
        jpeg(env, self.bitmap.as_obj(), 88)
    }

    pub fn thumbnail(
        &self,
        env: &mut JNIEnv<'_>,
        rect: &Crop,
        edge: i32,
    ) -> Result<Option<String>> {
        let Some((x, y, w, h)) = rect.pixels(self.width, self.height) else {
            return Ok(None);
        };
        env.with_local_frame(24, |env| {
            let crop = env
                .call_static_method(
                    "android/graphics/Bitmap",
                    "createBitmap",
                    "(Landroid/graphics/Bitmap;IIII)Landroid/graphics/Bitmap;",
                    &[
                        JValue::Object(self.bitmap.as_obj()),
                        JValue::Int(x),
                        JValue::Int(y),
                        JValue::Int(w),
                        JValue::Int(h),
                    ],
                )?
                .l()?;
            let longest = w.max(h).max(edge);
            let scaled = env
                .call_static_method(
                    "android/graphics/Bitmap",
                    "createScaledBitmap",
                    "(Landroid/graphics/Bitmap;IIZ)Landroid/graphics/Bitmap;",
                    &[
                        JValue::Object(&crop),
                        JValue::Int((w * edge / longest).max(1)),
                        JValue::Int((h * edge / longest).max(1)),
                        JValue::Bool(1),
                    ],
                )?
                .l()?;
            let encoded = jpeg(env, &scaled, 81)?;
            // A full-size crop or a no-op scale can alias the source.
            for image in [&scaled, &crop] {
                if !env.is_same_object(image, self.bitmap.as_obj())?
                    && !env.call_method(image, "isRecycled", "()Z", &[])?.z()?
                {
                    env.call_method(image, "recycle", "()V", &[])?;
                }
            }
            Ok(encoded.map(|bytes| STANDARD.encode(bytes)))
        })
    }

    pub fn recycle(self, env: &mut JNIEnv<'_>) -> Result<()> {
        env.call_method(self.bitmap.as_obj(), "recycle", "()V", &[])?;
        Ok(())
    }
}

// Keep the cache JPEG compressed. NSH decodes local data images on its
// image workers only when a row mounts. A size up front keeps layout stable.
pub(super) fn thumbnail(encoded: String) -> Option<ImageSrc> {
    let bytes = STANDARD.decode(&encoded).ok()?;
    jpeg_source(&bytes, encoded)
}

pub(super) fn legacy(bytes: &[u8]) -> Option<ImageSrc> {
    jpeg_source(bytes, STANDARD.encode(bytes))
}

fn jpeg_source(bytes: &[u8], encoded: String) -> Option<ImageSrc> {
    if !bytes.starts_with(&[0xff, 0xd8]) || !bytes.ends_with(&[0xff, 0xd9]) {
        return None;
    }
    let size = picker::image_size(bytes)?;
    let (w, h) = (size.width.0, size.height.0);
    if w <= 0 || h <= 0 || w.checked_mul(h)? > MAX_PIXELS {
        return None;
    }
    Some(
        ImageSrc::from(format!("data:image/jpeg;base64,{encoded}"))
            .size(Size::new(px(w as f32), px(h as f32))),
    )
}
