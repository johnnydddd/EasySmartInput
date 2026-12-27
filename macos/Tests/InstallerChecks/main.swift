import Foundation

let payload = CommandLine.arguments.dropFirst().first.map { URL(fileURLWithPath: $0).standardizedFileURL }
let checks = installerChecks(payload: payload)
var failures = 0
for (name, check) in checks {
    do { try check(); print("PASS \(name)") }
    catch { failures += 1; print("FAIL \(name): \(error)") }
}
print("Installer checks: \(checks.count - failures) passed, \(failures) failed")
exit(failures == 0 ? 0 : 1)
