use encoding_rs::{GB18030, GBK};

use crate::models::TextEncoding;

/// 按指定字符集严格编码文本，遇到无法表示的字符返回错误
pub fn encode_text(text: &str, encoding: TextEncoding) -> Result<Vec<u8>, String> {
    match encoding {
        TextEncoding::Utf8 => Ok(text.as_bytes().to_vec()),
        TextEncoding::Gbk => {
            let (bytes, _, had_unmappable) = GBK.encode(text);
            if had_unmappable {
                return Err("文本包含所选编码无法表示的字符".to_string());
            }
            Ok(bytes.into_owned())
        }
        TextEncoding::Gb18030 => {
            let (bytes, _, had_unmappable) = GB18030.encode(text);
            if had_unmappable {
                return Err("文本包含所选编码无法表示的字符".to_string());
            }
            Ok(bytes.into_owned())
        }
    }
}

/// 解析十六进制字符串为字节数组（自动忽略空白和常见分隔符）
pub fn parse_hex(value: &str) -> Result<Vec<u8>, String> {
    let compact: String = value
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    if compact.is_empty() {
        return Err("发送内容为空".to_string());
    }
    if !compact.len().is_multiple_of(2) {
        return Err("HEX 长度必须为偶数".to_string());
    }
    let mut bytes = Vec::with_capacity(compact.len() / 2);
    let raw = compact.as_bytes();
    for &[hi_ch, lo_ch] in raw.as_chunks::<2>().0 {
        let hi = hex_nibble(hi_ch)?;
        let lo = hex_nibble(lo_ch)?;
        bytes.push((hi << 4) | lo);
    }
    Ok(bytes)
}

/// 将字节数组格式化为大写空格分隔的十六进制字符串
pub fn format_hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    const TABLE: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(bytes.len() * 3 - 1);
    for (idx, &b) in bytes.iter().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        out.push(TABLE[(b >> 4) as usize] as char);
        out.push(TABLE[(b & 0x0F) as usize] as char);
    }
    out
}

/// 将发送请求的 text/hex 统一解析为字节数组
pub fn resolve_payload_bytes(
    hex: Option<&str>,
    text: Option<&str>,
    encoding: TextEncoding,
) -> Result<Vec<u8>, String> {
    if let Some(t) = text {
        if !t.is_empty() {
            return encode_text(t, encoding);
        }
    }
    if let Some(h) = hex {
        if !h.trim().is_empty() {
            return parse_hex(h);
        }
    }
    Err("发送内容为空".to_string())
}

fn hex_nibble(b: u8) -> Result<u8, String> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err("包含非法 HEX 字符".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_utf8_gbk_gb18030() {
        assert_eq!(encode_text("品名", TextEncoding::Utf8).unwrap(), "品名".as_bytes());
        let gbk = encode_text("品名", TextEncoding::Gbk).unwrap();
        assert_eq!(format_hex(&gbk), "C6 B7 C3 FB");
        let gb18030 = encode_text("品名", TextEncoding::Gb18030).unwrap();
        assert_eq!(format_hex(&gb18030), "C6 B7 C3 FB");
        // Emoji 无法用 GBK 表示，但可以用 GB18030 表示
        assert!(encode_text("😀", TextEncoding::Gbk).is_err());
        assert!(encode_text("😀", TextEncoding::Gb18030).is_ok());
    }

    #[test]
    fn test_hex_parse_and_format() {
        let bytes = parse_hex("00 7f ff").unwrap();
        assert_eq!(bytes, vec![0x00, 0x7f, 0xff]);
        assert_eq!(format_hex(&bytes), "00 7F FF");
        assert!(parse_hex("0A 1").is_err());
        assert!(parse_hex("   ").is_err());
    }
}
