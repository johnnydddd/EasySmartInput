//! 跨平台共用的中英混打自動補空白與顯示座標投影模組。
//!
//! Rust 引擎內部維持原始未補空白的字元與按鍵區間對應；顯示層透過本模組
//! 在漢字後緊接 ASCII 英文字母的位置自動補上單一空白，並同步換算 UTF-16
//! 選取範圍與 AI 提示區間，確保 macOS 與 Windows 行為完全一致。

use crate::{AiSelectionNotice, EngineResponse, InputMode, SelectionUtf16};

/// 判斷字元是否為支援自動補空白的漢字區段。
pub(crate) fn is_spacing_han(c: char) -> bool {
    matches!(
        c as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x323AF
    )
}

/// 計算中英混打文字補空白後的結果，並提供 UTF-16 範圍映射。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnglishWordSpacing {
    text: String,
    /// 記錄每一個插入空白在原始字串中的 UTF-16 位置。
    insertions: Vec<usize>,
}

impl EnglishWordSpacing {
    /// 針對原始文字建立補空白投影。
    pub fn new(original: &str) -> Self {
        let mut text = String::with_capacity(original.len());
        let mut insertions = Vec::new();
        let mut offset_utf16 = 0usize;
        let mut after_han = false;

        for ch in original.chars() {
            if after_han && ch.is_ascii_alphabetic() {
                text.push(' ');
                insertions.push(offset_utf16);
            }
            text.push(ch);
            offset_utf16 += ch.len_utf16();
            after_han = is_spacing_han(ch);
        }

        Self { text, insertions }
    }

    /// 取得補空白後的顯示文字。
    pub fn text(&self) -> &str {
        &self.text
    }

    /// 取出補空白後的字串擁有權。
    pub fn into_text(self) -> String {
        self.text
    }

    /// 將原始字串上的 UTF-16 選取範圍換算至補空白後的顯示字串。
    pub fn map_selection(&self, selection: &SelectionUtf16) -> SelectionUtf16 {
        let start = selection.location;
        let end = start.saturating_add(selection.length);
        let shift_start = self
            .insertions
            .iter()
            .take_while(|&&pos| pos < start || (pos == start && selection.length > 0))
            .count();
        let shift_end = self.insertions.iter().take_while(|&&pos| pos < end).count();
        let adjusted_start = start + shift_start;
        let adjusted_end = end + shift_end;
        SelectionUtf16 {
            location: adjusted_start,
            length: adjusted_end.saturating_sub(adjusted_start),
        }
    }

    /// 格式化即將送出的文字，並正確豁免全英文模式、原文候選與快捷片語內容。
    pub fn format_commit(
        commit: &str,
        mode: InputMode,
        snippet_expansion: Option<&str>,
        is_raw_candidate: bool,
    ) -> String {
        if mode != InputMode::Mixed || is_raw_candidate {
            return commit.to_owned();
        }
        if let Some(expansion) = snippet_expansion {
            if let Some(prefix) = commit.strip_suffix(expansion) {
                let mut formatted = Self::new(prefix).into_text();
                formatted.push_str(expansion);
                return formatted;
            }
        }
        Self::new(commit).into_text()
    }
}

/// 供平台顯示層直接使用的組字與送字投影結果。
#[derive(Debug, Clone)]
pub struct DisplayProjection {
    pub preedit: String,
    pub selection_utf16: SelectionUtf16,
    pub commit_text: Option<String>,
    pub ai_selection_notice: Option<AiSelectionNotice>,
}

/// 將引擎回應投影為已套用中英間距與選取換算的顯示資料。
pub fn project_display_response(
    response: &EngineResponse,
    commit_mode: InputMode,
    snippet_expansion: Option<&str>,
    is_raw_candidate: bool,
) -> DisplayProjection {
    let commit_text = response.commit_text.as_deref().map(|commit| {
        EnglishWordSpacing::format_commit(commit, commit_mode, snippet_expansion, is_raw_candidate)
    });

    if response.input_mode == InputMode::Mixed && !response.preedit.is_empty() {
        let spacing = EnglishWordSpacing::new(&response.preedit);
        let selection_utf16 = spacing.map_selection(&response.selection_utf16);
        let ai_selection_notice =
            response
                .ai_selection_notice
                .as_ref()
                .map(|notice| AiSelectionNotice {
                    kind: notice.kind,
                    text: notice.text.clone(),
                    range_utf16: spacing.map_selection(&notice.range_utf16),
                });
        DisplayProjection {
            preedit: spacing.into_text(),
            selection_utf16,
            commit_text,
            ai_selection_notice,
        }
    } else {
        DisplayProjection {
            preedit: response.preedit.clone(),
            selection_utf16: response.selection_utf16.clone(),
            commit_text,
            ai_selection_notice: response.ai_selection_notice.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AiSelectionKind;

    #[test]
    fn inserts_space_after_han_before_ascii_letter() {
        let spacing = EnglishWordSpacing::new("使用Python開發API");
        assert_eq!(spacing.text(), "使用 Python開發 API");
    }

    #[test]
    fn preserves_existing_space_and_digits() {
        assert_eq!(EnglishWordSpacing::new("共12.5公斤").text(), "共12.5公斤");
        assert_eq!(EnglishWordSpacing::new("使用 Python").text(), "使用 Python");
    }

    #[test]
    fn maps_utf16_selection_and_surrogate_pairs() {
        // 𠮷 為代理對（2 個 UTF-16 code units），後面緊接 A 會插入空白
        let spacing = EnglishWordSpacing::new("𠮷A中B");
        assert_eq!(spacing.text(), "𠮷 A中 B");
        // 原 "A" 位於 UTF-16 位置 2，長度 1 → 投影後位置 3，長度 1
        let mapped = spacing.map_selection(&SelectionUtf16 {
            location: 2,
            length: 1,
        });
        assert_eq!(mapped.location, 3);
        assert_eq!(mapped.length, 1);
        // 游標位於原字串位置 2（零長度）維持在插入空白之前
        let caret = spacing.map_selection(&SelectionUtf16 {
            location: 2,
            length: 0,
        });
        assert_eq!(caret.location, 2);
        assert_eq!(caret.length, 0);
    }

    #[test]
    fn format_commit_exempts_snippet_and_raw_and_english_mode() {
        assert_eq!(
            EnglishWordSpacing::format_commit(
                "使用APIhttps://example.com",
                InputMode::Mixed,
                Some("https://example.com"),
                false
            ),
            "使用 APIhttps://example.com"
        );
        assert_eq!(
            EnglishWordSpacing::format_commit("使用API", InputMode::Mixed, None, true),
            "使用API"
        );
        assert_eq!(
            EnglishWordSpacing::format_commit("使用API", InputMode::English, None, false),
            "使用API"
        );
    }

    #[test]
    fn project_display_response_maps_ai_notice() {
        let mut response = EngineResponse {
            preedit: "使用API測試".into(),
            selection_utf16: SelectionUtf16 {
                location: 5,
                length: 2,
            },
            ai_selection_notice: Some(AiSelectionNotice {
                kind: AiSelectionKind::Selected,
                text: "測試".into(),
                range_utf16: SelectionUtf16 {
                    location: 5,
                    length: 2,
                },
            }),
            ..EngineResponse::default()
        };
        response.commit_text = Some("使用API測試".into());
        let projected = project_display_response(&response, InputMode::Mixed, None, false);
        assert_eq!(projected.preedit, "使用 API測試");
        assert_eq!(projected.selection_utf16.location, 6);
        assert_eq!(projected.selection_utf16.length, 2);
        assert_eq!(projected.commit_text.as_deref(), Some("使用 API測試"));
        let notice = projected.ai_selection_notice.unwrap();
        assert_eq!(notice.range_utf16.location, 6);
        assert_eq!(notice.range_utf16.length, 2);
    }
}
