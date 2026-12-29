pub(crate) fn emoji_suffix(text: &str) -> Option<(&str, &'static str)> {
    const GROUPS: &[(&str, &str)] = &[
        ("開心 高興 快樂", "😊 😄 🥳"),
        ("大笑 哈哈 笑死", "😂 🤣 😆"),
        ("微笑 笑臉", "🙂 😊 😁"),
        ("難過 傷心 哭哭", "😢 😭 🥺"),
        ("生氣 火大", "😡 😤 🤬"),
        ("傻眼 無言", "🙄 😑 🤦"),
        ("驚訝 天啊", "😮 😱 🤯"),
        ("害羞 臉紅", "😳 ☺️ 🫣"),
        ("謝謝 感謝 感恩", "🙏 🫶 💐"),
        ("抱歉 對不起", "🙇 🙏 🥺"),
        ("愛心 愛你 喜歡", "❤️ 🥰 💕"),
        ("抱抱 擁抱", "🤗 🫂"),
        ("你好 掰掰 再見", "👋 🙋"),
        ("早安 早上好", "🌞 ☀️ ☕"),
        ("晚安 睡覺", "🌙 😴 💤"),
        ("加油 努力", "💪 🔥 ✊"),
        ("恭喜 慶祝", "🎉 🥳 🎊"),
        ("生日快樂 生日", "🎂 🎁 🎈"),
        ("新年快樂 過年", "🧧 🎆 🐉"),
        ("聖誕快樂 聖誕節", "🎄 🎅 🎁"),
        ("太棒了 太棒 好棒 讚", "👍 👏 💯"),
        ("收到 沒問題 同意", "👌 👍 ✅"),
        ("完成 成功", "✅ 🎉 🙌"),
        ("注意 警告", "⚠️ 🚨"),
        ("可愛", "🥰 😍 🥹"),
        ("好累 累了", "😮‍💨 😵‍💫 🥱"),
        ("咖啡", "☕ 🧋"),
        ("啤酒 乾杯", "🍻 🍺 🥂"),
        ("吃飯 美食", "🍚 🍜 🍱"),
        ("蛋糕", "🍰 🎂"),
        ("貓咪 小貓 貓", "🐱 😻 🐈"),
        ("狗狗 小狗 狗", "🐶 🐕"),
        ("下雨 雨天", "🌧️ ☔"),
        ("太陽 晴天", "☀️ 🌤️"),
        ("彩虹", "🌈"),
        ("星星", "⭐ 🌟 ✨"),
        ("火箭", "🚀"),
        ("旅行 旅遊", "✈️ 🧳 🌏"),
        ("拍照 相機", "📸 📷"),
        ("工作 上班", "💻 💼"),
        ("電話", "📞 📱"),
        ("台灣 臺灣", "🇹🇼"),
    ];
    GROUPS.iter().find_map(|(words, icons)| {
        words
            .split_whitespace()
            .find_map(|word| text.strip_suffix(word).map(|prefix| (prefix, *icons)))
    })
}

use crate::{
    domain_index::{bucket, encode_symbol, BUCKETS, HEADER},
    phonetics::emit_dachen_reading,
};

use memmap2::Mmap;
use std::{fs::File, path::Path};

pub(crate) struct Domains {
    data: Mmap,
    text_start: usize,
}

const MAX_BUCKET_SCAN: usize = 512;
const MAX_RECORD_BYTES: usize = 512;

fn offset(bytes: &[u8], i: usize) -> Option<usize> {
    let start = i.checked_mul(4)?;
    Some(u32::from_le_bytes(bytes.get(start..)?.get(..4)?.try_into().ok()?) as usize)
}

impl Domains {
    pub(crate) fn open(root: &Path) -> Option<Self> {
        let file = File::open(root.join("dictionaries/domains.bin"));
        #[cfg(test)]
        let file = file.or_else(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                File::open(Path::new(env!("OUT_DIR")).join("domains.bin"))
            } else {
                Err(error)
            }
        });
        let file = file.ok()?;
        if !file.metadata().ok()?.is_file() {
            return None;
        }
        // SAFETY: the signed bundle is immutable. Updates replace the bundle,
        // never truncate a mapped file. Build outputs are also replaced atomically.
        let data = unsafe { Mmap::map(&file).ok()? };
        let body = data.strip_prefix(HEADER)?;
        let count = offset(body, BUCKETS)?;
        let text_start = BUCKETS.checked_add(1)?.checked_add(count)?.checked_mul(4)?;
        (HEADER.len().checked_add(text_start)? < data.len()).then_some(Self { data, text_start })
    }

    pub(crate) fn matches<'a>(
        &'a self,
        reading: &'a str,
        mask: u64,
    ) -> impl Iterator<Item = &'a str> {
        // A professional candidate covers at most twelve syllables. Four
        // encoded symbols and a separator (one byte each) fit every syllable.
        let mut encoded = [0u8; 12 * 5];
        let mut length = 0;
        let valid = emit_dachen_reading(reading, |symbol| {
            *encoded.get_mut(length)? = encode_symbol(symbol)?;
            length += 1;
            Some(())
        })
        .is_some();
        let slot = bucket(&encoded[..length]);
        let data = &self.data[HEADER.len()..];
        let start = if valid {
            offset(data, slot).unwrap_or(0)
        } else {
            0
        };
        let end = if valid {
            offset(data, slot + 1).unwrap_or(0)
        } else {
            0
        }
        .min((self.text_start / 4).saturating_sub(BUCKETS + 1));
        (start..end).take(MAX_BUCKET_SCAN).filter_map(move |i| {
            let entry_slot = BUCKETS.checked_add(1)?.checked_add(i)?;
            let pos = offset(data, entry_slot)?;
            let rest = data.get(self.text_start.checked_add(pos)?..)?;
            let window = &rest[..rest.len().min(MAX_RECORD_BYTES)];
            let end = window.iter().position(|&byte| byte == b'\n')?;
            let line = &window[..end];
            let tab = line.iter().position(|&byte| byte == b'\t')?;
            if line[..tab] != encoded[..length] {
                return None;
            }
            let fields = std::str::from_utf8(&line[tab + 1..]).ok()?;
            let (bits, word) = fields.split_once('\t')?;
            if word.is_empty() || word.chars().any(char::is_control) {
                return None;
            }
            (bits.parse::<u64>().ok()? & mask != 0).then_some(word)
        })
    }
}

#[cfg(test)]
mod tests {
    const SOFTWARE: &[(&str, &str)] = &[
        ("1j4gj3", "部署"),
        ("dj94fm3", "快取"),
        ("bj/6fu4", "容器"),
        ("j4ru04", "物件"),
        ("c06g4", "函式"),
        ("1u04gj4", "變數"),
        ("1u0 u4", "編譯"),
        ("tj6hji4", "除錯"),
        ("56vu/6vm4", "執行緒"),
        ("y xul4dj4", "資料庫"),
        ("n4zj6fu4", "伺服器"),
        ("ru4u4wu3", "記憶體"),
        ("zo wj/61j4", "非同步"),
        ("1031p3dj/454", "版本控制"),
        ("vu; u wl4ru04", "相依套件"),
        ("x8 fm3fu/3fu.6", "拉取請求"),
    ];

    const FINANCE: &[(&str, &str)] = &[
        ("ej3ru84", "股價"),
        ("ej3xu4", "股利"),
        ("ej3vu6", "股息"),
        ("ej3g4", "股市"),
        ("bj/6y ", "融資"),
        ("bj/6fm04", "融券"),
        ("rmp vu04", "均線"),
        ("vu04rup xu.6", "現金流"),
        ("56xu4xm4", "殖利率"),
        ("1p3u41u3", "本益比"),
        ("t/6rul xu;4", "成交量"),
        ("wu/6njp3", "停損"),
        ("wu/6xu4", "停利"),
        ("tj6fm06vu6", "除權息"),
        ("ao3ej3u/6m6", "每股盈餘"),
        ("y t03qo454", "資產配置"),
    ];

    const MEDICAL: &[(&str, &str)] = &[
        ("1u/4xu4", "病歷"),
        ("tj3z; ", "處方"),
        ("ru4xu;4", "劑量"),
        ("vu,3u8 ", "血壓"),
        ("vu,3w;6", "血糖"),
        ("vup xm4", "心率"),
        ("5p32j04", "診斷"),
        ("ru03wu3", "檢體"),
        ("zj4ru04", "復健"),
        ("ap65p3", "門診"),
        ("d;4g/ nj4", "抗生素"),
        ("u62l3nj4", "胰島素"),
        ("vup 2u04wj6", "心電圖"),
        ("w;6sul41u/4", "糖尿病"),
        ("au03u4z03u/4", "免疫反應"),
        ("2u04sl32j04h/6", "電腦斷層"),
    ];

    const LEGAL: &[(&str, &str)] = &[
        ("fm06xu4", "權利"),
        ("fu4m, ", "契約"),
        ("nj4nj/4", "訴訟"),
        ("g;4nj4", "上訴"),
        ("d;4el4", "抗告"),
        ("h962u/4", "裁定"),
        ("q04rm,6", "判決"),
        ("594fm06", "債權"),
        ("594j4", "債務"),
        ("fup fm06", "侵權"),
        ("rm35/4", "舉證"),
        ("2; g4bp6", "當事人"),
        ("ej03vu86fm06", "管轄權"),
        ("njp3c94qo6t;6", "損害賠償"),
        ("fu;65456vu/6", "強制執行"),
        ("vul au,4g6vul4", "消滅時效"),
    ];

    use crate::{Engine, EngineConfig, InputEvent, InputPreferences, KeyStroke};
    use std::path::PathBuf;

    #[test]
    fn every_professional_reading_is_selectable() {
        let profile = tempfile::tempdir().unwrap();
        let mut engine = Engine::new(EngineConfig {
            resource_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources"),
            user_data_dir: profile.path().into(),
        })
        .unwrap();
        let preferences = InputPreferences {
            software_terms: true,
            finance_terms: true,
            medical_terms: true,
            legal_terms: true,
            ..Default::default()
        };
        engine.handle(InputEvent::UpdatePreferences { preferences });
        for &(keys, expected) in SOFTWARE.iter().chain(FINANCE).chain(MEDICAL).chain(LEGAL) {
            let mut result = engine.handle(InputEvent::Reset);
            for key in keys.chars() {
                result = engine.handle(InputEvent::Key(if key == ' ' {
                    KeyStroke::space()
                } else {
                    KeyStroke::character(key)
                }));
            }
            assert_eq!(result.preedit, expected, "{keys}");
            assert_eq!(result.candidates[0].display_text.as_deref(), Some(expected));
        }
    }
}

#[cfg(test)]
mod index_tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    #[test]
    fn all_domain_entries_are_reachable_and_scoped() {
        let mut seen = HashSet::new();
        let catalog: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../../../resources/dictionaries/domains.json"))
                .unwrap();
        let mut masks = HashMap::new();
        let mut counts = [0usize; 64];
        let domains =
            Domains::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources")).unwrap();
        let source = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/dictionaries/domains.tsv"),
        )
        .unwrap();
        for line in source.lines() {
            let (reading, rest) = line.split_once('\t').unwrap();
            let keys = crate::phonetics::zhuyin_to_dachen_keys(reading).unwrap();
            let (bits, word) = rest.split_once('\t').unwrap();
            let mask: u64 = bits.parse().unwrap();
            assert_ne!(mask, 0);
            assert!(seen.insert((reading, word)), "{line}");
            assert_eq!(
                crate::phonetics::normalize_zhuyin(reading).as_deref(),
                Some(reading)
            );
            let first = masks.insert(word, mask);
            assert!(first.is_none_or(|previous| previous == mask), "{word}");
            assert!(crate::recognizer::phonetic_sequence(&keys), "{line}");
            assert_eq!(
                keys.matches(['3', '4', '6', '7', ' ']).count(),
                word.chars().count(),
                "{line}"
            );
            assert!(domains.matches(&keys, mask).any(|w| w == word), "{line}");
            assert!(!domains.matches(&keys, !mask).any(|w| w == word), "{line}");
            for (index, count) in counts.iter_mut().enumerate() {
                if first.is_none() && mask & (1 << index) != 0 {
                    *count += 1;
                }
            }
        }
        for pack in &catalog {
            let id = pack["id"].as_u64().unwrap() as usize;
            assert!(counts[id] > 0);
            assert_eq!(counts[id], pack["count"].as_u64().unwrap() as usize);
            counts[id] = 0;
        }
        assert_eq!(counts, [0; 64]);
        println!(
            "Verified {} distinct terms in {} packs",
            masks.len(),
            catalog.len()
        );
    }

    #[test]
    fn compact_symbol_encoding_is_injective_and_delimiter_safe() {
        let mut bytes = HashSet::new();
        for ch in "ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙㄧㄨㄩㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦˊˇˋ˙ "
            .chars()
        {
            let encoded = encode_symbol(ch).expect("canonical Zhuyin symbol must encode");
            assert!(encoded.is_ascii() && encoded >= b' ');
            assert_ne!(encoded, b'\t');
            assert_ne!(encoded, b'\n');
            assert!(bytes.insert(encoded), "duplicate encoding for {ch:?}");
        }
        assert_eq!(bytes.len(), 42);
        for invalid in ['\0', '\t', '\n', 'ˉ', 'a', '1', '中'] {
            assert!(encode_symbol(invalid).is_none(), "{invalid:?}");
        }
    }

    #[test]
    fn adversarial_domain_files_fail_closed_without_panicking() {
        let dir = tempfile::tempdir().unwrap();
        let dict_dir = dir.path().join("dictionaries");
        std::fs::create_dir_all(&dict_dir).unwrap();
        let bin_path = dict_dir.join("domains.bin");

        // Directory in place of domains.bin must fail closed without mapping.
        std::fs::create_dir_all(&bin_path).unwrap();
        assert!(Domains::open(dir.path()).is_none());
        std::fs::remove_dir_all(&bin_path).unwrap();

        // Empty file, legacy v2 header, and overflowing count must be rejected.
        for bad in [Vec::new(), b"ESDM\x02\x00\x00\x00".to_vec(), {
            let mut v = HEADER.to_vec();
            v.resize(HEADER.len() + BUCKETS * 4, 0);
            v.extend_from_slice(&u32::MAX.to_le_bytes());
            v
        }] {
            std::fs::write(&bin_path, bad).unwrap();
            assert!(Domains::open(dir.path()).is_none());
        }

        // Crafted v3 file with CRLF/control character, out-of-bounds offset,
        // unterminated oversized record, and one valid record in the same bucket.
        let reading: Vec<u8> = "ㄅㄨˋ ㄕㄨˇ"
            .chars()
            .map(|c| encode_symbol(c).unwrap())
            .collect();
        let slot = bucket(&reading);
        let mut payload = Vec::new();
        let crlf_off = payload.len() as u32;
        payload.extend_from_slice(&reading);
        payload.extend_from_slice(b"\t1\t\xE9\x83\xA8\xE7\xBD\xB2\r\n");
        let giant_off = payload.len() as u32;
        payload.extend_from_slice(&reading);
        payload.push(b'\t');
        payload.extend(std::iter::repeat_n(b'1', MAX_RECORD_BYTES + 64));
        payload.extend_from_slice(b"\t\xE5\xBF\xAB\xE5\x8F\x96\n");
        let valid_off = payload.len() as u32;
        payload.extend_from_slice(&reading);
        payload.extend_from_slice(b"\t1\t\xE9\x83\xA8\xE7\xBD\xB2\n");

        let mut crafted = HEADER.to_vec();
        for i in 0..=BUCKETS {
            let pos: u32 = if i <= slot { 0 } else { 4 };
            crafted.extend_from_slice(&pos.to_le_bytes());
        }
        for off in [crlf_off, u32::MAX, giant_off, valid_off] {
            crafted.extend_from_slice(&off.to_le_bytes());
        }
        crafted.extend_from_slice(&payload);
        std::fs::write(&bin_path, crafted).unwrap();

        let domains = Domains::open(dir.path()).unwrap();
        let results: Vec<&str> = domains.matches("1j4gj3", 1).collect();
        assert_eq!(results, vec!["部署"]);
        // Overlong query (>60 encoded symbols) must reject rather than prefix-match.
        let overlong = "1j4gj3".repeat(20);
        assert_eq!(domains.matches(&overlong, u64::MAX).count(), 0);
    }
}
