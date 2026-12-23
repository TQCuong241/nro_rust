/// Protects saved account passwords at rest using Windows DPAPI (`CryptProtectData`),
/// bound to the current Windows user profile. Never stores plaintext passwords on disk.

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

fn decode_hex(hex: &str) -> Option<Vec<u8>> {
    if hex.len() % 2 != 0 {
        return None;
    }
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
    }
    Some(out)
}

#[cfg(windows)]
pub fn encrypt_password(plain: &str) -> String {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData},
    };

    if plain.is_empty() {
        return String::new();
    }
    let bytes = plain.as_bytes();
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &input,
            null(),
            null(),
            null_mut(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok != 0 && !output.pbData.is_null() {
        let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
        let encoded = format!("dpapi:{}", encode_hex(slice));
        unsafe {
            LocalFree(output.pbData.cast());
        }
        return encoded;
    }
    format!("obf:{}", encode_hex(&xor_mask(bytes)))
}

#[cfg(windows)]
pub fn decrypt_password(stored: &str) -> String {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
        },
    };

    if stored.is_empty() {
        return String::new();
    }
    if let Some(hex) = stored.strip_prefix("dpapi:") {
        if let Some(mut raw) = decode_hex(hex) {
            let input = CRYPT_INTEGER_BLOB {
                cbData: u32::try_from(raw.len()).unwrap_or(u32::MAX),
                pbData: raw.as_mut_ptr(),
            };
            let mut output = CRYPT_INTEGER_BLOB {
                cbData: 0,
                pbData: null_mut(),
            };
            let ok = unsafe {
                CryptUnprotectData(
                    &input,
                    null_mut(),
                    null(),
                    null_mut(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut output,
                )
            };
            if ok != 0 && !output.pbData.is_null() {
                let slice =
                    unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
                let result = String::from_utf8_lossy(slice).into_owned();
                unsafe {
                    LocalFree(output.pbData.cast());
                }
                return result;
            }
        }
        return String::new();
    }
    if let Some(hex) = stored.strip_prefix("obf:") {
        if let Some(raw) = decode_hex(hex) {
            return String::from_utf8_lossy(&xor_mask(&raw)).into_owned();
        }
        return String::new();
    }
    stored.to_owned()
}

#[cfg(not(windows))]
pub fn encrypt_password(plain: &str) -> String {
    if plain.is_empty() {
        return String::new();
    }
    format!("obf:{}", encode_hex(&xor_mask(plain.as_bytes())))
}

#[cfg(not(windows))]
pub fn decrypt_password(stored: &str) -> String {
    if let Some(hex) = stored.strip_prefix("obf:") {
        if let Some(raw) = decode_hex(hex) {
            return String::from_utf8_lossy(&xor_mask(&raw)).into_owned();
        }
        return String::new();
    }
    stored.to_owned()
}

fn xor_mask(bytes: &[u8]) -> Vec<u8> {
    const KEY: &[u8] = b"NroChillQLTK#2026";
    bytes
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ KEY[i % KEY.len()])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_encrypt_decrypt_round_trips_and_never_stores_plaintext() {
        let secret = "MatKhau@123456!";
        let enc = encrypt_password(secret);
        assert!(!enc.contains(secret));
        assert_eq!(decrypt_password(&enc), secret);
        assert_eq!(decrypt_password(&encrypt_password("")), "");
    }
}
