#[path = "src/domain_index.rs"]
mod domain_index;
use std::{env, fs, path::PathBuf};

fn main() {
    let source = "../../resources/dictionaries/domains.tsv";
    println!("cargo:rerun-if-changed={source}");
    println!("cargo:rerun-if-changed=src/domain_index.rs");
    let text = fs::read_to_string(source).unwrap();
    let mut buckets = vec![Vec::new(); domain_index::BUCKETS];
    let mut payload = Vec::with_capacity(text.len() * 2 / 3);
    let mut encoded = Vec::with_capacity(64);
    for (line_number, line) in text.lines().enumerate() {
        let number = line_number + 1;
        let (reading, rest) = line
            .split_once('\t')
            .unwrap_or_else(|| panic!("Missing reading separator at {source}:{number}"));
        let (bits, word) = rest
            .split_once('\t')
            .unwrap_or_else(|| panic!("Missing mask separator at {source}:{number}"));
        let mask: u64 = bits
            .parse()
            .unwrap_or_else(|_| panic!("Invalid domain bitmask at {source}:{number}"));
        assert!(mask != 0, "Zero domain bitmask at {source}:{number}");
        assert!(
            !word.is_empty() && !word.chars().any(char::is_control),
            "Invalid or control character in word at {source}:{number}"
        );
        encoded.clear();
        for symbol in reading.chars() {
            encoded.push(domain_index::encode_symbol(symbol).unwrap_or_else(|| {
                panic!("Unsupported Zhuyin symbol {symbol:?} at {source}:{number}")
            }));
        }
        assert!(
            !encoded.is_empty(),
            "Empty encoded reading at {source}:{number}"
        );
        let offset = u32::try_from(payload.len()).unwrap();
        buckets[domain_index::bucket(&encoded)].push(offset);
        payload.extend_from_slice(&encoded);
        payload.push(b'\t');
        payload.extend_from_slice(bits.as_bytes());
        payload.push(b'\t');
        payload.extend_from_slice(word.as_bytes());
        payload.push(b'\n');
    }
    let mut index = domain_index::HEADER.to_vec();
    let mut position = 0u32;
    for bucket in &buckets {
        index.extend(position.to_le_bytes());
        let len = u32::try_from(bucket.len()).unwrap();
        position = position.checked_add(len).unwrap();
    }
    index.extend(position.to_le_bytes());
    for offset in buckets.into_iter().flatten() {
        index.extend(offset.to_le_bytes());
    }
    // One immutable file keeps the lookup table and its compact records in sync.
    index.extend_from_slice(&payload);
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("domains.tmp"), index).unwrap();
    fs::rename(out.join("domains.tmp"), out.join("domains.bin")).unwrap();
}
