# Settings and Snippets Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Persist configurable Chinese punctuation and exact-trigger, Tab-confirmed text snippets, with native settings and a nonactivating suggestion window.

**Architecture:** Extend the shared Rust UserStore cache/writer and version 1 JSON protocol. Rust owns punctuation mapping, token snapshots and snippet confirmation; SwiftUI manages settings, and AppKit presents suggestions through the existing per-client coordinator.

**Tech Stack:** Rust, rusqlite, serde, Swift 6.2 in Swift 5 mode, SwiftUI, AppKit, InputMethodKit.

**Spec:** docs/superpowers/specs/2026-11-09-settings-snippets-design.md

## Global Constraints

- Default halfwidth; English and digits remain halfwidth; English mode punctuation remains ASCII.
- No generated English completion or automatic expansion; exact configured trigger plus explicit Tab/click only.
- No global text reads/deletions; only own marked text may be replaced; preserve shortcuts and IMK lifecycle.
- Token-local settings snapshots; shared persistent cache and one background writer; retain fallback warnings.
- No automatic input-source installation, system preference changes, network use while typing or new dependencies.
- Keep macOS 13 configured floor and explicit unverified system compatibility; output DMG in main project dist/dmg.

## File Responsibilities

- core/src/settings.rs: preference/snippet types, validation and Chinese punctuation mapping.
- core/src/store.rs: additive schema, shared cache, persistence/fallback for preferences and snippets.
- core/src/model.rs: management/confirmation events and response fields.
- core/src/engine.rs: token snapshots, exact suggestion state and English prefix buffering/confirmation.
- core/tests/settings_snippets.rs: store/protocol and engine regressions.
- QuickInputBridge/EngineModels.swift + SettingsModel.swift: version 1 models, editable settings state/CRUD.
- QuickInputIME/SettingsView.swift + SettingsController.swift: native settings pages and usable window sizing.
- QuickInputIME/SnippetPanel.swift + CompositionPanels.swift: suggestion panel and shared candidate/suggestion presentation.
- InputController.swift + PreviewController.swift: connect shared presentation and confirm action.
- QuickInputChecks: real Rust/TextView and settings model checks; separate new check file if helpful.
- README + validation + DMG instructions: usage and evidence; existing packaging scripts produce verified deliverables.

## Review Focus

1. English prefixes crossing word/edit boundaries must not replace unrelated host text.
2. Stale/dismissed snippet clicks or settings edits must not insert an unrelated expansion.
3. Chinese tone, raw fallback, punctuation-literal and Shift+Tab paths must retain intended priority.
4. Mutable settings snapshots and fallback caches must agree across multiple controllers.
5. Nonactivating panels must fit screens, preserve focus and hide correctly across cancellation/deactivation.

## Task 1 — Store and punctuation

- [x] Write and run failing wire/store tests: get/update preferences, snippet CRUD/validation, reopen/fallback, preserved legacy data.
- [x] Add models/schema/cache/writer with no new dependencies; add full Chinese punctuation mapping.
- [x] Write/run failing engine punctuation tests, implement snapshot-aware mapping for literal keys.
- [x] Run cargo test --workspace, fmt, clippy; commit.

## Task 2 — Snippet input

- [x] Write/run failing traces for exact matching, complete-prefix distinction, mixed/English, Tab/Shift+Tab, Esc, edits/navigation, snapshots/stale confirmation and Unicode/multiline.
- [x] Implement token-aware English probe and suggestion state; preserve nonmatching text and selected Chinese candidates.
- [x] Run full Rust suite and static checks; commit.

## Task 3 — Swift settings and presentation

- [x] Write/run failing real Rust+NSTextView and SettingsModel checks for settings persistence/CRUD, exact replacement, cancellation and shortcuts.
- [x] Add JSON models/model operations; create native settings pages and shared panel coordinator.
- [x] Run Swift checks and release build; use native Preview to verify Chinese punctuation, Tab insertion, Esc and multiline text. Settings model add/edit/delete covered by real Rust checks.
- [ ] Manual settings layout/mouse CRUD and floating-panel visual/click acceptance: automation service crashes on settings-window reads; explicitly documented as pending.
- [x] Run complete relevant suites, record evidence and commit.

## Task 4 — Review and deliver

- [x] Independent final branch-delta review. Regrade findings; fix Important/Critical once using RED→GREEN plus green suites; record minor findings.
- [x] Update docs, rebuild signed development DMG in primary project dist/dmg, verify image/checksum and final git status.
- [x] Report implemented settings, usage, practical limits and artifact links. Do not claim system IMK acceptance tests were run.

## Execution evidence

Implementation, whole suites and independent review fixes completed; see docs/validation.md. Settings visual/mouse acceptance and floating-panel visual capture remain pending because the native automation service crashes when reading the settings window; this is an explicit verification limitation, not a claimed pass. Native input traces and model CRUD were verified.
