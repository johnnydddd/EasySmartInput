// swift-tools-version: 6.2
import PackageDescription
import Foundation

let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().path
let package = Package(
    name: "EasySmartInput",
    platforms: [.macOS(.v13)],
    products: [.executable(name: "EasySmartInputIME", targets: ["QuickInputIME"]),
               .executable(name: "EasySmartInputInstaller", targets: ["EasySmartInputInstaller"])],
    targets: [
        .systemLibrary(name: "CQuickInput"),
        .target(name: "InstallerCore"),
        .executableTarget(name: "EasySmartInputInstallCLI", dependencies: ["InstallerCore"]),
        .executableTarget(name: "EasySmartInputInstaller", dependencies: ["InstallerCore"],
            linkerSettings: [.linkedFramework("AppKit"), .linkedFramework("SwiftUI")]),
        .executableTarget(name: "InstallerChecks", dependencies: ["InstallerCore"],
            path: "Tests/InstallerChecks"),
        .target(name: "QuickInputBridge", dependencies: ["CQuickInput"],
            linkerSettings: [.unsafeFlags(["-L", root + "/target/release"]),
                             .linkedLibrary("System"), .linkedLibrary("c"), .linkedLibrary("m")]),
        .executableTarget(name: "QuickInputIME", dependencies: ["QuickInputBridge"],
            linkerSettings: [.linkedFramework("InputMethodKit"), .linkedFramework("AppKit"), .linkedFramework("Carbon")]),
        .executableTarget(name: "QuickInputChecks", dependencies: ["QuickInputBridge", "CQuickInput"],
            path: "Tests/QuickInputChecks")
    ],
    swiftLanguageModes: [.v5]
)
