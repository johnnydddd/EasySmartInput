# EasySmartInput Warm Porcelain Icons Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Apply the user-selected 中／E diagonal icon in palette 01 to EasySmartInput and deliver its editable generator, icon assets and updated DMG.

**Architecture:** Extend the existing native Swift icon generator to draw the approved geometry at each iconset resolution and export a vector template for the input menu. Compile the iconset with iconutil, bundle both assets before signing, and preserve all input behavior and existing identifiers/data locations.

**Tech Stack:** Swift, AppKit, CoreGraphics, CoreText, iconutil and existing Bash packaging.

**Spec:** User selected design 2 “斜向接力”, then palette 01 “暖瓷朱紅” from the rendered five-palette comparison. Background #F4EFE6, 中 #B3392F, E #30343B. Approved reference: primary project `artifacts/icon-design/palettes/easysmartinput-five-palettes-v1.png`.

## Global Constraints

- Preserve the 中 upper-left / E lower-right composition and central slash.
- Use native vector/text drawing rather than altering the earlier Q raster artwork.
- App icon: transparent outside the warm rounded-square tile; 16/32/128/256/512 pt at 1x and 2x (10 PNG files), compiled as EasySmartInput.icns.
- Input-menu icon: transparent black vector PDF, 18×18 pt, with small-size optical adjustments; TISIconIsTemplate=true so the system can tint the icon.
- Package version 0.2.2 / build 4. Keep macOS 13 deployment target, product/IMK identities and profile locations unchanged.
- Do not install, register, activate or change the user's live input method.
- User deliverables go under the primary project's artifacts/icon-design and dist/dmg folders.

## Review Focus

- Retina iconset filenames must correspond to actual pixel dimensions; 1024 master must keep transparent margins.
- Both App and Preview must include a valid CFBundleIconFile resource.
- Input-method and mode icon references must resolve to the template PDF and retain new product identity.
- Small text/slash must remain separated, uncropped and visible at 16/18/32 px.
- Generated graphics and packaging must fail the build cleanly if output generation or iconutil fails.

---

### Task 1: Generate, package and verify the approved icons

**Files:**
- Modify: scripts/make-icons.swift, scripts/build-app.sh, macos/Resources/Info.plist.
- Modify: README.md and docs/validation.md.
- Deliver: generated iconset, 1024 PNG, vector App/menu PDFs and ICNS in the primary project's artifacts/icon-design directory; EasySmartInput-0.2.2-arm64-dev.dmg.

**Interfaces:**
- Consumes: selected palette/layout and unchanged product identity.
- Produces: `swift scripts/make-icons.swift OUTPUT_DIRECTORY` writes EasySmartInput.iconset, EasySmartInput.pdf (menu), EasySmartInput-app.pdf, EasySmartInput-1024.png and 18/36 px menu PNGs.

- [x] Implement native drawing and update the build to compile/copy icons before signing; set CFBundleIconFile and template flags.
- [x] Generate user assets and visually inspect the master, small sizes, and black/white template previews.
- [x] Build DMG; check all PNG dimensions/alpha, iconutil round-trip, PDF media boxes, bundled resources, version/identifiers, signatures, readonly DMG mount and SHA-256.
- [x] Run shell/plist/diff checks and the existing installer regression checks. No new mirrored tests for artwork.
- [x] Have a fresh reviewer inspect the complete task diff; record results, commit and deliver the approved icon and package.
