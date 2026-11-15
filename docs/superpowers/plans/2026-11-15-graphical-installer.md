# Graphical Installer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver a DMG with a native graphical installer that backs up the old input method, installs the new App, and opens Keyboard settings.

**Architecture:** A Foundation-only InstallerCore performs a staged, verified, rollback-capable install. A separate SwiftUI/AppKit executable embeds the input method payload, so installation also works from a read-only or translocated DMG. The Rust engine remains unchanged.

**Tech Stack:** Swift 6.2 toolchain / Swift 5 language mode, macOS 13+, Foundation, AppKit, SwiftUI, ditto, codesign, hdiutil.

**Spec:** The approved scope below records the three-step flow proposed in chat and accepted by the user with「新增圖形化安裝」.

## Approved scope

Open DMG → double-click「安裝 EasySmartInput」→ click「安裝」→ automatically back up and copy → open Keyboard settings and guide first activation. Install for the current account at ~/Library/Input Methods/EasySmartInput.app. Keep personal data unchanged. Show version, destination, progress, errors and backup location. On failure, preserve or restore the previous App. Do not change input sources, kill processes or log the user out. Test installation only in temporary directories.

## Global Constraints

- Work in /Users/johnnymac/Desktop/Projects/EasySmartInput on a feature branch; do not create another hidden worktree.
- No additional dependencies, administrator helper, global keyboard monitoring or permissions.
- Embed the payload inside the installer bundle; do not rely on neighboring DMG files.
- Bump the delivered App to 0.3.2 / build 7; derive installer metadata from its embedded payload.
- Do not install into the user's real Input Methods folder during verification.
- Keep DMG and SHA-256 outputs in the primary project's dist/dmg.

## Review Focus

- Copy or verification failure must leave the old installation intact.
- Verification after replacing the App must restore the backup on failure.
- Existing symlink destinations or concurrent installers must not overwrite unrelated data.
- Payload and destination paths may include Chinese, spaces or symlink aliases.
- Closing or quitting the GUI while installing must not interrupt the transaction.

### Task 1: Transactional installation core

**Files:** Create macos/Sources/InstallerCore/AppInstaller.swift; macos/Tests/InstallerChecks/main.swift. Modify macos/Package.swift. Create scripts/test-installer.sh.

**Interfaces:** AppInstaller.init(verify:copy:); install(source:destinationDirectory:) throws -> InstallationResult(destination:backup:version:). Static verifySignature(_:) and copyApplication(from:to:) use absolute system tools. PayloadMetadata.read(from:) validates the input-method bundle identifier, executable and version.

- [ ] Write filesystem checks for fresh install, upgrade backup, missing/wrong payload, copy failure, staging/final verification failure, symlink destination, same/nested path, Chinese/spaced paths and concurrent installation. Keep all fixtures in temporary directories.
- [ ] Run with a not-implemented core and record the expected failing checks.
- [ ] Implement staged copy, pre/post verification, unique backups, rollback and a per-destination advisory lock.
- [ ] Run checks to green; exercise real ditto/codesign against the built payload as integration coverage.
- [ ] Commit the core and test changes.

### Task 2: Graphical installer and DMG integration

**Files:** Create macos/Sources/EasySmartInputInstaller/{main.swift,InstallerModel.swift,InstallerView.swift}; scripts/build-installer.sh. Modify macos/Package.swift, scripts/build-dmg.sh, macos/Resources/Info.plist, macos/Resources/DMG-安裝說明.txt, README.md.

**Interfaces:** GUI consumes AppInstaller and PayloadMetadata from Task 1. build-installer.sh creates dist/安裝 EasySmartInput.app with Resources/Payload/EasySmartInput.app. build-dmg.sh invokes that script and packages the installer, installation guide and third-party notices.

- [ ] Build a native installer with version, destination, ABC reminder, install/progress/success/retry states, backup reveal and Keyboard settings action. Disable closing and quitting during installation.
- [ ] Build/sign the installer with an embedded signed payload; verify outer and inner signatures.
- [ ] Update version and installation/build documentation for the new flow.
- [ ] Build the DMG, mount read-only and run real core installation from the embedded payload into a temporary directory.
- [ ] Inspect the GUI and commit changes.

### Task 3: Verification and final review

**Files:** Update docs/validation.md and this plan; save logs/review artifacts in this plan's .superpowers workspace and user-facing previews in artifacts/.

- [ ] Run the installer checks, existing Swift checks, Rust suite, shell syntax and git diff checks.
- [ ] Verify DMG checksums, metadata, read-only embedded payload and signatures.
- [ ] Dispatch one fresh reviewer for the whole feature; resolve material findings with regression checks.
- [ ] Record actual results and limitations, commit and deliver the DMG without installing into the user's system.
