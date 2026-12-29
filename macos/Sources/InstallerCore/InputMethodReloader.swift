import AppKit
import Carbon

public enum InputMethodReloadResult {
    case notRunning
    case readyOnSelection
    case reloaded
    case reloadFailed
    case selectionRestoreFailed
}

@MainActor
public struct InputMethodReloader {
    private let destination: URL
    private let beforeInstall: [NSRunningApplication]

    public init(destination: URL) {
        self.destination = destination.standardizedFileURL
        beforeInstall = Self.running(at: self.destination)
    }

    public func reload() async -> InputMethodReloadResult {
        // Launch Services may still track the old bundle after it has been moved aside.
        var previous = beforeInstall.filter { !$0.isTerminated }
        let knownPIDs = Set(previous.map(\.processIdentifier))
        previous += Self.running(at: destination).filter { !knownPIDs.contains($0.processIdentifier) }
        guard !previous.isEmpty else { return .notRunning }
        guard let original = Self.currentSource(),
              let originalID = InputSourceRegistrar.identifier(original) else { return .reloadFailed }

        var temporaryID: String?
        if originalID == InputMethodIdentity.modeIdentifier {
            guard let layout = Self.temporaryLayout(),
                  let layoutID = InputSourceRegistrar.identifier(layout),
                  TISSelectInputSource(layout) == noErr else { return .reloadFailed }
            temporaryID = layoutID
            // Let InputMethodKit deactivate the old session before asking it to quit.
            try? await Task.sleep(for: .milliseconds(500))
        }

        let stopped = await Self.stop(previous)
        var launched = false
        if stopped, let temporaryID, Self.currentSourceID == temporaryID {
            launched = await launch(previousPIDs: Set(previous.map(\.processIdentifier)))
        }

        // A user selection made during the update takes precedence over the temporary layout.
        if let temporaryID, Self.currentSourceID == temporaryID {
            guard TISSelectInputSource(original) == noErr,
                  Self.currentSourceID == originalID else { return .selectionRestoreFailed }
            return stopped && launched ? .reloaded : .reloadFailed
        }
        return stopped ? .readyOnSelection : .reloadFailed
    }

    private static func running(at destination: URL) -> [NSRunningApplication] {
        NSRunningApplication.runningApplications(withBundleIdentifier: InputMethodIdentity.bundleIdentifier)
            .filter { !$0.isTerminated && $0.bundleURL?.standardizedFileURL.path == destination.path }
    }

    private static func currentSource() -> TISInputSource? {
        TISCopyCurrentKeyboardInputSource()?.takeRetainedValue()
    }

    private static var currentSourceID: String? {
        currentSource().flatMap(InputSourceRegistrar.identifier)
    }

    private static func temporaryLayout() -> TISInputSource? {
        let abc = InputSourceRegistrar.sources(matching: [kTISPropertyInputSourceID as String: "com.apple.keylayout.ABC"])
        if let layout = abc.first { return layout }
        return InputSourceRegistrar.sources(matching: [kTISPropertyInputSourceType as String: kTISTypeKeyboardLayout as String]).first
    }

    private static func stop(_ apps: [NSRunningApplication]) async -> Bool {
        // The user could have reselected EasySmartInput during the deactivation delay.
        guard let sourceID = currentSourceID, sourceID != InputMethodIdentity.modeIdentifier else { return false }
        for app in apps where !app.isTerminated { _ = app.terminate() }
        let deadline = ContinuousClock.now.advanced(by: .seconds(4))
        while apps.contains(where: { !$0.isTerminated }) && ContinuousClock.now < deadline {
            try? await Task.sleep(for: .milliseconds(100))
        }
        return apps.allSatisfy(\.isTerminated)
    }

    private func launch(previousPIDs: Set<pid_t>) async -> Bool {
        let configuration = NSWorkspace.OpenConfiguration()
        configuration.activates = false
        configuration.addsToRecentItems = false
        guard let app = try? await NSWorkspace.shared.openApplication(at: destination, configuration: configuration) else { return false }
        return !app.isTerminated && !previousPIDs.contains(app.processIdentifier)
            && app.bundleURL?.standardizedFileURL.path == destination.path
    }
}
