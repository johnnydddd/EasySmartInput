import Foundation
import Carbon

public enum InputMethodIdentity {
    public static let bundleIdentifier = "dev.easysmartinput.inputmethod.EasySmartInput"
    public static let modeIdentifier = bundleIdentifier + ".Mixed"
    public static let connectionName = bundleIdentifier + "_Connection"
}

public struct InputSourceRegistration: Sendable {
    public let status: Int32
    public let inputSourceIDs: [String]
    public var isAvailable: Bool {
        status == noErr && inputSourceIDs.contains(InputMethodIdentity.modeIdentifier)
    }
}

@MainActor
public enum InputSourceRegistrar {
    public static func register(at app: URL, register: ((URL) -> Int32)? = nil,
                                sourceIDs: (() -> [String])? = nil) -> InputSourceRegistration {
        let status = register?(app) ?? TISRegisterInputSource(app as CFURL)
        let ids = sourceIDs?() ?? installedSourceIDs()
        return InputSourceRegistration(status: status, inputSourceIDs: ids)
    }

    public static var isEnabled: Bool {
        !sources(matching: [kTISPropertyInputSourceID as String: InputMethodIdentity.modeIdentifier]).isEmpty
    }

    private static func installedSourceIDs() -> [String] {
        sources(matching: [kTISPropertyBundleID as String: InputMethodIdentity.bundleIdentifier],
                includeDisabled: true).compactMap(identifier)
    }

    static func sources(matching filter: [String: String], includeDisabled: Bool = false) -> [TISInputSource] {
        guard let snapshot = TISCreateInputSourceList(filter as CFDictionary, includeDisabled) else { return [] }
        return snapshot.takeRetainedValue() as! [TISInputSource]
    }

    static func identifier(_ source: TISInputSource) -> String? {
        guard let pointer = TISGetInputSourceProperty(source, kTISPropertyInputSourceID) else { return nil }
        return Unmanaged<CFString>.fromOpaque(pointer).takeUnretainedValue() as String
    }
}
