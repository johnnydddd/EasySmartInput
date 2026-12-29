import SwiftUI
import AppKit

struct InstallerView: View {
    @ObservedObject var model: InstallerModel
    private let accent = Color(red: 179 / 255, green: 57 / 255, blue: 47 / 255)

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 18) {
                Image(nsImage: NSApplication.shared.applicationIconImage)
                    .resizable().aspectRatio(contentMode: .fit)
                    .frame(width: 72, height: 72)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 6) {
                    Text("安裝 EasySmartInput").font(.system(size: 23, weight: .semibold))
                    Text("注音與英文混合輸入法").foregroundStyle(.secondary)
                    if let metadata = model.metadata {
                        Text("版本 \(metadata.version) · 組建 \(metadata.build)")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                }
                Spacer()
            }.padding(28)
            Divider()
            ScrollView {
                VStack(alignment: .leading, spacing: 20) {
                    GroupBox {
                        HStack(alignment: .top, spacing: 12) {
                            Image(systemName: "folder").font(.title3).foregroundStyle(.secondary)
                            VStack(alignment: .leading, spacing: 6) {
                                Text("安裝位置").font(.headline)
                                Text(model.destinationDirectory.appendingPathComponent("EasySmartInput.app").path)
                                    .font(.system(.caption, design: .monospaced))
                                    .textSelection(.enabled)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                            Spacer(minLength: 0)
                        }.padding(8).frame(maxWidth: .infinity, alignment: .leading)
                    }
                    if model.result != nil {
                        successContent
                    } else {
                        VStack(alignment: .leading, spacing: 10) {
                            Text("安裝程式會自動完成").font(.headline)
                            Label("建立輸入法資料夾並驗證安裝檔", systemImage: "checkmark")
                            Label("更新並重新載入執行中的輸入法", systemImage: "checkmark")
                            Label("首次安裝時開啟鍵盤設定", systemImage: "checkmark")
                        }
                        Text("安裝在目前帳號中，個人詞庫與設定會保留。")
                            .font(.callout).foregroundStyle(.secondary)
                    }
                    HStack(spacing: 18) {
                        if let guide = Bundle.main.url(forResource: "安裝說明", withExtension: "txt") {
                            Link("安裝說明", destination: guide)
                        }
                        if let notices = Bundle.main.url(forResource: "THIRD_PARTY_NOTICES", withExtension: "txt") {
                            Link("第三方授權", destination: notices)
                        }
                    }.font(.callout)
                    if let failure = model.failure {
                        Label {
                            Text(failure).textSelection(.enabled)
                                .fixedSize(horizontal: false, vertical: true)
                        } icon: { Image(systemName: "exclamationmark.triangle.fill") }
                        .foregroundStyle(.red).padding(12)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color.red.opacity(0.06), in: RoundedRectangle(cornerRadius: 8))
                    }
                }.padding(.horizontal, 28).padding(.vertical, 22)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            Divider()
            HStack(spacing: 12) {
                if model.isInstalling {
                    ProgressView().controlSize(.small)
                    Text("正在安裝，請稍候…").font(.callout).foregroundStyle(.secondary)
                } else {
                    Text("僅安裝至目前帳號").font(.caption).foregroundStyle(.secondary)
                }
                Spacer()
                if model.result != nil {
                    Button("開啟鍵盤設定") { model.openKeyboardSettings() }
                    Button("完成") { NSApp.terminate(nil) }
                        .buttonStyle(.borderedProminent).keyboardShortcut(.defaultAction)
                } else {
                    Button("取消") { NSApp.terminate(nil) }
                        .keyboardShortcut(.cancelAction).disabled(model.isInstalling)
                    Button(model.failure == nil ? "安裝" : "重試安裝") { model.install() }
                        .buttonStyle(.borderedProminent).keyboardShortcut(.defaultAction)
                        .disabled(!model.canInstall)
                }
            }.controlSize(.large).padding(20)
        }
        .frame(width: 620, height: 560)
        .background(Color(nsColor: .windowBackgroundColor))
        .tint(accent)
    }

    @ViewBuilder private var successContent: some View {
        VStack(alignment: .leading, spacing: 12) {
            if model.registration?.isAvailable == true {
                Label("安裝完成，輸入來源已登錄", systemImage: "checkmark.circle.fill")
                    .font(.title3.weight(.semibold)).foregroundStyle(.green)
            } else {
                Label("App 檔案已安裝，輸入來源尚待系統載入", systemImage: "exclamationmark.triangle.fill")
                    .font(.headline).foregroundStyle(.orange)
                Text("請先儲存工作，登出 macOS 再登入後重新查看輸入方式。若仍未出現，請保留此版本並回報問題。")
                    .font(.callout).fixedSize(horizontal: false, vertical: true)
            }
            reloadContent
            if model.registration?.isAvailable == true && !model.inputSourceEnabled {
                Text("接著加入輸入來源").font(.headline)
                Text("1. 在鍵盤設定的「文字輸入」按「編輯」，再按「＋」。\n2. 搜尋 EasySmartInput，或在「繁體中文」下尋找並加入。\n3. 從螢幕右上角輸入法選單選擇 EasySmartInput。")
                    .lineSpacing(5).fixedSize(horizontal: false, vertical: true)
            }
            if model.settingsOpenFailed {
                Text("無法自動開啟鍵盤設定，請從「系統設定 → 鍵盤」手動開啟。")
                    .font(.callout).foregroundStyle(.orange)
            }
            if let warning = model.result?.cleanupWarning {
                Text(warning).font(.callout).foregroundStyle(.orange)
                    .textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    @ViewBuilder private var reloadContent: some View {
        switch model.reloadResult {
        case .reloaded:
            Label("已重新載入新版輸入法並恢復原輸入來源", systemImage: "checkmark")
        case .readyOnSelection, .notRunning:
            if model.inputSourceEnabled { Text("下次選用 EasySmartInput 時會載入新版。") }
        case .reloadFailed:
            Label("新版已安裝，macOS 尚未完成重新載入", systemImage: "exclamationmark.triangle.fill")
                .foregroundStyle(.orange)
            Text("請從輸入法選單切換到其他鍵盤，再切回 EasySmartInput。若仍顯示舊版，請儲存工作後登出並重新登入。")
                .font(.callout).fixedSize(horizontal: false, vertical: true)
        case .selectionRestoreFailed:
            Label("請從輸入法選單重新選擇 EasySmartInput", systemImage: "exclamationmark.triangle.fill")
                .foregroundStyle(.orange)
            Text("若無法選用或仍顯示舊版，請儲存工作後登出並重新登入。")
                .font(.callout).fixedSize(horizontal: false, vertical: true)
        case nil:
            EmptyView()
        }
    }
}
