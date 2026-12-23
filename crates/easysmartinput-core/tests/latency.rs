mod common;
use common::*;
use easysmartinput_core::*;
use std::time::{Duration, Instant};

#[test]
#[ignore = "release-mode benchmark; run explicitly on the target Mac"]
fn warm_key_latency() {
    measure(&["g3m/4", "Python", "d9 z8 ", "c.42j0 ", "API", "getUserById"]);
}

#[test]
#[ignore = "release-mode benchmark; run explicitly on the target Mac"]
fn long_composition_latency() {
    measure(&["g3m/4t/6g4d9 z8 c.42j0 g4"]);
}

fn measure(tokens: &[&str]) {
    let (mut e, _temp) = engine();
    let mut timings = Vec::new();
    for round in 0..220 {
        for token in tokens {
            e.handle(InputEvent::Reset);
            for c in token.chars() {
                let key = if c == ' ' {
                    KeyStroke::space()
                } else {
                    KeyStroke::character(c)
                };
                let start = Instant::now();
                let r = e.handle(InputEvent::Key(key));
                assert!(r.error.is_none());
                if round >= 20 {
                    timings.push(start.elapsed());
                }
            }
            e.handle(InputEvent::Commit);
        }
    }
    timings.sort_unstable();
    let p95 = timings[timings.len() * 95 / 100];
    println!(
        "samples={} p95={:.3} ms max={:.3} ms",
        timings.len(),
        p95.as_secs_f64() * 1000.0,
        timings.last().unwrap().as_secs_f64() * 1000.0
    );
    assert!(
        p95 < Duration::from_millis(10),
        "Per-key p95 exceeds 10 ms: {p95:?}"
    );
}

#[test]
#[ignore = "release-mode benchmark; run explicitly on the target Mac"]
fn shared_dictionary_session_startup() {
    use std::path::PathBuf;
    let resources = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources");
    let profile = tempfile::tempdir().unwrap();
    let start = Instant::now();
    let first = ChewingBackend::open(&resources, profile.path()).unwrap();
    let cold = start.elapsed();
    let mut timings = Vec::new();
    for _ in 0..30 {
        let start = Instant::now();
        let _backend = ChewingBackend::open(&resources, profile.path()).unwrap();
        timings.push(start.elapsed());
    }
    drop(first);
    timings.sort_unstable();
    println!(
        "dictionary first={:.3}ms shared median={:.3}ms",
        cold.as_secs_f64() * 1000.0,
        timings[timings.len() / 2].as_secs_f64() * 1000.0
    );
}
