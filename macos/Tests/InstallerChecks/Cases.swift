import Foundation
import Darwin
import InstallerCore

struct CheckFailure: Error, CustomStringConvertible {
    let description: String
    init(_ description: String) { self.description = description }
}
func expect(_ condition: @autoclosure () -> Bool, _ message: String) throws {
    if !condition() { throw CheckFailure(message) }
}
func expectError(_ match: (Error) -> Bool, _ body: () throws -> Void) throws {
    do { try body() } catch {
        try expect(match(error), "Unexpected error: \(error)")
        return
    }
    throw CheckFailure("Expected installation to fail")
}
func invalidPayload(_ error: Error) -> Bool {
    if case InstallError.invalidPayload = error { return true }; return false
}
func invalidDestination(_ error: Error) -> Bool {
    if case InstallError.invalidDestination = error { return true }; return false
}
func operationFailed(_ error: Error) -> Bool {
    if case InstallError.operationFailed = error { return true }; return false
}
final class Fixture {
    let root: URL
    let source: URL
    let directory: URL
    var destination: URL { directory.appendingPathComponent("EasySmartInput.app") }
    init() throws {
        root = FileManager.default.temporaryDirectory.appendingPathComponent("EasySmartInput Installer checks \(UUID().uuidString)")
        source = root.appendingPathComponent("安裝來源 空間/EasySmartInput.app")
        directory = root.appendingPathComponent("使用者 空間/Input Methods")
        try FileManager.default.createDirectory(at: source.appendingPathComponent("Contents/MacOS"), withIntermediateDirectories: true)
        let info: [String: Any] = ["CFBundleIdentifier": "dev.easysmartinput.inputmethod.EasySmartInput", "InputMethodConnectionName": "dev.easysmartinput.inputmethod.EasySmartInput_Connection", "InputMethodServerControllerClass": "EasySmartInputController", "ComponentInputModeDict": ["tsInputModeListKey": ["dev.easysmartinput.inputmethod.EasySmartInput.Mixed": ["TISInputSourceID": "dev.easysmartinput.inputmethod.EasySmartInput.Mixed"]], "tsVisibleInputModeOrderedArrayKey": ["dev.easysmartinput.inputmethod.EasySmartInput.Mixed"]], "CFBundleExecutable": "EasySmartInputIME", "CFBundleShortVersionString": "9.8.7", "CFBundleVersion": "99"]
        try PropertyListSerialization.data(fromPropertyList: info, format: .xml, options: 0).write(to: source.appendingPathComponent("Contents/Info.plist"))
        try Data("fixture-new-executable".utf8).write(to: source.appendingPathComponent("Contents/MacOS/EasySmartInputIME"))
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: source.appendingPathComponent("Contents/MacOS/EasySmartInputIME").path)
    }
    deinit { try? FileManager.default.removeItem(at: root) }
    func oldInstall() throws {
        try FileManager.default.createDirectory(at: destination, withIntermediateDirectories: true)
        try Data("old version".utf8).write(to: destination.appendingPathComponent("old-marker"))
    }
    func installer() -> AppInstaller { AppInstaller(verify: { _ in }) }
    func expectOldIntact() throws {
        let value = try String(contentsOf: destination.appendingPathComponent("old-marker"), encoding: .utf8)
        try expect(value == "old version", "Old installation was lost")
    }
    func expectNoStaging() throws {
        let entries = (try? FileManager.default.contentsOfDirectory(atPath: directory.path)) ?? []
        try expect(!entries.contains { $0.hasPrefix(".EasySmartInput-install-") }, "Staging directory leaked")
    }
}

@MainActor
func installerChecks(payload: URL?) -> [(String, @MainActor () throws -> Void)] {
    var checks: [(String, @MainActor () throws -> Void)] = [
        ("old non-discoverable bundle identity is rejected", {
            let f = try Fixture(); try f.oldInstall()
            let path = f.source.appendingPathComponent("Contents/Info.plist")
            var info = try PropertyListSerialization.propertyList(from: Data(contentsOf: path), format: nil) as! [String: Any]
            info["CFBundleIdentifier"] = "dev.easysmartinput.inputmethod"
            try PropertyListSerialization.data(fromPropertyList: info, format: .xml, options: 0).write(to: path)
            try expectError(invalidPayload) { _ = try f.installer().install(source: f.source, destinationDirectory: f.directory) }
            try f.expectOldIntact()
        }),
        ("inconsistent IMK connection is rejected before replacement", {
            let f = try Fixture(); try f.oldInstall()
            let path = f.source.appendingPathComponent("Contents/Info.plist")
            var info = try PropertyListSerialization.propertyList(from: Data(contentsOf: path), format: nil) as! [String: Any]
            info["InputMethodConnectionName"] = "old_connection"
            try PropertyListSerialization.data(fromPropertyList: info, format: .xml, options: 0).write(to: path)
            try expectError(invalidPayload) { _ = try f.installer().install(source: f.source, destinationDirectory: f.directory) }
            try f.expectOldIntact()
        }),
        ("noErr without the expected mode is not registration success", {
            try MainActor.assumeIsolated {
                let report = InputSourceRegistrar.register(at: URL(fileURLWithPath: "/temporary/fixture.app"), register: { _ in 0 }, sourceIDs: { [] })
                try expect(!report.isAvailable, "Empty catalog reported success")
            }
        }),
        ("expected registered mode is recognized", {
            try MainActor.assumeIsolated {
                let report = InputSourceRegistrar.register(at: URL(fileURLWithPath: "/temporary/fixture.app"), register: { _ in 0 }, sourceIDs: { ["dev.easysmartinput.inputmethod.EasySmartInput.Mixed"] })
                try expect(report.isAvailable, "Registered mode was missed")
            }
        }),
        ("parent or wrong input mode does not satisfy registration", {
            try MainActor.assumeIsolated {
                let report = InputSourceRegistrar.register(at: URL(fileURLWithPath: "/temporary/fixture.app"), register: { _ in 0 }, sourceIDs: { ["dev.easysmartinput.inputmethod.EasySmartInput", "dev.easysmartinput.inputmethod.EasySmartInput.Other"] })
                try expect(!report.isAvailable, "Wrong catalog entry reported success")
            }
        }),
        ("registration error is not hidden by a stale catalog entry", {
            try MainActor.assumeIsolated {
                let report = InputSourceRegistrar.register(at: URL(fileURLWithPath: "/temporary/fixture.app"), register: { _ in -50 }, sourceIDs: { ["dev.easysmartinput.inputmethod.EasySmartInput.Mixed"] })
                try expect(!report.isAvailable && report.status == -50, "Registration error was hidden")
            }
        }),
        ("fresh install handles Chinese and spaced paths", {
            let f = try Fixture()
            let result = try f.installer().install(source: f.source, destinationDirectory: f.directory)
            try expect(result.destination.path == f.destination.path, "Wrong destination: got \(result.destination.absoluteString), expected \(f.destination.absoluteString)")
            try expect(result.cleanupWarning == nil, "Fresh install cleanup failed")
            try expect(result.version == "9.8.7", "Wrong payload version")
            let data = try Data(contentsOf: f.destination.appendingPathComponent("Contents/MacOS/EasySmartInputIME"))
            try expect(data == Data("fixture-new-executable".utf8), "Payload copy changed bytes")
            try f.expectNoStaging()
        }),
        ("upgrade replaces old app without retained backup and preserves personal data", {
            let f = try Fixture(); try f.oldInstall()
            let database = f.root.appendingPathComponent("personal.sqlite3")
            try Data("personal data".utf8).write(to: database)
            let result = try f.installer().install(source: f.source, destinationDirectory: f.directory)
            try expect(result.cleanupWarning == nil, "Upgrade cleanup failed")
            let entries = try FileManager.default.contentsOfDirectory(atPath: f.directory.path)
            try expect(entries.sorted() == [".EasySmartInput-install.lock", "EasySmartInput.app"], "Upgrade retained old App files")
            try expect(!FileManager.default.fileExists(atPath: f.destination.appendingPathComponent("old-marker").path), "Old files merged into new App")
            let personal = try String(contentsOf: database, encoding: .utf8)
            try expect(personal == "personal data", "Personal data changed")
            try f.expectNoStaging()
        }),
        ("missing payload preserves old install", {
            let f = try Fixture(); try f.oldInstall()
            try FileManager.default.removeItem(at: f.source)
            try expectError(invalidPayload) { _ = try f.installer().install(source: f.source, destinationDirectory: f.directory) }
            try f.expectOldIntact()
        }),
        ("wrong bundle is rejected before replacing old install", {
            let f = try Fixture(); try f.oldInstall()
            let path = f.source.appendingPathComponent("Contents/Info.plist")
            var info = try PropertyListSerialization.propertyList(from: Data(contentsOf: path), format: nil) as! [String: Any]
            info["CFBundleIdentifier"] = "dev.someone.else"
            try PropertyListSerialization.data(fromPropertyList: info, format: .xml, options: 0).write(to: path)
            try expectError(invalidPayload) { _ = try f.installer().install(source: f.source, destinationDirectory: f.directory) }
            try f.expectOldIntact()
        }),
        ("partial copy failure cleans staging and preserves old install", {
            let f = try Fixture(); try f.oldInstall()
            let installer = AppInstaller(verify: { _ in }, copy: { _, stage in
                try FileManager.default.createDirectory(at: stage, withIntermediateDirectories: true)
                try Data("partial".utf8).write(to: stage.appendingPathComponent("incomplete"))
                throw CheckFailure("Simulated disk copy failure")
            })
            try expectError(operationFailed) { _ = try installer.install(source: f.source, destinationDirectory: f.directory) }
            try f.expectOldIntact(); try f.expectNoStaging()
        }),
        ("staging verification failure preserves old install", {
            let f = try Fixture(); try f.oldInstall()
            let installer = AppInstaller(verify: { url in
                if url.lastPathComponent.hasPrefix(".EasySmartInput-install-") { throw CheckFailure("Invalid staged signature") }
            })
            try expectError(operationFailed) { _ = try installer.install(source: f.source, destinationDirectory: f.directory) }
            try f.expectOldIntact(); try f.expectNoStaging()
        }),
        ("post-replacement verification failure restores old install", {
            let f = try Fixture(); try f.oldInstall()
            let installer = AppInstaller(verify: { url in
                if url.standardizedFileURL == f.destination.standardizedFileURL { throw CheckFailure("Invalid installed signature") }
            })
            try expectError(operationFailed) { _ = try installer.install(source: f.source, destinationDirectory: f.directory) }
            try f.expectOldIntact(); try f.expectNoStaging()
        }),
        ("existing destination symlink never modifies its target", {
            let f = try Fixture()
            let unrelated = f.root.appendingPathComponent("unrelated")
            try FileManager.default.createDirectory(at: unrelated, withIntermediateDirectories: true)
            try Data("leave me".utf8).write(to: unrelated.appendingPathComponent("marker"))
            try FileManager.default.createDirectory(at: f.directory, withIntermediateDirectories: true)
            try FileManager.default.createSymbolicLink(at: f.destination, withDestinationURL: unrelated)
            try expectError(invalidDestination) { _ = try f.installer().install(source: f.source, destinationDirectory: f.directory) }
            let marker = try String(contentsOf: unrelated.appendingPathComponent("marker"), encoding: .utf8)
            try expect(marker == "leave me", "Symlink target changed")
            try expect((try? FileManager.default.destinationOfSymbolicLink(atPath: f.destination.path)) != nil, "Destination symlink replaced")
        }),
        ("installing onto the source is rejected", {
            let f = try Fixture()
            try expectError(invalidDestination) { _ = try f.installer().install(source: f.source, destinationDirectory: f.source.deletingLastPathComponent()) }
            try expect(FileManager.default.fileExists(atPath: f.source.appendingPathComponent("Contents/Info.plist").path), "Source was changed")
        }),
        ("destination inside payload is rejected without recursive copy", {
            let f = try Fixture()
            let nested = f.source.appendingPathComponent("nested/Input Methods")
            try expectError(invalidDestination) { _ = try f.installer().install(source: f.source, destinationDirectory: nested) }
            try expect(!FileManager.default.fileExists(atPath: nested.path), "Nested destination was created")
        }),
        ("concurrent installation is rejected before replacing files", {
            let f = try Fixture(); try f.oldInstall()
            let started = DispatchSemaphore(value: 0)
            let resume = DispatchSemaphore(value: 0)
            let finished = DispatchSemaphore(value: 0)
            final class Outcome: @unchecked Sendable { var error: Error? }
            let outcome = Outcome()
            DispatchQueue.global().async { [source = f.source, directory = f.directory] in
                defer { finished.signal() }
                let first = AppInstaller(verify: { _ in }, copy: { source, stage in
                    started.signal()
                    guard resume.wait(timeout: .now() + 5) == .success else { throw CheckFailure("Test coordination timed out") }
                    try AppInstaller.copyApplication(from: source, to: stage)
                })
                do { _ = try first.install(source: source, destinationDirectory: directory) } catch { outcome.error = error }
            }
            guard started.wait(timeout: .now() + 5) == .success else { throw CheckFailure("First installer did not stage payload") }
            defer { resume.signal(); _ = finished.wait(timeout: .now() + 5) }
            try expectError({ if case InstallError.alreadyInstalling = $0 { return true }; return false }) {
                _ = try f.installer().install(source: f.source, destinationDirectory: f.directory)
            }
            try f.expectOldIntact()
        })
    ]

    if let payload {
        checks.append(("real signed payload installs and verifies in a temporary folder", {
            let f = try Fixture()
            let result = try AppInstaller().install(source: payload, destinationDirectory: f.directory)
            try AppInstaller.verifySignature(result.destination)
            let original = try Data(contentsOf: payload.appendingPathComponent("Contents/MacOS/EasySmartInputIME"))
            let installed = try Data(contentsOf: result.destination.appendingPathComponent("Contents/MacOS/EasySmartInputIME"))
            try expect(original == installed, "Installed binary differs from signed payload")
        }))
        checks.append(("tampered signed payload is rejected before replacing old install", {
            let f = try Fixture(); try f.oldInstall()
            try FileManager.default.removeItem(at: f.source)
            try AppInstaller.copyApplication(from: payload, to: f.source)
            try Data("tampered dictionary".utf8).write(to: f.source.appendingPathComponent("Contents/Resources/english-terms.txt"))
            try expectError(invalidPayload) { _ = try AppInstaller().install(source: f.source, destinationDirectory: f.directory) }
            try f.expectOldIntact()
        }))
    }

    return checks
}
