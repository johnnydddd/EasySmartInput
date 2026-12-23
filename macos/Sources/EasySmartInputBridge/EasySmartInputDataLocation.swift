import Foundation

public enum EasySmartInputDataLocation {
    public static var profileDirectory: URL {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("EasySmartInput", isDirectory: true)
    }

    /// Only the production input server performs the migration. The old name
    /// remains here solely to support existing installations.
    public static func migrateProfile() throws -> URL {
        try migrate(from: profileDirectory.deletingLastPathComponent().appendingPathComponent("QuickInput", isDirectory: true),
                    to: profileDirectory)
    }

    public static func migratePreview() throws -> URL {
        let base = FileManager.default.temporaryDirectory
        return try migrate(from: base.appendingPathComponent("QuickInputPreview", isDirectory: true),
                           to: base.appendingPathComponent("EasySmartInputPreview", isDirectory: true))
    }

    @discardableResult
    public static func migrate(from legacy: URL, to destination: URL) throws -> URL {
        let files = FileManager.default
        guard !files.fileExists(atPath: destination.path),
              files.fileExists(atPath: legacy.path) else { return destination }
        do {
            try files.moveItem(at: legacy, to: destination)
        } catch {
            // Another input server may have completed the migration first.
            guard files.fileExists(atPath: destination.path),
                  !files.fileExists(atPath: legacy.path) else { throw error }
        }
        return destination
    }
}
