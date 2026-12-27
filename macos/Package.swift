// swift-tools-version: 6.2
import PackageDescription
import Foundation

let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().path
let package = Package(
    name: "EasySmartInput",
    platforms: [.macOS(.v13)],
    products: [.executable(name: "EasySmartInputIME", targets: ["EasySmartInputIME"]),
               .executable(name: "EasySmartInputInstaller", targets: ["EasySmartInputInstaller"])],
    targets: [
        .systemLibrary(name: "CEasySmartInput"),
        .target(name: "InstallerCore"),
        .executableTarget(name: "EasySmartInputInstallCLI", dependencies: ["InstallerCore"]),
        .executableTarget(name: "EasySmartInputInstaller", dependencies: ["InstallerCore"],
            linkerSettings: [.linkedFramework("AppKit"), .linkedFramework("SwiftUI")]),
        .executableTarget(name: "InstallerChecks", dependencies: ["InstallerCore"],
            path: "Tests/InstallerChecks"),
        .target(name: "EasySmartInputBridge", dependencies: ["CEasySmartInput"],
            linkerSettings: [.unsafeFlags(["-L", root + "/target/release"]),
                             .linkedLibrary("System"), .linkedLibrary("c"), .linkedLibrary("m")]),
        .executableTarget(name: "EasySmartInputIME", dependencies: ["EasySmartInputBridge"],
            linkerSettings: [.linkedFramework("InputMethodKit"), .linkedFramework("AppKit"), .linkedFramework("Carbon")]),
        .executableTarget(name: "EasySmartInputChecks", dependencies: ["EasySmartInputBridge", "CEasySmartInput"],
            path: "Tests/EasySmartInputChecks"),
        .executableTarget(name: "EasySmartInputCoreML"),
        .testTarget(name: "EasySmartInputTests", dependencies: [
            "EasySmartInputBridge", "EasySmartInputIME", "EasySmartInputCoreML",
            "EasySmartInputChecks", "InstallerChecks"
        ])
    ],
    swiftLanguageModes: [.v6]
)
