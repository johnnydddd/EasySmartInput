import Foundation
import InstallerCore

guard CommandLine.arguments.count == 3 else {
    fputs("Usage: EasySmartInputInstallCLI SOURCE DESTINATION_DIRECTORY\n", stderr)
    exit(64)
}
do {
    let result = try AppInstaller().install(
        source: URL(fileURLWithPath: CommandLine.arguments[1]),
        destinationDirectory: URL(fileURLWithPath: CommandLine.arguments[2]))
    print("已安裝：\(result.destination.path)")
    if let warning = result.cleanupWarning { fputs(warning + "\n", stderr) }
} catch {
    fputs(error.localizedDescription + "\n", stderr)
    exit(1)
}
