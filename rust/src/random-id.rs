use std::fs::File;
use std::io::Read;
use std::time::{SystemTime, UNIX_EPOCH};

const BASE64_URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    if let Ok(mut file) = File::open("/dev/urandom") {
        if file.read_exact(&mut bytes).is_ok() {
            return bytes;
        }
    }

    // Last-resort non-cryptographic fallback for platforms without /dev/urandom.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let mut state = (nanos as u64) ^ ((nanos >> 64) as u64) ^ u64::from(std::process::id());
    for byte in &mut bytes {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *byte = (state & 0xff) as u8;
    }
    bytes
}

pub fn base64url_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let combined = (b0 << 16) | (b1 << 8) | b2;
        out.push(BASE64_URL[((combined >> 18) & 63) as usize] as char);
        out.push(BASE64_URL[((combined >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(BASE64_URL[((combined >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(BASE64_URL[(combined & 63) as usize] as char);
        }
    }
    out
}

pub fn random_id() -> String {
    base64url_encode(&random_bytes::<8>())
}

pub fn nanoid7() -> String {
    random_bytes::<7>()
        .iter()
        .map(|byte| BASE64_URL[(byte & 63) as usize] as char)
        .collect()
}
