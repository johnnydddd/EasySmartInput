import Foundation
import AppKit

@MainActor
public final class SessionCoordinator {
    private let engine: EngineSession
    private let aiWorker: any CandidateRanker
    private let client: any TextClient
    private let modeMemory: AppInputModeMemory
    private var currentBundleID: String?
    private var active = true
    private var ownsMarkedText = false
    private var capsLockOn = NSEvent.modifierFlags.contains(.capsLock)
    private var aiTask: Task<Void, Never>?
    private var aiGeneration: UInt64 = 0
    private var aiIsEvaluating = false
    public var canUseLocalAI: () -> Bool
    private var preferencesObserver: NSObjectProtocol?
    public private(set) var presentation = EngineResponse.empty
    public var onPresentationChange: ((EngineResponse) -> Void)?
    public var onOpenSettings: (() -> Void)?
    public var onModeStatusChange: ((InputMode, InputPreferences) -> Void)?
    public var onSessionEnd: (() -> Void)?

    public init(engine: EngineSession, client: any TextClient,
                aiWorker: any CandidateRanker = LocalAIWorker.shared,
                canUseLocalAI: @escaping () -> Bool = { false },
                modeMemory: AppInputModeMemory = .shared) {
        self.aiWorker = aiWorker
        self.canUseLocalAI = canUseLocalAI
        self.modeMemory = modeMemory
        self.engine = engine; self.client = client
        refreshPreferences()
        preferencesObserver = NotificationCenter.default.addObserver(forName: .easySmartInputPreferencesDidChange,
            object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.refreshPreferences() }
            }
    }
    isolated deinit { if let preferencesObserver { NotificationCenter.default.removeObserver(preferencesObserver) } }
    public var preferences: InputPreferences { presentation.preferences ?? .init() }
    public var aiStatusText: String {
        guard preferences.aiCandidateRankingEnabled else { return "AI 已停用" }
        if aiWorker.isPreparing { return "AI 模型準備中" }
        guard aiWorker.isAvailable else { return "AI 模型尚未就緒" }
        if aiWorker.startupFailed { return "AI 運算模式啟動失敗" }
        if aiIsEvaluating { return "AI 判斷中" }
        if aiWorker.isIdle { return "AI 待命" }
        return aiWorker.isReady ? "AI 就緒" : "AI 載入中"
    }
    public func activate(bundleID: String? = nil) {
        synchronizeKeyboardModifiers()
        cancel()
        active = true
        currentBundleID = bundleID
        refreshPreferences()
        if preferences.rememberModePerApp, let bundleID,
           let mode = modeMemory.mode(for: bundleID), mode != presentation.inputMode {
            _ = handle(.setInputMode(mode))
        }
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
           let digit = InputEventMapper.candidateDigit(for: event.keyCode), (1...9).contains(digit) {
            let page = CandidatePage(count: presentation.candidates.count,
                selectedIndex: presentation.selectedIndex, pageSize: preferences.candidatePageSize)
            let index = page.indices.lowerBound + digit - 1
            // An unused number on a short page must not become a tone key.
            guard page.indices.contains(index) else { return true }
            return handle(.selectCandidate(index))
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
            if let query = event.readOnly {
                return try engine.handle(query).handled
            }
            invalidateAI()
            let routedEvent = candidateNavigation(event)
            var response = try engine.handle(routedEvent)
            if presentation.inputMode == .mixed,
               let punctReq = response.aiPunctuationRequest,
               preferences.aiCandidateRankingEnabled,
               preferences.punctuationWidth == .smart,
               canUseLocalAI(),
               aiWorker.isReady,
               let punctResult = aiWorker.punctuateSynchronously(punctReq, timeoutMs: 85),
               punctResult.changed,
               PunctuationSafety.isValidRestoration(original: punctReq.text, punctuated: punctResult.punctuated) {
                response.commitText = punctResult.punctuated
            }
            if presentation.inputMode == .mixed, let commit = response.commitText {
                response.commitText = spacedCommit(commit, event: event)
            }
            apply(response)
            if response.handled, routedEvent.type == "toggle_input_mode",
               preferences.rememberModePerApp, let currentBundleID {
                modeMemory.remember(response.inputMode, for: currentBundleID)
            }
            scheduleAI()
            return response.handled
        } catch {
            cancel()
            presentation.error = error.localizedDescription
            onPresentationChange?(presentation)
            return false
        }
    }
    private func candidateNavigation(_ event: InputEvent) -> InputEvent {
        guard presentation.candidatesVisible, preferences.candidateOrientation == .vertical,
              let index = presentation.selectedIndex, let key = event.key, let flags = event.modifiers,
              !flags.command, !flags.control, !flags.option, !flags.shift else { return event }
        let rows = preferences.candidatePageSize
        let count = presentation.candidates.count
        if presentation.candidateColumns == 1 {
            guard key == .right, count > rows else { return event }
            presentation.expandedCandidates = true
            return .highlightCandidate(index)
        }

        let pageSize = rows * presentation.candidateColumns
        switch key {
        case .right:
            let nextColumn = (index / rows + 1) * rows
            return .highlightCandidate(nextColumn < count ? min(index + rows, count - 1) : index)
        case .left:
            if index % pageSize < rows {
                presentation.expandedCandidates = nil
                return .highlightCandidate(index)
            }
            return .highlightCandidate(index - rows)
        case .pageUp:
            return .highlightCandidate(max(0, index - pageSize))
        case .pageDown:
            return .highlightCandidate(min(count - 1, index + pageSize))
        default:
            return event
        }
    }

    private func spacedCommit(_ commit: String, event: InputEvent) -> String {
        // Shortcut expansions are user-authored text. Only format the marked
        // composition before the expansion.
        if event.type == "confirm_snippet" || (event.key == .tab && event.modifiers?.shift != true),
           let snippet = presentation.snippetSuggestion, commit.hasSuffix(snippet.expansion) {
            let prefix = String(commit.dropLast(snippet.expansion.count))
            return EnglishWordSpacing(prefix).text + snippet.expansion
        }
        let selectedIndex = event.type == "select_candidate" ? event.index
            : (presentation.candidatesVisible ? presentation.selectedIndex : nil)
        if let selectedIndex, presentation.candidates.indices.contains(selectedIndex),
           presentation.candidates[selectedIndex].kind == "raw" {
            return commit
        }
        return EnglishWordSpacing(commit).text
    }

    public func apply(_ response: EngineResponse) {
        guard client.isValid else { return }
        let previous = presentation
        var response = response
        response.preferences = response.preferences ?? presentation.preferences ?? .init()
        if response.candidatesVisible, previous.candidatesVisible,
           response.preferences?.candidateOrientation == .vertical {
            response.expandedCandidates = previous.expandedCandidates
        }
        if response.inputMode == .mixed, !response.preedit.isEmpty {
            let spacing = EnglishWordSpacing(response.preedit)
            response.preedit = spacing.text
            response.selectionUtf16 = spacing.map(response.selectionUtf16)
            if let notice = response.aiSelectionNotice {
                response.aiSelectionNotice = AiSelectionNotice(text: notice.text,
                    rangeUtf16: spacing.map(notice.rangeUtf16), kind: notice.kind)
            }
        }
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
        do {
            let previous = presentation
            let response = try engine.handle(.getPreferences)
            if response.preferences?.aiCandidateRankingEnabled != previous.preferences?.aiCandidateRankingEnabled
                || response.preferences?.aiModelTier != previous.preferences?.aiModelTier
                || response.inputMode != previous.inputMode {
                invalidateAI()
            }
            presentation.preferences = response.preferences
            if preferences.candidateOrientation != .vertical { presentation.expandedCandidates = nil }
            presentation.aiSelectionNotice = nil
            let aiEnabled = preferences.aiCandidateRankingEnabled
            if !aiEnabled || (active && canUseLocalAI()) {
                aiWorker.configure(enabled: aiEnabled, tier: preferences.aiModelTier)
            }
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
        guard active, preferences.aiCandidateRankingEnabled, presentation.inputMode == .mixed,
              !presentation.preedit.isEmpty, !presentation.candidatesVisible,
              presentation.snippetSuggestion == nil, client.isValid, canUseLocalAI(),
              aiWorker.isAvailable else { return }
        if aiWorker.isIdle { aiWorker.warm() }
        let generation = aiGeneration
        aiTask = Task { [weak self] in
            guard let self else { return }
            // Review the new tail as soon as a complete syllable is available.
            // Only the contextual follow-up waits for a brief quiet period.
            await self.evaluateAI(.getAiTailRequest, generation: generation)
            guard !Task.isCancelled, self.aiGeneration == generation else { return }
            try? await Task.sleep(nanoseconds: 60_000_000)
            guard !Task.isCancelled, self.aiGeneration == generation else { return }
            await self.evaluateAI(.getAiRequest, generation: generation)
            if self.preferences.punctuationWidth == .smart {
                await self.evaluatePunctuation(generation: generation)
            }
            // Revisit recent syllables even when a previous phrase decision
            // was confident. Stop immediately when the composition changes.
            guard let last = self.presentation.preedit.unicodeScalars.last,
                  last.properties.isIdeographic else { return }
            let limit = min(16, self.presentation.preedit.unicodeScalars.count - 1)
            guard limit > 0 else { return }
            var modifiedByBackward = false
            for distance in 1...limit {
                guard !Task.isCancelled, self.aiGeneration == generation else { return }
                let before = self.presentation.preedit
                await self.evaluateAI(.backwardReview(distance: distance), generation: generation,
                                      correctionsOnly: true)
                if self.presentation.preedit != before { modifiedByBackward = true }
            }
            if modifiedByBackward, self.preferences.punctuationWidth == .smart,
               !Task.isCancelled, self.aiGeneration == generation {
                await self.evaluatePunctuation(generation: generation)
            }
        }
    }

    /// 在組字停頓期間於背景預先計算智慧標點並快取至 Rust 引擎，讓後續按 Enter 零延遲送出。
    private func evaluatePunctuation(generation: UInt64) async {
        guard !Task.isCancelled, aiGeneration == generation, active, client.isValid,
              canUseLocalAI(), preferences.aiCandidateRankingEnabled,
              preferences.punctuationWidth == .smart,
              let request = try? engine.handle(.getAiPunctuationRequest).aiPunctuationRequest else { return }
        let started = DispatchTime.now()
        let result = await aiWorker.punctuate(request)
        guard !Task.isCancelled, aiGeneration == generation, active, client.isValid,
              canUseLocalAI(), preferences.aiCandidateRankingEnabled,
              DispatchTime.now().uptimeNanoseconds - started.uptimeNanoseconds <= 100_000_000,
              let result, result.changed,
              PunctuationSafety.isValidRestoration(original: request.text, punctuated: result.punctuated) else {
            return
        }
        _ = try? engine.handle(.applyAiPunctuation(revision: result.revision, punctuated: result.punctuated))
    }

    private func evaluateAI(_ event: InputEvent, generation: UInt64, correctionsOnly: Bool = false) async {
        guard !Task.isCancelled, aiGeneration == generation, active, client.isValid,
              canUseLocalAI(), preferences.aiCandidateRankingEnabled,
              let snapshot = try? engine.handle(event).aiRankingRequest else { return }
        aiIsEvaluating = true
        if !correctionsOnly { publishAIStatus() }
        let started = DispatchTime.now()
        var result = await aiWorker.rank(snapshot)
        // A just-cancelled previous inference may still occupy the single CPU
        // worker. Retry once without queuing stale requests.
        if result == nil, !Task.isCancelled, aiGeneration == generation, aiWorker.isReady {
            try? await Task.sleep(nanoseconds: 20_000_000)
            if !Task.isCancelled, aiGeneration == generation, active, client.isValid, canUseLocalAI() {
                result = await aiWorker.rank(snapshot)
            }
        }
        guard !Task.isCancelled, aiGeneration == generation,
              active, client.isValid, canUseLocalAI() else { return }
        aiIsEvaluating = false
        guard let result, preferences.aiCandidateRankingEnabled,
              DispatchTime.now().uptimeNanoseconds - started.uptimeNanoseconds <= 100_000_000,
              let response = try? engine.handle(.applyAiRanking(result)) else {
            if !correctionsOnly { publishAIStatus() }
            return
        }
        if !correctionsOnly || response.aiSelectionNotice?.kind == .selected { apply(response) }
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
        currentBundleID = nil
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
