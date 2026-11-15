# Input-source discovery repair

Goal: Fix the installed input method missing from Keyboard settings after reboot, preserve personal data and old App backups, and deliver a corrected installer.

Evidence: The signed 0.3.2 App existed in ~/Library/Input Methods. TIS could enumerate ABC and 318 installed sources but no EasySmartInput. Explicit registration and LaunchServices refresh returned noErr without a source. Adding CFBundleSignature alone did not change this. Changing only the bundle/input-mode identity to dev.easysmartinput.inputmethod.EasySmartInput immediately exposed the parent source and zh-Hant Mixed mode (320 total). The identifier now has the required interior .inputmethod. segment. This diagnosis did not select an input source or call TISEnableInputSource.

Implementation:
- [x] Add canonical input-method identity and reject old non-discoverable or inconsistent payload metadata; test good/new identity and bad/old identity before implementation.
- [x] Resolve IMK server bundle and connection from its own Info.plist. Match the connection to the bundle namespace and localize the input-mode name.
- [x] Add a main-thread registrar that checks the actual expected input mode after TISRegisterInputSource; noErr alone is insufficient. Test noErr/empty, noErr/expected mode, wrong mode and registration error with injected system boundaries; never register test fixtures.
- [x] Show verified discovery or a registration warning in the graphical installer after copying; do not select or enable sources explicitly.
- [x] Build 0.3.3/build 8, run installer and existing Swift checks, replace the user's diagnosed App transactionally with a backup, and verify actual system enumeration and names without selecting it.
- [x] Package and verify the corrected read-only DMG, record real results and limitations, and commit the fix.

Constraints: Use the existing desktop project/feature branch. Keep ~/Library/Application Support/QuickInput data paths. Do not alter unrelated input sources, force logout, weaken security settings, or delete the original App backups. UI automation is unavailable; validate the actual system catalog via Carbon and do not claim cross-App typing has been tested.
