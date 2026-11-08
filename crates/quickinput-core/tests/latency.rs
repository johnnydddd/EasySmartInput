mod common;
use common::*;
use quickinput_core::*;
use std::time::{Duration, Instant};

#[test]
#[ignore = "release-mode benchmark; run explicitly on the target Mac"]
fn warm_key_latency() {
    let (mut e, _temp) = engine();
    let tokens = ["g3m/4", "Python", "d9 z8 ", "c.42j0 ", "API", "getUserById"];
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
