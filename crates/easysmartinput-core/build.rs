#[path = "src/domain_index.rs"]
mod domain_index;
use std::{env, fs, path::PathBuf};

fn main() {
    let source = "../../resources/dictionaries/domains.tsv";
    println!("cargo:rerun-if-changed={source}");
    println!("cargo:rerun-if-changed=src/domain_index.rs");
    let text = fs::read_to_string(source).unwrap();
    let mut buckets = vec![Vec::new(); domain_index::BUCKETS];
    let mut offset = 0u32;
    for line in text.split_inclusive('\n') {
        let (reading, _) = line.split_once('\t').unwrap();
        buckets[domain_index::bucket(reading)].push(offset);
        offset = offset.checked_add(line.len() as u32).unwrap();
    }
    let mut index = domain_index::HEADER.to_vec();
    let mut position = 0u32;
    for bucket in &buckets {
        index.extend(position.to_le_bytes());
        position += bucket.len() as u32;
    }
    index.extend(position.to_le_bytes());
    for offset in buckets.into_iter().flatten() {
        index.extend(offset.to_le_bytes());
    }
    // One immutable file keeps the lookup table and its text in sync.
    index.extend(text.as_bytes());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("domains.tmp"), index).unwrap();
    fs::rename(out.join("domains.tmp"), out.join("domains.bin")).unwrap();
}
