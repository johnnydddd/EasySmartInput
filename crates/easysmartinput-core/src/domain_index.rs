// Keep offsets in little-endian form so the index can be read directly from
// the mapped resource without allocating a dictionary in each input session.
pub const BUCKETS: usize = 1 << 19;
pub const HEADER: &[u8; 8] = b"ESDM\x02\x00\x00\x00";

pub fn bucket(reading: &str) -> usize {
    let hash = reading.bytes().fold(2166136261u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16777619)
    });
    hash as usize % BUCKETS
}
