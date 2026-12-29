// Keep offsets in little-endian form so the index can be read directly from
// the mapped resource without allocating a dictionary in each input session.
pub const BUCKETS: usize = 1 << 18;
pub const HEADER: &[u8; 8] = b"ESDM\x03\x00\x00\x00";

/// Encode a canonical Zhuyin symbol or syllable separator into one printable
/// ASCII byte (`0x20..=0x49`), independent of keyboard layout and disjoint
/// from `\t` / `\n` record delimiters.
pub fn encode_symbol(symbol: char) -> Option<u8> {
    match symbol {
        ' ' => Some(b' '),
        // Unicode Bopomofo block U+3105..=U+3129 ends at 'ㄩ' (after 'ㄦ').
        'ㄅ'..='ㄩ' => Some(0x21 + (symbol as u32 - 'ㄅ' as u32) as u8),
        'ˊ' => Some(0x46),
        'ˇ' => Some(0x47),
        'ˋ' => Some(0x48),
        '˙' => Some(0x49),
        _ => None,
    }
}

pub fn bucket(encoded_reading: &[u8]) -> usize {
    let hash = encoded_reading.iter().fold(2166136261u32, |hash, &byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16777619)
    });
    hash as usize % BUCKETS
}
