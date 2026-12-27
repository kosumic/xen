//! One app-private Android Keystore key. Android generates a fresh IV for
//! each write. Only authenticated images can reach the bitmap decoder.
use nsh::jni::{
    JNIEnv,
    errors::Result,
    objects::{JByteArray, JObject, JValue},
};

const IV_LEN: usize = 12;
const TAG_BITS: i32 = 128;

fn key<'a>(env: &mut JNIEnv<'a>, create: bool) -> Result<JObject<'a>> {
    let provider = env.new_string("AndroidKeyStore")?;
    let alias = env.new_string("dev.kosumi.xen.home.v1")?;
    let store = env
        .call_static_method(
            "java/security/KeyStore",
            "getInstance",
            "(Ljava/lang/String;)Ljava/security/KeyStore;",
            &[JValue::Object(&provider)],
        )?
        .l()?;
    let null = JObject::null();
    env.call_method(
        &store,
        "load",
        "(Ljava/io/InputStream;[C)V",
        &[JValue::Object(&null), JValue::Object(&null)],
    )?;
    let existing = env
        .call_method(
            &store,
            "getKey",
            "(Ljava/lang/String;[C)Ljava/security/Key;",
            &[JValue::Object(&alias), JValue::Object(&null)],
        )?
        .l()?;
    if !existing.is_null() || !create {
        return Ok(existing);
    }

    // KeyProperties.PURPOSE_ENCRYPT | PURPOSE_DECRYPT
    let builder = env.new_object(
        "android/security/keystore/KeyGenParameterSpec$Builder",
        "(Ljava/lang/String;I)V",
        &[JValue::Object(&alias), JValue::Int(1 | 2)],
    )?;
    env.call_method(
        &builder,
        "setKeySize",
        "(I)Landroid/security/keystore/KeyGenParameterSpec$Builder;",
        &[JValue::Int(256)],
    )?;
    for (method, option) in [
        ("setBlockModes", "GCM"),
        ("setEncryptionPaddings", "NoPadding"),
    ] {
        let option = env.new_string(option)?;
        let values = env.new_object_array(1, "java/lang/String", option)?;
        env.call_method(
            &builder,
            method,
            "([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;",
            &[JValue::Object(&values)],
        )?;
    }
    let parameters = env
        .call_method(
            builder,
            "build",
            "()Landroid/security/keystore/KeyGenParameterSpec;",
            &[],
        )?
        .l()?;
    let aes = env.new_string("AES")?;
    let generator = env
        .call_static_method(
            "javax/crypto/KeyGenerator",
            "getInstance",
            "(Ljava/lang/String;Ljava/lang/String;)Ljavax/crypto/KeyGenerator;",
            &[JValue::Object(&aes), JValue::Object(&provider)],
        )?
        .l()?;
    env.call_method(
        &generator,
        "init",
        "(Ljava/security/spec/AlgorithmParameterSpec;)V",
        &[JValue::Object(&parameters)],
    )?;
    env.call_method(generator, "generateKey", "()Ljavax/crypto/SecretKey;", &[])?
        .l()
}

fn cipher<'a>(env: &mut JNIEnv<'a>) -> Result<JObject<'a>> {
    let algorithm = env.new_string("AES/GCM/NoPadding")?;
    env.call_static_method(
        "javax/crypto/Cipher",
        "getInstance",
        "(Ljava/lang/String;)Ljavax/crypto/Cipher;",
        &[JValue::Object(&algorithm)],
    )?
    .l()
}

fn finish(env: &mut JNIEnv<'_>, cipher: JObject<'_>, data: &[u8]) -> Result<Vec<u8>> {
    let input = env.byte_array_from_slice(data)?;
    let result = env
        .call_method(cipher, "doFinal", "([B)[B", &[JValue::Object(&input)])?
        .l()?;
    env.convert_byte_array(JByteArray::from(result))
}

pub(super) fn seal(env: &mut JNIEnv<'_>, data: &[u8]) -> Result<Option<Vec<u8>>> {
    let key = key(env, true)?;
    let cipher = cipher(env)?;
    env.call_method(
        &cipher,
        "init",
        "(ILjava/security/Key;)V",
        &[JValue::Int(1), JValue::Object(&key)],
    )?;
    let iv = env.call_method(&cipher, "getIV", "()[B", &[])?.l()?;
    let mut record = env.convert_byte_array(JByteArray::from(iv))?;
    if record.len() != IV_LEN {
        return Ok(None);
    }
    record.extend(finish(env, cipher, data)?);
    Ok(Some(record))
}

pub(super) fn open(env: &mut JNIEnv<'_>, record: &[u8]) -> Result<Option<Vec<u8>>> {
    if record.len() <= IV_LEN + TAG_BITS as usize / 8 {
        return Ok(None);
    }
    let key = key(env, false)?;
    if key.is_null() {
        return Ok(None);
    }
    let (iv, data) = record.split_at(IV_LEN);
    let iv = env.byte_array_from_slice(iv)?;
    let spec = env.new_object(
        "javax/crypto/spec/GCMParameterSpec",
        "(I[B)V",
        &[JValue::Int(TAG_BITS), JValue::Object(&iv)],
    )?;
    let cipher = cipher(env)?;
    env.call_method(
        &cipher,
        "init",
        "(ILjava/security/Key;Ljava/security/spec/AlgorithmParameterSpec;)V",
        &[JValue::Int(2), JValue::Object(&key), JValue::Object(&spec)],
    )?;
    finish(env, cipher, data).map(Some)
}
