import AppKit
import SwiftUI
import EasySmartInputBridge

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
        VStack(alignment: .leading, spacing: 16) {
            Text("關於 EasySmartInput").font(.title2.weight(.semibold))
            VStack(spacing: 10) {
                if let icon {
                    Image(nsImage: icon).resizable().interpolation(.high)
                        .frame(width: 80, height: 80).accessibilityHidden(true)
                }
                Text("EasySmartInput").font(.system(size: 26, weight: .semibold))
                Text("macOS 注音與英文混合輸入法").foregroundStyle(.secondary)
                Link(destination: GitHubUpdateService.repositoryURL) {
                    Label("GitHub 專案", systemImage: "arrow.up.right.square")
                }
            }.frame(maxWidth: .infinity).padding(.vertical, 4)
            GroupBox("版本資訊與更新") {
                VStack(alignment: .leading, spacing: 12) {
                    HStack(alignment: .center) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text("目前版本").font(.caption).foregroundStyle(.secondary)
                            Text("v" + version)
                                .font(.title3.weight(.semibold)).monospacedDigit().textSelection(.enabled)
                            Text("組建編號 " + build)
                                .font(.caption).foregroundStyle(.secondary).monospacedDigit()
                        }
                        Spacer()
                        Button {
                            updates.check(manual: true)
                        } label: {
                            HStack(spacing: 6) {
                                if updates.busy {
                                    ProgressView().controlSize(.small)
                                } else {
                                    Image(systemName: "arrow.clockwise")
                                }
                                Text(updates.busy ? "檢查中…" : "檢查更新")
                            }
                        }
                        .buttonStyle(.borderedProminent)
                        .disabled(updates.busy)
                        .accessibilityLabel("手動檢查更新")
                    }
                    Divider()
                    HStack(alignment: .firstTextBaseline) {
                        Text(updates.status)
                            .font(.callout).foregroundStyle(.secondary)
                        Spacer(minLength: 8)
                        if let update = updates.available {
                            Link("前往 Release 下載", destination: update.releaseURL)
                        }
                    }
                    Toggle("自動檢查更新", isOn: $updates.automaticChecks)
                }
                .padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            Text("讓注音與英文自然接續，搭配標點模式、快捷片語、候選詞置頂與個人化設定，協助日常輸入與開發工作。")
                .foregroundStyle(.secondary)
            Text("個人詞庫、快捷片語與偏好設定儲存在本機，可透過備份功能匯出。")
                .font(.callout).foregroundStyle(.secondary)
        }.padding(24)
    }
}
