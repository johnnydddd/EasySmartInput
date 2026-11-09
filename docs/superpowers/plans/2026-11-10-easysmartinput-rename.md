# EasySmartInput Rename Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Rename the macOS input method and its deliverables to EasySmartInput.

**Architecture:** Update the product name, executable product, InputMethodKit identity, UI strings and packaging together. Retain Rust/Swift module identifiers and the existing user-data locations so personal vocabulary and snippets remain available without database copying.

**Tech Stack:** Swift, InputMethodKit, Swift Package Manager, Rust, Bash, macOS app bundles and DMG.

**Spec:** User request on 2026-11-10: “quickinput 有被使用了，這個軟體改名為 EasySmartInput”.

## Global Constraints

- Product spelling: `EasySmartInput`; main bundle `EasySmartInput.app`; preview `EasySmartInput Preview.app`.
- Main executable/product: `EasySmartInputIME`; internal Swift target remains `QuickInputIME`.
- Bundle IDs: `dev.easysmartinput.inputmethod` and `dev.easysmartinput.preview`; IMK connection `EasySmartInput_Connection`; Objective-C controller `EasySmartInputController`.
- Version 0.2.1, build 3; deployment target remains macOS 13.
- Preserve `~/Library/Application Support/QuickInput/user.sqlite3` and the existing temporary preview profile. Do not copy, rename or delete live databases.
- Keep the user-approved icon artwork and all input behavior unchanged.
- Do not move the project directory, install/register an input source, or remove historical packages.
- DMG deliverables remain in the primary project's `dist/dmg/`.

## Review Focus

- Bundle executable and IMK controller/connection names must agree with runtime code.
- Preview launch must recognize the new bundle ID and strip input-method registration metadata.
- Both settings and input controllers must continue opening the same legacy database path.
- New install/upgrade must use EasySmartInput.app, preserve backups and leave unrelated QuickInput.app untouched.
- README/install instructions and DMG contents must name the product consistently; historical validation records remain historical.

---

### Task 1: Rename and package the product

**Files:**
- Modify: `macos/Package.swift`, `macos/Resources/Info.plist`, `macos/Resources/DMG-安裝說明.txt`.
- Modify: `macos/Sources/QuickInputIME/{main,InputController,SettingsController,PreviewController,CandidatePanel,SnippetPanel}.swift`.
- Modify: `scripts/{build-app,build-dmg,install-dev,test-install}.sh`, `README.md`, `THIRD_PARTY_NOTICES.md`, `docs/validation.md`.

**Interfaces:**
- Consumes: existing Rust ABI, Swift modules and SQLite profiles unchanged.
- Produces: EasySmartInput.app, EasySmartInput Preview.app, EasySmartInput-0.2.1-arm64-dev.dmg and SHA-256.

- [x] Update metadata/runtime identity, display strings, product and packaging paths as one coherent change. Accept EASYSMARTINPUT_RESOURCES and EASYSMARTINPUT_INSTALL_DIR while retaining old environment-variable fallbacks.
- [x] Update current documentation and add an upgrade note: install/add the new input source, preserve legacy personal-data location, and manually retire the old source after switching to ABC.
- [x] Run shell syntax checks, `git diff --check`, `./scripts/test-swift.sh`, `./scripts/build-dmg.sh`, and `./scripts/test-install.sh`. Expected: all successful.
- [x] Mount the new DMG read-only; inspect new app/executable and all IMK metadata, verify signatures and SHA-256, and unmount it. Expected: identities agree, legacy data paths remain unchanged, and the new name is visible throughout the deliverable.
- [x] Review the complete diff and record the validation outcome.
