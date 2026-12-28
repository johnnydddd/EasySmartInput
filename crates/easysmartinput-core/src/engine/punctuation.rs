use super::{is_han, Engine, EngineResponse, InputMode, PunctuationWidth};

#[derive(Default)]
pub(super) struct SmartPunctuation {
    pub(super) closing: Vec<(char, char)>,
}

impl SmartPunctuation {
    pub(super) fn convert(&mut self, symbol: char, chinese: bool) -> char {
        if let Some(&(expected, close)) = self.closing.last() {
            if expected == symbol {
                self.closing.pop();
                return close;
            }
        }
        let width = if chinese {
            PunctuationWidth::Full
        } else {
            PunctuationWidth::Half
        };
        let close = match symbol {
            '(' => ')',
            '[' => ']',
            '{' => '}',
            '<' => '>',
            _ => return width.convert(symbol),
        };
        if self.closing.len() < 32 {
            self.closing.push((close, width.convert(close)));
        }
        width.convert(symbol)
    }
}

impl Engine {
    pub(super) fn confirm_sentence(&mut self, shift: bool) -> EngineResponse {
        let auto_punctuate = !shift
            && self.input_mode == InputMode::Mixed
            && self.token.settings.preferences.punctuation_width == PunctuationWidth::Smart
            && !self.buffer.pending_syllable;
        let mut response = self.commit(false, true);
        if auto_punctuate {
            if let Some(text) = &mut response.commit_text {
                complete_sentence(text);
            }
        }
        response
    }
}

fn complete_sentence(text: &mut String) {
    // Keep explicit punctuation, code, and whitespace as entered. A period
    // inside an ASCII word or number can be part of the sentence.
    if text.trim() != text || !text.chars().any(is_han) {
        return;
    }
    let mut previous = None;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if !(is_han(ch)
            || ch.is_ascii_alphanumeric()
            || ch == ' '
            || (ch == '.'
                && previous.is_some_and(|c: char| c.is_ascii_alphanumeric())
                && chars.peek().is_some_and(char::is_ascii_alphanumeric)))
        {
            return;
        }
        previous = Some(ch);
    }

    let boundary = ["但是", "然而", "所以", "因此", "否則"]
        .into_iter()
        .flat_map(|connector| text.match_indices(connector))
        .filter_map(|(index, connector)| {
            let before = &text[..index];
            let after = &text[index + connector.len()..];
            if sentence_mark(before.trim_end()) == Some('。') {
                sentence_mark(after.trim_start()).map(|mark| (before.trim_end().len(), mark))
            } else {
                None
            }
        })
        .min_by_key(|&(index, _)| index);
    if let Some((index, mark)) = boundary {
        // A typed space at the boundary already separates the clauses.
        if text.as_bytes().get(index) != Some(&b' ') {
            text.insert(index, '，');
        }
        text.push(mark);
    } else if let Some(mark) = sentence_mark(text) {
        text.push(mark);
    }
}

fn sentence_mark(text: &str) -> Option<char> {
    if text.chars().count() < 2 {
        return None;
    }
    if text.ends_with(['嗎', '呢'])
        || text
            .strip_prefix("請問")
            .is_some_and(|rest| !rest.is_empty())
        || ["好不好", "可不可以", "能不能", "要不要", "是不是"]
            .iter()
            .any(|ending| text.ends_with(ending))
    {
        return Some('？');
    }
    if matches!(text, "太棒了" | "好厲害" | "恭喜" | "生日快樂" | "新年快樂")
        || (text.starts_with("太") && text.ends_with('了'))
    {
        return Some('！');
    }
    if matches!(text, "你好" | "您好" | "早安" | "晚安" | "謝謝" | "再見") {
        return Some('。');
    }
    // A dependent clause can end in the same particles as a statement.
    if ["如果", "假如", "因為", "雖然", "只要", "為了"]
        .iter()
        .any(|prefix| text.starts_with(prefix))
    {
        return None;
    }
    let ends_in_action = text
        .split_once("會自動")
        .is_some_and(|(_, action)| !action.is_empty() && !action.contains('的'));
    if (text.chars().count() >= 3 && text.ends_with('了')) || ends_in_action {
        return Some('。');
    }
    let predicate = ["我們", "你們", "他們", "她們", "我", "你", "他", "她"]
        .iter()
        .find_map(|subject| text.strip_prefix(subject))
        .unwrap_or(text);
    let predicate = ["今天", "明天", "昨天", "現在", "剛剛"]
        .iter()
        .find_map(|time| predicate.strip_prefix(time))
        .unwrap_or(predicate);
    [
        "在測試",
        "正在",
        "已經",
        "想要",
        "要去",
        "會去",
        "會回",
        "會再",
        "打算",
        "需要",
        "希望",
        "請確認",
        "請幫",
    ]
    .iter()
    .any(|start| {
        predicate
            .strip_prefix(start)
            .is_some_and(|rest| !rest.is_empty())
    })
    .then_some('。')
}

#[cfg(test)]
mod tests {
    use super::complete_sentence;

    #[test]
    fn adds_marks_for_questions_emphasis_and_clear_clause_boundaries() {
        for (input, expected) in [
            ("請問明天有空嗎", "請問明天有空嗎？"),
            ("太好笑了", "太好笑了！"),
            ("我已經下班了所以我會回家", "我已經下班了，所以我會回家。"),
            ("我正在使用 Node.js", "我正在使用 Node.js。"),
        ] {
            let mut text = input.to_owned();
            complete_sentence(&mut text);
            assert_eq!(text, expected);
        }
    }

    #[test]
    fn preserves_fragments_and_explicit_punctuation() {
        for input in [
            "文件名稱",
            "我們的",
            "會自動判斷的輸入法",
            "如果下雨了",
            "你好？",
            "你好 ",
            "你好/世界",
        ] {
            let mut text = input.to_owned();
            complete_sentence(&mut text);
            assert_eq!(text, input);
        }
    }
}
