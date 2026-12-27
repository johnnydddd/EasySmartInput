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

#[test]
#[ignore = "release-mode benchmark; run explicitly on the target Mac"]
fn paragraph_latency() {
    for (name, raw, expected) in [
        (
            "Chinese",
            "ji3y94hk4g454cjo4gj bj4y42j/4vm03y4ej/ s/6".repeat(15),
            "我在測試智慧輸入自動選字功能".repeat(15),
        ),
        (
            "Mixed",
            "g3m/4Pythonru03gl3APIz8 g/ ".repeat(15),
            "使用Python減少API發生".repeat(15),
        ),
    ] {
        let (mut engine, _temp) = engine();
        let mut timings = Vec::new();
        let mut non_tone_timings = Vec::new();
        for _ in 0..3 {
            engine.handle(InputEvent::Reset);
            for character in raw.chars() {
                let key = if character == ' ' {
                    KeyStroke::space()
                } else {
                    KeyStroke::character(character)
                };
                let start = Instant::now();
                let result = engine.handle(InputEvent::Key(key));
                let elapsed = start.elapsed();
                timings.push(elapsed);
                if !matches!(character, '3' | '4' | '6' | '7' | ' ') {
                    non_tone_timings.push(elapsed);
                }
                assert!(result.commit_text.is_none());
            }
            assert_eq!(
                press(&mut engine, Key::Enter).commit_text.as_deref(),
                Some(expected.as_str())
            );
        }
        timings.sort_unstable();
        non_tone_timings.sort_unstable();
        println!(
            "{name}: {} samples, P50 {:.3} ms, P95 {:.3} ms, max {:.3} ms, non-tone P95 {:.3} ms",
            timings.len(),
            timings[timings.len() / 2].as_secs_f64() * 1000.,
            timings[timings.len() * 95 / 100].as_secs_f64() * 1000.,
            timings.last().unwrap().as_secs_f64() * 1000.,
            non_tone_timings[non_tone_timings.len() * 95 / 100].as_secs_f64() * 1000.
        );
    }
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

#[test]
#[ignore = "release-mode benchmark; run explicitly on the target Mac"]
fn all_professional_packs_latency() {
    let (mut engine, _temp) = engine();
    let raw = "ji3y94hk4g454cjo4gj bj4y42j/4vm03y4ej/ s/6".repeat(15);
    for enabled in [false, true] {
        let preferences = InputPreferences {
            software_terms: enabled,
            finance_terms: enabled,
            medical_terms: enabled,
            legal_terms: enabled,
            additional_domains: if enabled { u64::from(u16::MAX) } else { 0 },
            ..Default::default()
        };
        engine.handle(InputEvent::UpdatePreferences { preferences });
        engine.handle(InputEvent::Reset);
        let mut timings = Vec::new();
        for c in raw.chars() {
            let key = if c == ' ' {
                KeyStroke::space()
            } else {
                KeyStroke::character(c)
            };
            let start = Instant::now();
            let result = engine.handle(InputEvent::Key(key));
            timings.push(start.elapsed());
            assert!(result.error.is_none() && result.commit_text.is_none());
        }
        let text = press(&mut engine, Key::Enter).commit_text.unwrap();
        timings.sort_unstable();
        println!(
            "All domains {enabled}, P50 {:?}, P95 {:?}, sample {}",
            timings[timings.len() / 2],
            timings[timings.len() * 95 / 100],
            text.chars().take(14).collect::<String>()
        );
        assert_eq!(text, "我在測試智慧輸入自動選字功能".repeat(15));
    }
}
