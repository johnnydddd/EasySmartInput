use super::*;
#[derive(Default)]
pub(super) struct TokenSnapshot {
    pub(super) settings: TokenSettings,
    pub(super) pins: Arc<BTreeSet<PinnedCandidate>>,
    pub(super) choices: Arc<HashMap<(String, String), u64>>,
    pub(super) snippet_dismissed: bool,
    pub(super) snippet_start_allowed: bool,
}

impl Engine {
    pub(super) fn begin_token(&mut self) {
        let _ = self.store.refresh_external();
        self.token.settings = self.store.token_settings();
        self.token.pins = self.store.pinned_snapshot();
        self.token.choices = self.store.choice_snapshot();
    }

    pub(super) fn snippet_prefix(&self, raw: &str) -> bool {
        self.token.settings.preferences.snippets_enabled
            && self
                .token
                .settings
                .snippets
                .range::<str, _>((std::ops::Bound::Included(raw), std::ops::Bound::Unbounded))
                .next()
                .is_some_and(|(trigger, _)| trigger.starts_with(raw))
    }

    pub(super) fn english_character(&mut self, key: KeyStroke) -> EngineResponse {
        if self.buffer.raw.is_empty() {
            if self.token.snippet_start_allowed {
                self.begin_token();
            }
            if !self.token.snippet_start_allowed || !self.snippet_prefix(&key.text) {
                self.token.snippet_start_allowed = key.text == " ";
                return self.response(true, Some(key.text));
            }
        }
        self.buffer.raw.push(key);
        self.token.snippet_dismissed = false;
        if self.snippet_prefix(&self.raw_text()) {
            self.refresh();
            return self.response(true, None);
        }
        let text = self.raw_text();
        self.clear();
        self.token.snippet_start_allowed = text.ends_with(char::is_whitespace);
        self.response(true, Some(text))
    }

    pub(super) fn confirm_snippet(&mut self, trigger: &str) -> EngineResponse {
        let raw = self.raw_text();
        let segment_start = self.literal_segment_start();
        let Some(snippet) = self
            .buffer
            .state
            .snippet_suggestion
            .as_ref()
            .filter(|s| s.trigger == trigger && &raw[segment_start..] == trigger)
        else {
            return self.response(false, None);
        };
        let prefix = self
            .buffer
            .state
            .preedit
            .strip_suffix(trigger)
            .unwrap_or_else(|| self.segment_prefix(segment_start));
        let expansion = format!("{prefix}{}", snippet.expansion);
        self.context.clear();
        self.clear();
        if self.input_mode == InputMode::English {
            self.token.snippet_start_allowed = expansion.ends_with(char::is_whitespace);
        }
        self.response(true, Some(expansion))
    }
}
