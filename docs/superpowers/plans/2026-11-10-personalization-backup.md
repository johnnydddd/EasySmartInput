# EasySmartInput Personalization and Backup Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Deliver mode HUD, IME-only custom shortcuts, candidate customization/pinning, and settings backup/restore.

**Architecture:** Keep all persisted preferences/pins/backups in the shared Rust UserStore, expose version-1 JSON events through the existing ABI, and adapt the Swift coordinator and native panels. Use a sidebar SwiftUI settings window for all configuration and native file panels for backups. No global monitoring, selection capture, extra OS permission, or third-party runtime dependency.

**Tech Stack:** Rust/serde/rusqlite, Swift/AppKit/SwiftUI, InputMethodKit, existing native contract-check executable.

**Spec:** docs/superpowers/specs/2026-11-10-personalization-backup-design.md (fresh builder check: nothing important left).

## Global Constraints

- User canceled selection-to-snippet; shortcuts only operate while EasySmartInput is active.
- macOS 13+, version 0.3.0 / build 5, unchanged product identity, icon, profile location and input guarantees.
- HUD default enabled/1200ms, range 500–3000ms. Candidate default 15pt/8 items/vertical, ranges 12–32pt and 3–12 items.
- Shortcut actions: toggle_input_mode, toggle_punctuation_width, open_settings, toggle_snippets. All default nil; require Option and Control or Command, optional Shift, and an existing QWERTY character key. Reject duplicates, repeats and reserved noncharacter keys.
- Backup format EasySmartInputBackup/version 1; max 16 MiB. Include preferences, english_terms, snippets, pinned_candidates and learned choices. Keep FFI request bound at 64 KiB by importing via an absolute selected file path.
- Validate fully before restore, persist in one SQLite transaction, replace cache only after DB success. Serialize enqueue with cache mutations. Memory fallback may restore in memory but retains its visible warning.
- Active token snapshots cover terms, snippets, punctuation preferences, pinned ordering and learned frequencies; explicit current-candidate pin may refresh immediately while retaining selection.
- Deliver DMG under primary project's dist/dmg; no live install/registration.

## Review Focus

- Legacy databases/preferences decode with safe defaults; partial invalid updates do not erase valid settings.
- Restore DB failure/invalid document/duplicate normalized terms/oversize data never cause partial replacement or stale queued writes.
- Inactive/secure/native shortcut paths and held keys cannot trigger custom actions or duplicate composition commits.
- Pin clicks do not commit; selected text and absolute page indices remain consistent after reordering and horizontal navigation.
- HUD timers/focus cleanup and settings refresh never steal focus, clear foreign selections, or mutate an active token's interpretation.

---

### Task 1: Rust preferences, pinning and transactional backups

**Files:**
- Modify: crates/quickinput-core/src/{settings,store,model,engine,lib}.rs.
- Create: crates/quickinput-core/src/backup.rs and tests/personalization_backup.rs.
- Update: existing tests/settings_snippets.rs only where full default preference serialization now expands.

**Interfaces:**
- InputPreferences adds show_mode_hint, mode_hint_duration_ms, candidate_font_size, candidate_page_size, candidate_orientation and shortcuts (all Copy/serde defaults).
- ShortcutBinding contains key_code, command, control, option, shift; ShortcutPreferences contains four optional bindings. CandidateOrientation is vertical/horizontal.
- PinnedCandidate {reading,text}; LearnedChoice {reading,text,count}; BackupDocument {format,version,preferences,english_terms,snippets,pinned_candidates,choices}.
- Events: GetPreferences; SetPinnedCandidate {reading,text,pinned}; HighlightCandidate {index}; GetBackup; ImportBackup {path}. Key adds PageUp/PageDown. Candidate adds is_pinned; EngineResponse adds candidate_reading, pinned_candidates and backup.
- UserStore snapshots/preferences/pins; full backup snapshot; validated synchronous restore via writer transaction; retain old preferences table and add extended_preferences JSON plus pinned_candidates table.

- [x] Write behavioral tests for preferences migration/ranges/shortcut duplicates, candidate pin/order/page navigation, backup round trip and invalid/oversize/SQL-failure rejection. Run and observe missing-feature failures.
- [x] Implement types/validation, schema migration, ordered writer/cache operations, backup reader and atomic restore, token pin snapshots, new events and candidate navigation.
- [x] Run cargo fmt, targeted tests, full workspace tests and clippy. Expected: all green, no regressions to token/input guarantees. Commit task.

### Task 2: Swift models, shortcuts, coordinator and backup operations

**Files:**
- Modify: macos/Sources/QuickInputBridge/{EngineModels,InputEventMapper,SessionCoordinator,SettingsModel}.swift.
- Create: ShortcutBinding.swift, BackupDocument.swift, CandidatePage.swift; add meaningful checks in macos/Tests/QuickInputChecks/PersonalizationChecks.swift and invoke them from Checks.swift.

**Interfaces:**
- Codable Swift models mirror Task 1; legacy preference and Candidate decoding supplies defaults.
- ShortcutAction/ShortcutPreferences support title, binding lookup/set, local validation and physical QWERTY key labels; InputEventMapper maps page keys.
- SessionCoordinator refreshes lightweight preferences on activate/notification, intercepts configured native events before normal mapping, commits once before actions, suppresses repeat, and exposes onOpenSettings/onModeStatusChange callbacks. Preserve preferences through cancel.
- SettingsModel provides field-scoped preference edits, pin removal, atomic JSON export, bounded backup summary decoding and import-by-path; posts a local preference-change notification on success.
- CandidatePage computes absolute visible range, current page and previous/next highlight indices without touching composition.

- [x] Write checks for Codable compatibility, real NSEvent bindings/reserved/repeat/inactive paths, page indices, notifications and actual file backup round trip.
- [x] Implement bridge/coordinator/model helpers; run targeted and complete ./scripts/test-swift.sh. Expected: original 33 checks plus new checks pass. Commit task.

### Task 3: Native HUD, configurable candidates and settings UI

**Files:**
- Modify: macos/Sources/QuickInputIME/{CandidatePanel,CompositionPanels,SettingsView,SettingsController,InputController,PreviewController}.swift.
- Create: ModeStatusPanel.swift, ShortcutRecorder.swift; split preference/backup sections into a supporting SwiftUI file if helpful.

**Interfaces:**
- CompositionPanels manages candidate/snippet priority plus timed HUD and exposes candidate highlight/pin callbacks.
- CandidatePanel accepts response candidates, reading, selected absolute index and preferences; displays selected page vertically/horizontally, scrolls within screen bounds, has independent confirm/pin/page buttons and no focus changes.
- ModeStatusPanel shows effective language/width at active screen bottom center, uses a cancellable hide timer and ignores mouse events.
- ShortcutRecorder monitors only its own key settings window during explicit recording, cancels on Esc/focus loss, removes monitor when detached.
- Settings sidebar: general/shortcuts, candidates, punctuation, snippets, English dictionary, backup. Native open/save panels and destructive restore confirmation show document counts.
- Wire all callbacks in both IMK and Preview; existing secure-input and lifecycle cleanup hide HUD too.

- [x] Implement native UI and runtime integration, build App, fix compile errors, and verify existing checks still pass.
- [x] Render same-source settings/HUD/candidate examples with isolated sample data; visually inspect font sizes, pages, pin controls, errors and light/dark appearance. Label native renders honestly if desktop automation remains unavailable.
- [x] Commit task.

### Task 4: Verification, package and documentation

**Files:** README.md, docs/validation.md, macos/Resources/Info.plist and DMG-安裝說明.txt.

**Interfaces:** consumes all preceding features; produces EasySmartInput-0.3.0-arm64-dev.dmg and SHA-256 in primary dist/dmg.

- [x] Document new UI, shortcut scope/restrictions, backup replacement semantics and feature 6 cancellation; update version/build.
- [x] Run required Rust/Swift/build checks, measure warm-key latency, verify installer backup behavior and readonly-mounted DMG metadata/resources/signatures/SHA-256.
- [x] Dispatch one fresh final reviewer over this task range; fix Important/Critical findings with reproducing tests and green suite, record deferred minors if any.
- [x] Commit final verification and deliver package, usage notes and explicit limits of actual IMK/UI validation.
