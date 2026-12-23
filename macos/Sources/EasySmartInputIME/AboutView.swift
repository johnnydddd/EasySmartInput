import AppKit
import SwiftUI

struct AboutView: View {
    @ObservedObject private var updates = UpdateManager.shared
    private let bundle: Bundle
    init(bundle: Bundle = .main) { self.bundle = bundle }

    private var version: String {
        bundle.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "未提供"
    }
    private var build: String {
        bundle.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "未提供"
    }
    private var icon: NSImage? {
        guard let name = bundle.object(forInfoDictionaryKey: "CFBundleIconFile") as? String,
              let resources = bundle.resourceURL else { return nil }
        let filename = name.hasSuffix(".icns") ? name : name + ".icns"
        return NSImage(contentsOf: resources.appendingPathComponent(filename))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 24) {
            Text("關於 EasySmartInput").font(.title2.weight(.semibold))
            VStack(spacing: 10) {
                if let icon {
                    Image(nsImage: icon).resizable().interpolation(.high)
                        .frame(width: 108, height: 108).accessibilityHidden(true)
                }
                Text("EasySmartInput").font(.system(size: 26, weight: .semibold))
                Text("macOS 注音與英文混合輸入法").foregroundStyle(.secondary)
            }.frame(maxWidth: .infinity).padding(.vertical, 12)
            GroupBox("版本資訊") {
                VStack(spacing: 12) {
                    HStack {
                        Text("版本").foregroundStyle(.secondary)
                        Spacer()
                        Text(version).monospacedDigit().textSelection(.enabled)
                    }
                    HStack {
                        Text("組建編號").foregroundStyle(.secondary)
                        Spacer()
                        Text(build).monospacedDigit().textSelection(.enabled)
                    }
                }.padding(12)
            }
            GroupBox("軟體更新") {
                VStack(alignment: .leading, spacing: 12) {
                    Toggle("自動檢查更新", isOn: $updates.automaticChecks)
                    Text(updates.status).font(.callout).foregroundStyle(.secondary)
                    if updates.busy { ProgressView().controlSize(.small) }
                    HStack {
                        Button("檢查更新") { updates.check(manual: true) }
                            .disabled(updates.busy)
                        if let update = updates.available {
                            Link("前往 Release 下載", destination: update.releaseURL)
                        }
                    }
                }.padding(12)
                  .frame(maxWidth: .infinity, alignment: .leading)
            }
            Text("讓注音與英文自然接續，搭配標點模式、快捷片語、候選詞置頂與個人化設定，協助日常輸入與開發工作。")
                .foregroundStyle(.secondary)
            Text("個人詞庫、快捷片語與偏好設定儲存在本機，可透過備份功能匯出。")
                .font(.callout).foregroundStyle(.secondary)
        }.padding(24)
    }
}
