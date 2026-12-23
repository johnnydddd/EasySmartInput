import Foundation
import AppKit

@MainActor
public final class SessionCoordinator {
    private let engine: EngineSession
    private let client: any TextClient
    private var active = true
    private var ownsMarkedText = false
    private var capsLockOn = NSEvent.modifierFlags.contains(.capsLock)
    private var aiTask: Task<Void, Never>?
    private var aiGeneration: UInt64 = 0
    private var aiIsEvaluating = false
    public var canUseLocalAI: () -> Bool = { false }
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
    public var aiStatusText: String {
        guard preferences.aiCandidateRankingEnabled else { return "AI 已停用" }
        guard LocalAIWorker.shared.isAvailable else { return "AI 模型未下載" }
        if LocalAIWorker.shared.startupFailed { return "AI 運算模式啟動失敗" }
        if aiIsEvaluating { return "AI 判斷中" }
        return LocalAIWorker.shared.isReady ? "AI 就緒" : "AI 載入中"
    }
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
        if event.type == .keyDown, presentation.candidatesVisible,
           event.modifierFlags.intersection([.command, .control, .option, .shift]).isEmpty,
           let label = InputEventMapper.keyLabel(for: event.keyCode),
           let digit = Int(label), (1...9).contains(digit) {
            let page = CandidatePage(count: presentation.candidates.count,
                selectedIndex: presentation.selectedIndex, pageSize: preferences.candidatePageSize)
            let index = page.indices.lowerBound + digit - 1
            if page.indices.contains(index) { return handle(.selectCandidate(index)) }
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
            invalidateAI()
            let response = try engine.handle(event)
            apply(response)
            scheduleAI()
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
            if !ownsMarkedText || previous.preedit != response.preedit
                || previous.selectionUtf16.location != response.selectionUtf16.location
                || previous.selectionUtf16.length != response.selectionUtf16.length {
                client.setMarkedText(response.preedit,
                    selection: NSRange(location: response.selectionUtf16.location, length: response.selectionUtf16.length))
            }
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
        invalidateAI()
        do {
            let previous = presentation
            let response = try engine.handle(.getPreferences)
            presentation.preferences = response.preferences
            presentation.aiSelectionNotice = nil
            if preferences.aiCandidateRankingEnabled { LocalAIWorker.shared.warm() }
            else { LocalAIWorker.shared.stop(); LocalAIModelManager.shared.cancel() }
            presentation.inputMode = response.inputMode
            presentation.error = response.error
            onPresentationChange?(presentation)
            notifyModeStatus(previous: previous)
        } catch {
            presentation.error = error.localizedDescription
            onPresentationChange?(presentation)
        }
    }
    private func invalidateAI() {
        aiGeneration &+= 1
        aiIsEvaluating = false
        aiTask?.cancel()
        aiTask = nil
    }

    private func publishAIStatus() {
        var status = presentation
        status.aiSelectionNotice = nil
        onPresentationChange?(status)
    }

    private func scheduleAI() {
        guard active, client.isValid, canUseLocalAI(), preferences.aiCandidateRankingEnabled,
              presentation.inputMode == .mixed, !presentation.preedit.isEmpty,
              !presentation.candidatesVisible, LocalAIWorker.shared.isAvailable else { return }
        let generation = aiGeneration
        aiTask = Task { [weak self] in
            guard let self else { return }
            // Review the new tail as soon as a complete syllable is available.
            // Only the contextual follow-up waits for a brief quiet period.
            await self.evaluateAI(.getAiTailRequest, generation: generation)
            guard !Task.isCancelled, self.aiGeneration == generation else { return }
            try? await Task.sleep(nanoseconds: 60_000_000)
            await self.evaluateAI(.getAiRequest, generation: generation)
        }
    }

    private func evaluateAI(_ event: InputEvent, generation: UInt64) async {
        guard !Task.isCancelled, aiGeneration == generation, active, client.isValid,
              canUseLocalAI(), preferences.aiCandidateRankingEnabled,
              let snapshot = try? engine.handle(event).aiRankingRequest else { return }
        aiIsEvaluating = true
        publishAIStatus()
        let started = DispatchTime.now()
        var result = await LocalAIWorker.shared.rank(snapshot)
        // A just-cancelled previous inference may still occupy the single CPU
        // worker. Retry once without queuing stale requests.
        if result == nil, !Task.isCancelled, aiGeneration == generation, LocalAIWorker.shared.isReady {
            try? await Task.sleep(nanoseconds: 20_000_000)
            if !Task.isCancelled, aiGeneration == generation, active, client.isValid, canUseLocalAI() {
                result = await LocalAIWorker.shared.rank(snapshot)
            }
        }
        guard !Task.isCancelled, aiGeneration == generation,
              active, client.isValid, canUseLocalAI() else { return }
        aiIsEvaluating = false
        guard let result, preferences.aiCandidateRankingEnabled,
              DispatchTime.now().uptimeNanoseconds - started.uptimeNanoseconds <= 100_000_000,
              let response = try? engine.handle(.applyAiRanking(result)) else {
            publishAIStatus()
            return
        }
        apply(response)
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
        invalidateAI()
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
