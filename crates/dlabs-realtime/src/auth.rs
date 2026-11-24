//! Authentication and cryptographic signatures for the Pusher protocol.

use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::collections::HashMap;

type HmacSha256 = Hmac<Sha256>;

/// Computes HMAC-SHA256 hex string.
#[must_use]
pub fn hmac_sha256_hex(key: &[u8], data: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(key).unwrap_or_else(|_| {
        let empty = [0_u8; 32];
        HmacSha256::new_from_slice(&empty).unwrap_or_else(|_| panic!("HMAC initialization failed"))
    });
    mac.update(data);
    hex::encode(mac.finalize().into_bytes())
}

/// Generates a Pusher channel subscription auth string (`app_key:signature`).
#[must_use]
pub fn sign_channel(
    socket_id: &str,
    channel: &str,
    channel_data: Option<&str>,
    app_secret: &str,
    app_key: &str,
) -> String {
    let to_sign = match channel_data {
        Some(data) => format!("{socket_id}:{channel}:{data}"),
        None => format!("{socket_id}:{channel}"),
    };
    let sig = hmac_sha256_hex(app_secret.as_bytes(), to_sign.as_bytes());
    format!("{app_key}:{sig}")
}

/// Verifies a Pusher channel subscription auth string.
#[must_use]
pub fn verify_channel_auth(
    socket_id: &str,
    channel: &str,
    channel_data: Option<&str>,
    auth: &str,
    app_secret: &str,
    app_key: &str,
) -> bool {
    let expected = sign_channel(socket_id, channel, channel_data, app_secret, app_key);
    expected == auth
}

/// Computes an MD5 hex digest according to RFC 1321 (dependency-free).
#[must_use]
pub fn md5_hex(input: &[u8]) -> String {
    let mut a: u32 = 0x6745_2301;
    let mut b: u32 = 0xefcd_ab89;
    let mut c: u32 = 0x98ba_dcfe;
    let mut d: u32 = 0x1032_5476;

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut padded = input.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_le_bytes());

    let s: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5,  9, 14, 20, 5,  9, 14, 20, 5,  9, 14, 20, 5,  9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];

    let k: [u32; 64] = [
        0xd76a_a478, 0xe8c7_b756, 0x2420_70db, 0xc1bd_ceee,
        0xf57c_0faf, 0x4787_c62a, 0xa830_4613, 0xfd46_9501,
        0x6980_98d8, 0x8b44_f7af, 0xffff_5bb1, 0x895c_d7be,
        0x6b90_1122, 0xfd98_7193, 0xa679_438e, 0x49b4_0821,
        0xf61e_2562, 0xc040_b340, 0x265e_5a51, 0xe9b6_c7aa,
        0xd62f_105d, 0x0244_1453, 0xd8a1_e681, 0xe7d3_fbc8,
        0x21e1_cde6, 0xc337_07d6, 0xf4d5_0d87, 0x455a_14ed,
        0xa9e3_e905, 0xfcef_a3f8, 0x676f_02d9, 0x8d2a_4c8a,
        0xfffa_3942, 0x8771_f681, 0x6d9d_6122, 0xfde5_380c,
        0xa4be_ea44, 0x4bde_cfa9, 0xf6bb_4b60, 0xbebf_bc70,
        0x289b_7ec6, 0xeaa1_27fa, 0xd4ef_3085, 0x0488_1d05,
        0xd9d4_d039, 0xe6db_99e5, 0x1fa2_7cf8, 0xc4ac_5665,
        0xf429_2244, 0x432a_ff97, 0xab94_23a7, 0xfc93_a039,
        0x655b_59c3, 0x8f0c_cc92, 0xffef_f47d, 0x8584_5dd1,
        0x6fa8_7e4f, 0xfe2c_e6e0, 0xa301_4314, 0x4e08_11a1,
        0xf753_7e82, 0xbd3a_f235, 0x2ad7_d2bb, 0xeb86_d391,
    ];

    for chunk in padded.chunks_exact(64) {
        let mut m = [0_u32; 16];
        for (i, c) in chunk.chunks_exact(4).enumerate() {
            m[i] = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        }

        let mut aa = a;
        let mut bb = b;
        let mut cc = c;
        let mut dd = d;

        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((bb & cc) | ((!bb) & dd), i),
                16..=31 => ((dd & bb) | ((!dd) & cc), (5 * i + 1) % 16),
                32..=47 => (bb ^ cc ^ dd, (3 * i + 5) % 16),
                _ => (cc ^ (bb | (!dd)), (7 * i) % 16),
            };

            let temp = dd;
            dd = cc;
            cc = bb;
            bb = bb.wrapping_add(
                aa.wrapping_add(f)
                    .wrapping_add(k[i])
                    .wrapping_add(m[g])
                    .rotate_left(s[i]),
            );
            aa = temp;
        }

        a = a.wrapping_add(aa);
        b = b.wrapping_add(bb);
        c = c.wrapping_add(cc);
        d = d.wrapping_add(dd);
    }

    let mut out = [0_u8; 16];
    out[0..4].copy_from_slice(&a.to_le_bytes());
    out[4..8].copy_from_slice(&b.to_le_bytes());
    out[8..12].copy_from_slice(&c.to_le_bytes());
    out[12..16].copy_from_slice(&d.to_le_bytes());
    hex::encode(out)
}

/// Verifies Pusher HTTP API request signature.
#[must_use]
pub fn verify_http_signature(
    method: &str,
    path: &str,
    query: &HashMap<String, String>,
    body: &str,
    app_secret: &str,
) -> bool {
    let Some(provided_sig) = query.get("auth_signature") else {
        return false;
    };

    let mut filtered_params: Vec<(String, String)> = Vec::new();
    for (k, v) in query {
        if k != "auth_signature" && k != "body_md5" && k != "appId" && k != "appKey" && k != "channelName" {
            filtered_params.push((k.clone(), v.clone()));
        }
    }

    if !body.is_empty() {
        let md5 = md5_hex(body.as_bytes());
        filtered_params.push(("body_md5".to_string(), md5));
    }

    filtered_params.sort_by(|a, b| a.0.cmp(&b.0));

    let formatted_query: Vec<String> = filtered_params
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    let query_string = formatted_query.join("&");

    let string_to_sign = format!("{method}\n{path}\n{query_string}");
    let expected_sig = hmac_sha256_hex(app_secret.as_bytes(), string_to_sign.as_bytes());

    expected_sig == *provided_sig
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_md5_rfc_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"a"), "0cc175b9c0f1b6a831c399e269772661");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_hex(b"message digest"),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );
        assert_eq!(
            md5_hex(b"abcdefghijklmnopqrstuvwxyz"),
            "c3fcd3d76192e4007dfb496cca67e13b"
        );
    }

    #[test]
    fn test_sign_and_verify_channel() {
        let key = "app_key";
        let secret = "app_secret";
        let sig = sign_channel("123.456", "private-chat", None, secret, key);
        assert!(verify_channel_auth("123.456", "private-chat", None, &sig, secret, key));
        assert!(!verify_channel_auth("123.457", "private-chat", None, &sig, secret, key));
    }
}
