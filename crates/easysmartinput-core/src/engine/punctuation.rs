use super::{is_han, AiPunctuationRequest, Engine, EngineResponse, InputMode, PunctuationWidth};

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
        let ai_enabled = self.store.preferences().ai_candidate_ranking_enabled;
        let cached_ai = self.ai.punctuated.take();
        let mut response = self.commit(false, true);
        if auto_punctuate {
            if let Some(text) = &mut response.commit_text {
                let original = text.clone();
                complete_sentence(text);
                // 靜態規則未命中時，優先使用已預判的快取標點；若尚未快取則附上請求供已暖機的模型補齊
                if *text == original && ai_enabled && accepts_ai_punctuation(&original) {
                    if let Some((_, punctuated)) = cached_ai.filter(|(cached_orig, punct)| {
                        cached_orig == &original && is_valid_ai_punctuation(&original, punct)
                    }) {
                        *text = punctuated;
                    } else {
                        self.ai.punctuation_revision = self.ai.punctuation_revision.wrapping_add(1);
                        response.ai_punctuation_request = Some(AiPunctuationRequest {
                            revision: self.ai.punctuation_revision,
                            text: original,
                        });
                    }
                }
            }
        }
        response
    }
}

const SUBJECTS: &[&str] = &[
    "我們",
    "你們",
    "他們",
    "她們",
    "大家",
    "目前",
    "這邊",
    "這個",
    "系統",
    "程式",
    "伺服器",
    "我",
    "你",
    "他",
    "她",
    "這",
];
const TIMES: &[&str] = &[
    "明天早上",
    "今天",
    "明天",
    "昨天",
    "現在",
    "剛剛",
    "稍後",
    "等一下",
    "馬上",
    "之後",
    "等等",
    "晚點",
];
const ASPECTS: &[&str] = &[
    "已經",
    "正在",
    "還沒",
    "尚未",
    "應該",
    "可能",
    "預計",
    "看起來",
];
const CONDITIONS: &[&str] = &["如果", "假如", "若"];
const CONNECTORS: &[&str] = &[
    "但是", "不過", "可是", "然而", "所以", "因此", "否則", "不然", "而且", "另外", "同時", "結果",
];
const QUESTION_WORDS: &[&str] = &[
    "請問",
    "為什麼",
    "為何",
    "怎麼",
    "如何",
    "什麼時候",
    "何時",
    "哪裡",
    "哪邊",
    "哪個",
    "哪位",
    "誰",
    "多少",
    "幾點",
    "幾個",
    "多久",
    "是否",
    "能否",
    "可否",
    "有沒有",
    "是不是",
    "能不能",
    "可不可以",
];
const EMBEDDED_QUESTION: &[&str] = &[
    "不知道",
    "不確定",
    "想知道",
    "想了解",
    "告訴",
    "告知",
    "討論",
    "研究",
    "說明",
    "看一下",
    "檢查",
    "了解",
    "關於",
];
const ACTIONS: &[&str] = &[
    "確認", "測試", "修改", "處理", "安排", "支援", "提供", "部署", "合併", "更新", "重新", "啟動",
    "修正", "提交", "儲存", "完成", "開始", "通知", "繼續", "發送", "收到", "記得", "知道", "有空",
    "沒空", "生效", "恢復", "出錯", "失敗", "回", "去", "看",
];
const NOMINAL_OBJECTS: &[&str] = &[
    "的", "計畫", "清單", "紀錄", "流程", "方式", "方法", "設定", "選項", "介面", "需求", "指南",
    "手冊", "報告", "規格", "說明", "結果",
];

fn starts_with_any(text: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|prefix| text.starts_with(prefix))
}

fn strip_prefix<'a>(text: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes
        .iter()
        .find_map(|prefix| text.strip_prefix(prefix))
        .map(str::trim_start)
}

fn incomplete_phrase(text: &str) -> bool {
    // These complete forms share a suffix with incomplete phrases.
    if text == "好的" || text.ends_with("來不來得及") {
        return false;
    }
    text.ends_with(['的', '之', '與', '和', '及', '或'])
        || ["的原因", "的方法", "的方式"]
            .iter()
            .any(|ending| text.ends_with(ending))
        || text
            .strip_prefix("會自動")
            .is_some_and(|rest| rest.contains('的'))
}

fn accepts_automatic_punctuation(text: &str) -> bool {
    if text.trim() != text || !text.chars().any(is_han) || text.chars().nth(1).is_none() {
        return false;
    }
    // 僅允許夾在兩個 ASCII 英數字之間的小數點與連字號（如 Node.js、UTF-8）。
    let mut previous = None;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if !(is_han(ch)
            || ch.is_ascii_alphanumeric()
            || ch == ' '
            || (matches!(ch, '.' | '-')
                && previous.is_some_and(|c: char| c.is_ascii_alphanumeric())
                && chars.peek().is_some_and(char::is_ascii_alphanumeric)))
        {
            return false;
        }
        previous = Some(ch);
    }
    !incomplete_phrase(text)
}

/// 判斷句子是否適合交由本機 AI 模型判斷標點（排除短詞、懸掛從屬子句與規則已涵蓋句）。
pub(super) fn accepts_ai_punctuation(text: &str) -> bool {
    if !accepts_automatic_punctuation(text) || text.chars().nth(3).is_none() {
        return false;
    }
    if (starts_with_any(text, CONDITIONS)
        || starts_with_any(text, &["因為", "雖然", "只要", "為了"]))
        && clause_boundary(text).is_none()
    {
        return false;
    }
    let mut probed = text.to_owned();
    complete_sentence(&mut probed);
    probed == text
}

/// 嚴格驗證 AI 模型回傳的標點文字，保證零原文竄改、零幻覺字元，且分句邊界合理。
pub(super) fn is_valid_ai_punctuation(original: &str, punctuated: &str) -> bool {
    if original == punctuated || !accepts_ai_punctuation(original) {
        return false;
    }
    let Some(terminal) = punctuated.chars().last() else {
        return false;
    };
    if !matches!(terminal, '。' | '？' | '！') {
        return false;
    }
    let body = &punctuated[..punctuated.len() - terminal.len_utf8()];
    if body == original {
        return true;
    }
    let mut orig_chars = original.chars().peekable();
    let mut prev_han = false;
    let mut inserted = 0usize;
    let mut clause_start = 0usize;
    for (byte_idx, ch) in body.char_indices() {
        if orig_chars.peek() == Some(&ch) {
            orig_chars.next();
            prev_han = is_han(ch);
            continue;
        }
        if matches!(ch, '，' | '、') && prev_han && orig_chars.peek().copied().is_some_and(is_han)
        {
            inserted += 1;
            if inserted > 2 {
                return false;
            }
            let clause = &body[clause_start..byte_idx];
            if clause.chars().nth(1).is_none() || incomplete_phrase(clause) {
                return false;
            }
            clause_start = byte_idx + ch.len_utf8();
            prev_han = false;
            continue;
        }
        return false;
    }
    if orig_chars.next().is_some() {
        return false;
    }
    let tail_clause = &body[clause_start..];
    tail_clause.chars().nth(1).is_some() && !incomplete_phrase(tail_clause)
}

fn complete_sentence(text: &mut String) {
    if !accepts_automatic_punctuation(text) {
        return;
    }
    if let Some((index, mark)) = clause_boundary(text) {
        if !text[..index].ends_with(' ') {
            text.insert(index, '，');
        }
        text.push(mark);
    } else if let Some(mark) = sentence_mark(text) {
        text.push(mark);
    }
}

fn clause_boundary(text: &str) -> Option<(usize, char)> {
    let (opener, partners) = if let Some(opener) = CONDITIONS
        .iter()
        .copied()
        .find(|word| text.starts_with(word))
    {
        (opener, &["怎麼辦", "就", "會", "請", "建議"][..])
    } else if text.starts_with("因為") {
        ("因為", &["所以"][..])
    } else if text.starts_with("雖然") {
        ("雖然", &["但是", "不過", "可是", "但"][..])
    } else if text.starts_with("只要") {
        ("只要", &["就"][..])
    } else {
        ("", CONNECTORS)
    };

    // Use one clear boundary per composition. A word only becomes a
    // connector once the text on both sides can stand as clauses.
    for (offset, _) in text[opener.len()..].char_indices() {
        let index = opener.len() + offset;
        let remainder = &text[index..];
        let Some(partner) = partners.iter().find(|word| remainder.starts_with(**word)) else {
            continue;
        };
        let before = &text[opener.len()..index];
        let after = remainder[partner.len()..].trim_start();
        if incomplete_phrase(after) {
            continue;
        }

        let (boundary, mark) = match *partner {
            "就" | "會" | "請" | "建議" | "怎麼辦" => {
                // An immediately preceding subject belongs with the main
                // clause when an independent condition still precedes it.
                let boundary = trailing_subject(before)
                    .filter(|subject| {
                        before.trim_end()[..before.trim_end().len() - subject.len()]
                            .trim_end()
                            .chars()
                            .nth(1)
                            .is_some()
                    })
                    .map_or(index, |subject| {
                        text[..index].trim_end().len() - subject.len()
                    });
                let main = &text[boundary..];
                let mark = if *partner == "怎麼辦" {
                    Some('？')
                } else {
                    correlated_mark(main, remainder, partner, after)
                };
                (boundary, mark)
            }
            _ => (index, sentence_mark(after)),
        };
        let left = text[opener.len()..boundary].trim();
        if let Some(mark) = mark {
            if left.chars().nth(1).is_some()
                && !incomplete_phrase(left)
                && (!opener.is_empty() || sentence_mark(left).is_some())
            {
                return Some((boundary, mark));
            }
        }
    }
    None
}

fn trailing_subject(before: &str) -> Option<&'static str> {
    // Standalone pronouns and explicit subjects are safe to group with
    // 就 or 會. 目前／這個 are modifiers that can end other phrases.
    [
        "我們",
        "你們",
        "他們",
        "她們",
        "大家",
        "系統",
        "程式",
        "伺服器",
        "我",
        "你",
        "他",
        "她",
    ]
    .into_iter()
    .find(|subject| before.trim_end().ends_with(subject))
}

fn correlated_mark(main: &str, remainder: &str, partner: &str, after: &str) -> Option<char> {
    if after.is_empty() || incomplete_phrase(main) {
        return None;
    }
    // Distinguish a conditional marker from words such as 就業 and 會議.
    let is_clause = match partner {
        "就" => !starts_with_any(after, &["業", "學", "職", "醫", "任", "讀", "近"]),
        "會" => starts_with_any(after, ACTIONS) || starts_with_any(after, &["自動", "直接", "再"]),
        "請" => !starts_with_any(after, &["求書", "願書"]),
        "建議" => !starts_with_any(after, &["書", "稿", "案"]),
        _ => false,
    };
    if !is_clause {
        return None;
    }
    sentence_mark(main)
        .or_else(|| sentence_mark(remainder))
        .or_else(|| sentence_mark(after))
        .or_else(|| after.chars().nth(1).map(|_| '。'))
}

fn sentence_mark(text: &str) -> Option<char> {
    if text.chars().nth(1).is_none()
        || incomplete_phrase(text)
        || starts_with_any(text, CONDITIONS)
        || starts_with_any(text, &["因為", "雖然", "只要", "為了"])
    {
        return None;
    }
    if is_question(text) {
        return Some('？');
    }
    if is_exclamation(text) {
        return Some('！');
    }
    is_statement(text).then_some('。')
}

fn is_question(text: &str) -> bool {
    if text.ends_with(['嗎', '呢']) {
        return true;
    }
    if text != "請問" && starts_with_any(text, QUESTION_WORDS) {
        return true;
    }
    if starts_with_any(text, EMBEDDED_QUESTION) {
        return false;
    }
    if [
        "好不好",
        "可不可以",
        "能不能",
        "要不要",
        "是不是",
        "對不對",
        "行不行",
        "會不會",
        "有沒有",
        "知不知道",
        "方不方便",
        "來不來得及",
        "算不算",
        "值不值得",
    ]
    .iter()
    .any(|ending| {
        text.strip_suffix(ending)
            .is_some_and(|before| !contains_embedded_question(before))
    }) {
        return true;
    }

    QUESTION_WORDS.iter().any(|word| {
        text.match_indices(word).any(|(index, _)| {
            let before = &text[..index];
            !before.is_empty()
                && !contains_embedded_question(before)
                && (starts_with_any(before, SUBJECTS)
                    || starts_with_any(before, &["會議", "今天", "明天", "現在"])
                    || (matches!(*word, "哪裡" | "哪邊") && before.ends_with('在'))
                    || matches!(*word, "多久" | "幾點" | "怎麼"))
        })
    })
}

fn contains_embedded_question(before: &str) -> bool {
    EMBEDDED_QUESTION.iter().any(|word| before.contains(word))
}

fn is_exclamation(text: &str) -> bool {
    matches!(
        text,
        "太棒了"
            | "好厲害"
            | "太好了"
            | "真棒"
            | "辛苦了"
            | "加油"
            | "恭喜"
            | "恭喜你"
            | "生日快樂"
            | "新年快樂"
            | "聖誕快樂"
            | "太扯了"
            | "天啊"
            | "小心"
            | "太誇張了"
    ) || text
        .strip_prefix('太')
        .and_then(|rest| rest.strip_suffix('了'))
        .is_some_and(|rest| (1..=4).contains(&rest.chars().count()))
}

fn is_statement(text: &str) -> bool {
    if matches!(
        text,
        "你好"
            | "您好"
            | "早安"
            | "午安"
            | "晚安"
            | "謝謝"
            | "謝謝你"
            | "感謝"
            | "再見"
            | "掰掰"
            | "收到"
            | "沒問題"
            | "了解"
            | "了解了"
            | "沒關係"
            | "不好意思"
            | "對不起"
            | "抱歉"
            | "知道了"
            | "好的"
    ) || (text.ends_with('了') && text.chars().nth(2).is_some())
        || (["即可", "就好", "完畢", "而已"]
            .iter()
            .any(|ending| text.ends_with(ending))
            && text.chars().nth(3).is_some())
        || ["會自動", "會直接"].iter().any(|verb| {
            text.split_once(verb)
                .is_some_and(|(_, action)| !action.is_empty() && !action.contains('的'))
        })
    {
        return true;
    }

    let subject = strip_prefix(text, SUBJECTS);
    let mut predicate = subject.unwrap_or(text);
    // Time and aspect can stack, as in「我們預計明天早上部署」.
    let mut qualified = false;
    let mut has_aspect = false;
    while let Some(rest) = strip_prefix(predicate, TIMES).or_else(|| {
        let rest = strip_prefix(predicate, ASPECTS)?;
        has_aspect = true;
        Some(rest)
    }) {
        qualified = true;
        predicate = rest;
    }

    if [
        "已完成",
        "已修正",
        "已更新",
        "已部署",
        "已合併",
        "已送出",
        "通過",
        "完成",
    ]
    .contains(&predicate)
    {
        return qualified || subject.is_some() || predicate.starts_with('已');
    }
    // A demonstrative subject may include a noun before the predicate,
    // as in「這個功能不會更新」.
    if subject.is_some()
        && predicate.split_once("不會").is_some_and(|(noun, action)| {
            !noun.is_empty() && starts_with_any(action, ACTIONS) && !action.contains('的')
        })
    {
        return true;
    }
    let strong = [
        "已完成",
        "已修正",
        "已更新",
        "已部署",
        "已合併",
        "在測試",
        "想要",
        "想知道",
        "想了解",
        "要去",
        "會去",
        "會回",
        "會再",
        "幫我",
        "麻煩",
        "請協助",
        "請幫忙",
        "請先",
        "請確認",
        "請幫",
        "需要",
        "希望",
        "打算",
        "決定",
        "發現",
        "覺得",
        "可以",
        "無法",
        "沒辦法",
        "不會",
        "不知道",
        "不確定",
    ];
    if let Some(object) = strip_prefix(predicate, &strong) {
        return !object.is_empty() && !starts_with_any(object, NOMINAL_OBJECTS);
    }
    if let Some(object) = strip_prefix(predicate, ACTIONS) {
        return ((subject.is_some() || qualified)
            && !object.is_empty()
            && !starts_with_any(object, NOMINAL_OBJECTS))
            || (qualified && object.is_empty());
    }
    if let Some(action) = predicate.strip_prefix('會') {
        if matches!(action, "出錯" | "失敗" | "生效" | "恢復") {
            return true;
        }
    }
    if let Some(object) = predicate.strip_prefix("準備") {
        return (qualified || subject.is_some())
            && !object.is_empty()
            && !starts_with_any(object, NOMINAL_OBJECTS);
    }
    has_aspect && predicate.chars().nth(1).is_some() && !starts_with_any(predicate, NOMINAL_OBJECTS)
}

#[cfg(test)]
mod tests {
    use super::complete_sentence;

    const QUESTIONS: &[&str] = &[
        "你好嗎",
        "這是你的嗎",
        "你呢",
        "這樣好不好",
        "現在可不可以",
        "現在能不能",
        "明天要不要",
        "這就是嗎",
        "你說得對不對",
        "這樣行不行",
        "明天會不會",
        "新的版本有沒有",
        "你知不知道",
        "方不方便",
        "來不來得及",
        "這樣算不算",
        "這樣值不值得",
        "請問明天有空嗎",
        "為什麼會出錯",
        "為何還沒部署",
        "怎麼開啟設定",
        "如何更新詞庫",
        "什麼時候開會",
        "何時上線",
        "哪裡可以下載",
        "哪邊出錯",
        "哪個檔案要修",
        "哪位負責部署",
        "誰可以協助",
        "多少人要參加",
        "幾點開始測試",
        "幾個人有空",
        "是否需要重啟",
        "能否協助確認",
        "可否改成明天",
        "有沒有新版",
        "是不是好了",
        "能不能先試一下",
        "可不可以協助",
        "你現在在哪裡",
        "這件事怎麼辦",
        "會議幾點開始",
        "這個專案需要多久",
        "這樣做可以嗎",
        "你要等什麼時候",
    ];

    const EXCLAMATIONS: &[&str] = &[
        "太棒了",
        "好厲害",
        "太好了",
        "真棒",
        "辛苦了",
        "加油",
        "恭喜",
        "恭喜你",
        "生日快樂",
        "新年快樂",
        "聖誕快樂",
        "太扯了",
        "天啊",
        "小心",
        "太誇張了",
        "太好笑了",
        "太讚了",
        "太不可思議了",
    ];

    const STATEMENTS: &[&str] = &[
        "你好",
        "您好",
        "早安",
        "午安",
        "晚安",
        "謝謝",
        "謝謝你",
        "感謝",
        "再見",
        "掰掰",
        "收到",
        "沒問題",
        "了解",
        "了解了",
        "沒關係",
        "不好意思",
        "對不起",
        "抱歉",
        "知道了",
        "好的",
        "不知道為什麼",
        "我不確定什麼時候部署",
        "我想知道哪裡可以下載",
        "我在測試智慧輸入自動選字功能",
        "已經合併了",
        "送出表單即可",
        "按下儲存就好",
        "資料處理完畢",
        "只是測試而已",
        "我們今天已完成測試",
        "我們今天已修正問題",
        "伺服器剛剛已更新",
        "這邊已部署新版",
        "目前已合併分支",
        "幫我更新設定",
        "麻煩更新設定",
        "請協助確認功能",
        "請幫忙查看紀錄",
        "請先安裝新版",
        "我需要更多時間",
        "我們預計明天早上部署新版",
        "她晚點準備午餐",
        "他現在決定重跑",
        "大家發現版本有問題",
        "我覺得可以上線",
        "你稍後確認內容",
        "系統會直接送出",
        "輸入法會自動判斷",
        "程式無法啟動",
        "目前沒辦法部署",
        "這個功能不會更新",
        "我正在使用 Node.js",
        "我已經修正 API 的 bug 了",
        "系統已更新到 v0.5.9",
        "這邊需要 12.5 公斤",
        "我晚點回",
        "伺服器現在還沒重新啟動",
    ];

    const COMPOUNDS: &[(&str, &str)] = &[
        ("如果測試通過我就合併", "如果測試通過，我就合併。"),
        ("如果明天沒空怎麼辦", "如果明天沒空，怎麼辦？"),
        ("若資料有誤請通知我", "若資料有誤，請通知我。"),
        ("假如網站異常系統會通知你", "假如網站異常，系統會通知你。"),
        ("如果連線失敗建議先重試", "如果連線失敗，建議先重試。"),
        ("因為今天很忙所以我晚點回", "因為今天很忙，所以我晚點回。"),
        ("雖然有點慢但是可以跑", "雖然有點慢，但是可以跑。"),
        ("雖然我很累但我可以上線", "雖然我很累，但我可以上線。"),
        ("雖然很趕不過已完成", "雖然很趕，不過已完成。"),
        ("雖然很忙可是還好嗎", "雖然很忙，可是還好嗎？"),
        ("只要按下按鈕就會自動完成", "只要按下按鈕，就會自動完成。"),
        ("如果測試通過 我就合併", "如果測試通過 我就合併。"),
        ("因為今天很忙 所以我晚點回", "因為今天很忙 所以我晚點回。"),
        ("我已經下班了所以我會回家", "我已經下班了，所以我會回家。"),
        ("我已完成測試但是還沒部署", "我已完成測試，但是還沒部署。"),
        ("我已完成測試不過還沒部署", "我已完成測試，不過還沒部署。"),
        ("我已完成測試可是還沒部署", "我已完成測試，可是還沒部署。"),
        ("我已完成測試然而還沒部署", "我已完成測試，然而還沒部署。"),
        ("我已完成測試因此可以部署", "我已完成測試，因此可以部署。"),
        ("請確認版本否則會出錯", "請確認版本，否則會出錯。"),
        ("請先更新不然會出錯", "請先更新，不然會出錯。"),
        ("我已完成測試而且已部署", "我已完成測試，而且已部署。"),
        (
            "我已完成測試另外已更新文件",
            "我已完成測試，另外已更新文件。",
        ),
        (
            "我已完成測試同時已更新文件",
            "我已完成測試，同時已更新文件。",
        ),
        ("我已更新結果程式無法啟動", "我已更新，結果程式無法啟動。"),
        ("我已完成測試但是", "我已完成測試但是。"),
    ];

    const UNCHANGED: &[&str] = &[
        "",
        "我",
        "嗎",
        "呢",
        "API",
        "Node.js",
        "12.5",
        "v0.5.9",
        "ABC.12",
        " 你好",
        "你好 ",
        "\t你好",
        "你好\n",
        "你\t好",
        "你　好",
        "如果測試通過\n我就合併",
        "你好。",
        "你好？",
        "你好！",
        "你，好",
        "你好?",
        "你好!",
        "你好.",
        "你好、世界",
        "「你好」",
        "（你好）",
        "你好🙂",
        "你好/世界",
        "你好_世界",
        "你好;世界",
        "你好:世界",
        "你好@世界",
        "你好#世界",
        "你好+世界",
        "你好-世界",
        "你好=世界",
        "你好＆世界",
        "我正在使用 Node..js",
        "我正在使用 Node. js",
        "我正在使用 .Node",
        "我正在使用 12.",
        "我已經更新 package.json 檔案至 v0.5.9!",
        "./測試.sh",
        "測試結果.csv",
        "git commit -m 中文",
        "README.md/說明",
        "print(你好)",
        "文件名稱",
        "會議紀錄",
        "我們的",
        "我的之",
        "事情與",
        "資料和",
        "工程及",
        "選項或",
        "會自動判斷的輸入法",
        "為什麼的原因",
        "如何部署的方法",
        "這件事怎麼做的方法",
        "系統測試計畫",
        "程式修改紀錄",
        "伺服器設定介面",
        "我需要的",
        "如果下雨了",
        "如果有空",
        "假如測試失敗",
        "若資料有誤",
        "因為太忙了",
        "雖然很累",
        "只要按下按鈕",
        "為了更新資料",
        "雖然可以跑",
        "如果忘了帶手機",
        "因為真的沒空了",
        "如果會議取消了",
        "如果就業不順利",
        "因為所以",
        "雖然但",
        "我想要",
    ];

    fn check(text: &str, expected: &str) {
        let mut actual = text.to_owned();
        complete_sentence(&mut actual);
        assert_eq!(actual, expected, "{text}");
    }

    #[test]
    fn supplies_question_marks_and_distinguishes_embedded_questions() {
        for input in QUESTIONS {
            check(input, &format!("{input}？"));
        }
    }

    #[test]
    fn supplies_periods_and_exclamation_marks() {
        for input in STATEMENTS {
            check(input, &format!("{input}。"));
        }
        for input in EXCLAMATIONS {
            check(input, &format!("{input}！"));
        }
    }

    #[test]
    fn supplies_commas_at_clause_boundaries() {
        for (input, expected) in COMPOUNDS {
            check(input, expected);
        }
    }

    #[test]
    fn preserves_fragments_code_and_explicit_punctuation() {
        for input in UNCHANGED {
            check(input, input);
        }
        check("檔案在哪裡", "檔案在哪裡？");
        check("設定檔在哪邊", "設定檔在哪邊？");
        check("我已經修好 UTF-8 問題了", "我已經修好 UTF-8 問題了。");
        check("UTF-8", "UTF-8");
    }

    #[test]
    fn validates_ai_punctuation_invariants() {
        use super::{accepts_ai_punctuation, is_valid_ai_punctuation};
        assert!(accepts_ai_punctuation("今天天氣真好"));
        assert!(!accepts_ai_punctuation("你好嗎"));
        assert!(!accepts_ai_punctuation("輸入"));
        assert!(!accepts_ai_punctuation("如果下雨了"));
        assert!(is_valid_ai_punctuation("今天天氣真好", "今天天氣真好！"));
        assert!(is_valid_ai_punctuation(
            "我今天很忙晚點再回你",
            "我今天很忙，晚點再回你。"
        ));
        assert!(!is_valid_ai_punctuation("今天天氣真好", "今天心情真好。"));
        assert!(!is_valid_ai_punctuation("今天天氣真好", "今天天氣真好，"));
        assert!(!is_valid_ai_punctuation("今天天氣真好", "今，天天氣真好。"));
        assert!(!is_valid_ai_punctuation("如果下雨了", "如果下雨了。"));
    }

    #[test]
    #[ignore = "release-only timing check"]
    fn smart_punctuation_latency() {
        use std::{hint::black_box, time::Instant};

        let inputs: Vec<_> = QUESTIONS
            .iter()
            .chain(EXCLAMATIONS)
            .chain(STATEMENTS)
            .chain(COMPOUNDS.iter().map(|(input, _)| input))
            .chain(UNCHANGED)
            .collect();
        let mut samples = Vec::with_capacity(inputs.len() * 100);
        for _ in 0..100 {
            for input in &inputs {
                let mut text = input.to_string();
                let start = Instant::now();
                complete_sentence(black_box(&mut text));
                samples.push(start.elapsed());
            }
        }
        samples.sort_unstable();
        let p95 = samples[samples.len() * 95 / 100];
        println!(
            "Smart punctuation P95 {p95:?} over {} operations",
            samples.len()
        );
        assert!(p95 < std::time::Duration::from_micros(20));
    }
}
