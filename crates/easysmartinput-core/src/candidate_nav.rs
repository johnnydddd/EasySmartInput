//! 跨平台共用的候選窗導覽與四欄展開狀態機。
//!
//! 統一管理垂直單欄、垂直四欄展開與水平排列下的方向鍵、翻頁鍵與數字鍵
//! 選擇規則，避免 macOS 與 Windows 各自實作而產生操作行為分歧。

use crate::{CandidateOrientation, InputEvent, Key};

/// 垂直展開時固定的欄數。
pub const EXPANDED_COLUMNS: usize = 4;

/// 候選窗開啟期間按下數字鍵 1–9 的處理結果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateDigitAction {
    /// 選取指定絕對索引的候選詞。
    Select(usize),
    /// 該數字在目前欄中沒有對應候選詞；應消耗按鍵但不傳入注音引擎。
    ConsumeNoop,
}

/// 候選窗導覽狀態機，維護垂直模式下的四欄展開狀態。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CandidateNavigator {
    expanded: bool,
}

impl CandidateNavigator {
    /// 建立預設為單欄收合狀態的導覽器。
    pub fn new() -> Self {
        Self { expanded: false }
    }

    /// 查詢目前是否處於四欄展開狀態。
    pub fn is_expanded(&self) -> bool {
        self.expanded
    }

    /// 強制收合四欄展開狀態。
    pub fn collapse(&mut self) {
        self.expanded = false;
    }

    /// 依目前候選顯示狀態與排列方向同步展開狀態。
    pub fn sync(&mut self, candidates_visible: bool, orientation: CandidateOrientation) {
        if !candidates_visible || orientation != CandidateOrientation::Vertical {
            self.expanded = false;
        }
    }

    /// 計算目前應顯示的欄數（垂直展開為 4，其餘為 1）。
    pub fn columns(&self, orientation: CandidateOrientation) -> usize {
        if self.expanded && orientation == CandidateOrientation::Vertical {
            EXPANDED_COLUMNS
        } else {
            1
        }
    }

    /// 計算目前每頁容納的候選總數。
    pub fn page_size(&self, rows: usize, orientation: CandidateOrientation) -> usize {
        rows.max(1) * self.columns(orientation)
    }

    /// 計算指定選取索引所屬頁面的起始索引。
    pub fn page_start(
        &self,
        selected: usize,
        rows: usize,
        orientation: CandidateOrientation,
    ) -> usize {
        let size = self.page_size(rows, orientation);
        (selected / size) * size
    }

    /// 計算指定選取索引所屬欄位的起始索引（供 1–9 數字鍵對應目前欄）。
    pub fn column_start(selected: usize, rows: usize) -> usize {
        let rows = rows.max(1);
        (selected / rows) * rows
    }

    /// 切換垂直單欄與四欄展開狀態；回傳切換後是否為展開狀態。
    pub fn toggle_expand(
        &mut self,
        count: usize,
        rows: usize,
        orientation: CandidateOrientation,
    ) -> bool {
        if orientation != CandidateOrientation::Vertical || count <= rows.max(1) {
            self.expanded = false;
        } else {
            self.expanded = !self.expanded;
        }
        self.expanded
    }

    /// 在候選窗顯示期間攔截並轉換方向鍵與翻頁鍵。
    ///
    /// 回傳 `Some(InputEvent)` 表示應以該事件取代原始按鍵送入引擎；
    /// 回傳 `None` 表示交由引擎預設鍵盤邏輯處理。
    pub fn route_navigation_key(
        &mut self,
        key: Key,
        has_modifiers: bool,
        count: usize,
        selected: usize,
        rows: usize,
        orientation: CandidateOrientation,
    ) -> Option<InputEvent> {
        if has_modifiers || count == 0 || orientation != CandidateOrientation::Vertical {
            return None;
        }
        let rows = rows.max(1);
        let selected = selected.min(count - 1);

        if !self.expanded {
            if key == Key::Right && count > rows {
                self.expanded = true;
                return Some(InputEvent::HighlightCandidate { index: selected });
            }
            return None;
        }

        let page_size = rows * EXPANDED_COLUMNS;
        match key {
            Key::Right => {
                let next_column = (selected / rows + 1) * rows;
                let target = if next_column < count {
                    (selected + rows).min(count - 1)
                } else {
                    selected
                };
                Some(InputEvent::HighlightCandidate { index: target })
            }
            Key::Left => {
                if selected % page_size < rows {
                    self.expanded = false;
                    Some(InputEvent::HighlightCandidate { index: selected })
                } else {
                    Some(InputEvent::HighlightCandidate {
                        index: selected - rows,
                    })
                }
            }
            Key::PageUp => Some(InputEvent::HighlightCandidate {
                index: selected.saturating_sub(page_size),
            }),
            Key::PageDown => Some(InputEvent::HighlightCandidate {
                index: (selected + page_size).min(count - 1),
            }),
            _ => None,
        }
    }

    /// 計算數字鍵（1–9）在目前欄所對應的動作。
    ///
    /// 空號必須回傳 `ConsumeNoop` 而非放行，避免在短頁按下多餘數字鍵時
    /// 被引擎誤當成注音聲調鍵。
    pub fn digit_action(
        digit_1_to_9: usize,
        count: usize,
        selected: usize,
        rows: usize,
    ) -> CandidateDigitAction {
        let rows = rows.max(1);
        if !(1..=9).contains(&digit_1_to_9) || count == 0 {
            return CandidateDigitAction::ConsumeNoop;
        }
        let offset = digit_1_to_9 - 1;
        if offset >= rows {
            return CandidateDigitAction::ConsumeNoop;
        }
        let base = Self::column_start(selected.min(count - 1), rows);
        let target = base + offset;
        if target < count {
            CandidateDigitAction::Select(target)
        } else {
            CandidateDigitAction::ConsumeNoop
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_and_navigates_four_columns_consistently() {
        let mut nav = CandidateNavigator::new();
        assert_eq!(nav.columns(CandidateOrientation::Vertical), 1);

        // 候選數超過一頁時，按右鍵展開四欄
        let ev =
            nav.route_navigation_key(Key::Right, false, 20, 2, 8, CandidateOrientation::Vertical);
        assert!(matches!(
            ev,
            Some(InputEvent::HighlightCandidate { index: 2 })
        ));
        assert!(nav.is_expanded());
        assert_eq!(nav.columns(CandidateOrientation::Vertical), 4);
        assert_eq!(nav.page_size(8, CandidateOrientation::Vertical), 32);

        // 展開後按右鍵切至第二欄同列（2 + 8 = 10）
        let ev =
            nav.route_navigation_key(Key::Right, false, 20, 2, 8, CandidateOrientation::Vertical);
        assert!(matches!(
            ev,
            Some(InputEvent::HighlightCandidate { index: 10 })
        ));

        // 再按右鍵切至第三欄，因只有 20 個候選（索引 0..19），10 + 8 = 18
        let ev =
            nav.route_navigation_key(Key::Right, false, 20, 10, 8, CandidateOrientation::Vertical);
        assert!(matches!(
            ev,
            Some(InputEvent::HighlightCandidate { index: 18 })
        ));

        // 已是最後一欄再按右鍵維持不變
        let ev =
            nav.route_navigation_key(Key::Right, false, 20, 18, 8, CandidateOrientation::Vertical);
        assert!(matches!(
            ev,
            Some(InputEvent::HighlightCandidate { index: 18 })
        ));

        // 按左鍵回到上一欄
        let ev =
            nav.route_navigation_key(Key::Left, false, 20, 10, 8, CandidateOrientation::Vertical);
        assert!(matches!(
            ev,
            Some(InputEvent::HighlightCandidate { index: 2 })
        ));

        // 在首欄按左鍵收合
        let ev =
            nav.route_navigation_key(Key::Left, false, 20, 2, 8, CandidateOrientation::Vertical);
        assert!(matches!(
            ev,
            Some(InputEvent::HighlightCandidate { index: 2 })
        ));
        assert!(!nav.is_expanded());
    }

    #[test]
    fn digit_selection_targets_current_column_and_blocks_out_of_range() {
        // 第二欄（索引 8..15），共 12 筆候選（8, 9, 10, 11 有效）
        assert_eq!(
            CandidateNavigator::digit_action(1, 12, 9, 8),
            CandidateDigitAction::Select(8)
        );
        assert_eq!(
            CandidateNavigator::digit_action(4, 12, 9, 8),
            CandidateDigitAction::Select(11)
        );
        // 第 5 個為空號，必須吞掉而非漏出
        assert_eq!(
            CandidateNavigator::digit_action(5, 12, 9, 8),
            CandidateDigitAction::ConsumeNoop
        );
        // 每頁只有 5 個時，按 6 也要吞掉
        assert_eq!(
            CandidateNavigator::digit_action(6, 20, 0, 5),
            CandidateDigitAction::ConsumeNoop
        );
    }

    #[test]
    fn horizontal_mode_never_expands_columns() {
        let mut nav = CandidateNavigator::new();
        assert!(nav
            .route_navigation_key(
                Key::Right,
                false,
                20,
                0,
                8,
                CandidateOrientation::Horizontal
            )
            .is_none());
        assert!(!nav.is_expanded());
    }
}
