import Foundation
import AppKit

@MainActor
public final class SessionCoordinator {
    private let engine: EngineSession
    private let client: any TextClient
    private var active = true
    private var ownsMarkedText = false
    private var capsLockOn = NSEvent.modifierFlags.contains(.capsLock)
    private var preferencesObserver: NSObjectProtocol?
    public private(set) var presentation = EngineResponse.empty
    public var onPresentationChange: ((EngineResponse) -> Void)?
    public var onOpenSettings: (() -> Void)?
    public var onModeStatusChange: ((InputMode, InputPreferences) -> Void)?
    public var onSessionEnd: (() -> Void)?

    public init(engine: EngineSession, client: any TextClient) {
        self.engine = engine; self.client = client
        refreshPreferences()
        preferencesObserver = NotificationCenter.default.addObserver(forName: .easySmartInputPreferencesDidChange,
            object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.refreshPreferences() }
            }
    }
    deinit { if let preferencesObserver { NotificationCenter.default.removeObserver(preferencesObserver) } }
    public var preferences: InputPreferences { presentation.preferences ?? .init() }
    public func activate() {
        synchronizeKeyboardModifiers()
        cancel()
        active = true
        refreshPreferences()
    }
    @discardableResult
    public func handle(_ event: NSEvent) -> Bool {
        guard active, client.isValid else { cancel(); return false }
        if event.type == .keyDown, !ShortcutRecordingState.isRecording,
           let action = preferences.shortcuts.action(matching: event) {
            if !event.isARepeat { performShortcut(action) }
            return true
        }
        if event.type == .leftMouseDown {
            commitComposition()
            return false
        }
        if event.type == .flagsChanged, event.keyCode == 57 {
            let current = event.modifierFlags.contains(.capsLock)
            let changed = current != capsLockOn
            capsLockOn = current
            guard event.modifierFlags.intersection([.shift, .command, .control, .option]).isEmpty else { return false }
            guard changed else { return true }
        }
        guard let input = InputEventMapper.convert(event) else { return false }
        return handle(input)
    }
    public func synchronizeKeyboardModifiers(_ flags: NSEvent.ModifierFlags = NSEvent.modifierFlags) {
        capsLockOn = flags.contains(.capsLock)
    }
    @discardableResult
    public func handle(_ event: InputEvent) -> Bool {
        guard active, client.isValid else { cancel(); return false }
        do {
            let response = try engine.handle(event)
            apply(response)
            return response.handled
        } catch {
            cancel()
            presentation.error = error.localizedDescription
            onPresentationChange?(presentation)
            return false
        }
    }
    public func apply(_ response: EngineResponse) {
        guard client.isValid else { return }
        let previous = presentation
        var response = response
        response.preferences = response.preferences ?? presentation.preferences ?? .init()
        if let commit = response.commitText, !commit.isEmpty {
            client.insertText(commit)
            // insertText replaces and ends our marked range. Sending another
            // empty marked string could replace the host's new selection.
            ownsMarkedText = false
        }
        if !response.preedit.isEmpty {
            client.setMarkedText(response.preedit,
                selection: NSRange(location: response.selectionUtf16.location, length: response.selectionUtf16.length))
            ownsMarkedText = true
        } else if ownsMarkedText {
            client.setMarkedText("", selection: NSRange(location: 0, length: 0))
            ownsMarkedText = false
        }
        presentation = response
        onPresentationChange?(response)
        notifyModeStatus(previous: previous)
    }
    public func refreshPreferences() {
        do {
            let previous = presentation
            let response = try engine.handle(.getPreferences)
            presentation.preferences = response.preferences
            presentation.inputMode = response.inputMode
            presentation.error = response.error
            onPresentationChange?(presentation)
            notifyModeStatus(previous: previous)
        } catch {
            presentation.error = error.localizedDescription
            onPresentationChange?(presentation)
        }
    }
    private func notifyModeStatus(previous: EngineResponse) {
        let oldWidth = previous.inputMode == .english ? PunctuationWidth.half : (previous.preferences ?? .init()).punctuationWidth
        let newWidth = presentation.inputMode == .english ? PunctuationWidth.half : preferences.punctuationWidth
        if active, client.isValid, preferences.showModeHint,
           previous.inputMode != presentation.inputMode || oldWidth != newWidth {
            onModeStatusChange?(presentation.inputMode, preferences)
        }
    }
    private func performShortcut(_ action: ShortcutAction) {
        if action == .toggleInputMode { _ = handle(.toggleInputMode); return }
        commitComposition()
        if action == .openSettings { onOpenSettings?(); return }
        do {
            guard var value = try engine.handle(.getPreferences).preferences else { return }
            if action == .togglePunctuationWidth { value.punctuationWidth = value.punctuationWidth == .half ? .full : .half }
            if action == .toggleSnippets { value.snippetsEnabled.toggle() }
            apply(try engine.handle(.updatePreferences(value)))
            NotificationCenter.default.post(name: .easySmartInputPreferencesDidChange, object: nil)
        } catch {
            presentation.error = error.localizedDescription
            onPresentationChange?(presentation)
        }
    }
    public func commitComposition() {
        guard active else { return }
        guard client.isValid else { cancel(); return }
        _ = handle(.commit)
    }
    public func deactivate() {
        guard active else { return }
        commitComposition()
        cancel()
        active = false
    }
    public func cancel() {
        onSessionEnd?()
        let mode = presentation.inputMode
        let prefs = presentation.preferences
        _ = try? engine.handle(.reset)
        if ownsMarkedText, client.isValid { client.setMarkedText("", selection: NSRange(location: 0, length: 0)) }
        ownsMarkedText = false
        presentation = .empty
        presentation.inputMode = mode
        presentation.preferences = prefs
        onPresentationChange?(presentation)
    }
}
