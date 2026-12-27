use super::PunctuationWidth;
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
