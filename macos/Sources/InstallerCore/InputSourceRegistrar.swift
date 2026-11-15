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

    private static func installedSourceIDs() -> [String] {
        let filter = [kTISPropertyBundleID as String: InputMethodIdentity.bundleIdentifier] as CFDictionary
        guard let snapshot = TISCreateInputSourceList(filter, true) else { return [] }
        let sources = snapshot.takeRetainedValue() as! [TISInputSource]
        return sources.compactMap { source in
            guard let pointer = TISGetInputSourceProperty(source, kTISPropertyInputSourceID) else { return nil }
            return Unmanaged<CFString>.fromOpaque(pointer).takeUnretainedValue() as String
        }
    }
}
