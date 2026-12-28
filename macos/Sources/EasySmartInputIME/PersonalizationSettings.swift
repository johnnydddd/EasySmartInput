import AppKit
import SwiftUI
import UniformTypeIdentifiers
import EasySmartInputBridge

extension SettingsView {
    var generalSettings: some View {
        VStack(alignment: .leading, spacing: 20) {
            Text("一般與快捷鍵").font(.title2.weight(.semibold))
            GroupBox("應用程式模式記憶") {
                VStack(alignment: .leading, spacing: 8) {
                    Toggle("依應用程式自動記憶中英文模式", isOn: preferenceBinding(\.rememberModePerApp))
                    Text("切換應用程式時恢復上次使用的中英混打或全英文模式。")
                        .font(.caption).foregroundStyle(.secondary)
                }.frame(maxWidth: .infinity, alignment: .leading).padding(10)
            }
            GroupBox("模式提示") {
                VStack(alignment: .leading, spacing: 12) {
                    Toggle("切換時顯示中英與標點模式", isOn: preferenceBinding(\.showModeHint))
                    Stepper("顯示時間：" + String(format: "%.1f 秒", Double(model.preferences.modeHintDurationMs) / 1000),
                        value: preferenceBinding(\.modeHintDurationMs), in: 500...3000, step: 100)
                        .disabled(!model.preferences.showModeHint)
                    Text("提示短暫出現在目前螢幕下方，不會搶走輸入焦點。")
                        .font(.caption).foregroundStyle(.secondary)
                }.frame(maxWidth: .infinity, alignment: .leading).padding(10)
            }
            GroupBox("自訂快捷鍵") {
                VStack(alignment: .leading, spacing: 14) {
                    ForEach(ShortcutAction.allCases) { action in
                        HStack(spacing: 10) {
                            Text(action.title).frame(maxWidth: .infinity, alignment: .leading)
                            ShortcutRecorder(binding: model.preferences.shortcuts.binding(for: action),
                                onChange: { model.setShortcut($0, for: action) }, onError: { model.error = $0 })
                                .frame(width: 190, height: 28)
                            Button("清除") { model.setShortcut(nil, for: action) }
                                .disabled(model.preferences.shortcuts.binding(for: action) == nil)
                        }
                    }
                    Divider()
                    Text("使用 ⌃⌥ 或 ⌘⌥ 搭配英數／符號鍵，可再加 Shift。錄製時按 Esc 取消。")
                        .font(.caption).foregroundStyle(.secondary)
                    Text("只在 EasySmartInput 啟用時生效；系統或 App 保留的組合可能先被攔截。原本的中／英鍵仍可使用。")
                        .font(.caption).foregroundStyle(.secondary)
                }.padding(10)
            }
        }.padding(24)
    }

    var candidateSettings: some View {
        VStack(alignment: .leading, spacing: 18) {
            Text("候選字").font(.title2.weight(.semibold))
            Toggle("Emoji 快選", isOn: preferenceBinding(\.emojiEnabled))
            Text("輸入「開心」「謝謝」「生日」等詞後按 ↓，選取表情符號即可替換句尾關鍵詞並送出整句。")
                .font(.callout).foregroundStyle(.secondary)
            GroupBox("外觀與分頁") {
                VStack(alignment: .leading, spacing: 14) {
                    Stepper("字體大小：\(model.preferences.candidateFontSize) pt", value: preferenceBinding(\.candidateFontSize), in: 12...32)
                    Stepper("每頁數量：\(model.preferences.candidatePageSize) 個", value: preferenceBinding(\.candidatePageSize), in: 3...12)
                    Picker("排列方式", selection: preferenceBinding(\.candidateOrientation)) {
                        Text("垂直").tag(CandidateOrientation.vertical)
                        Text("水平").tag(CandidateOrientation.horizontal)
                    }.pickerStyle(.segmented)
                    Text("Page Up／Page Down 或面板按鈕換頁；水平排列也可使用左右鍵選字。")
                        .font(.caption).foregroundStyle(.secondary)
                }.padding(10)
            }
            GroupBox("外觀預覽") {
                Group {
                    if model.preferences.candidateOrientation == .vertical {
                        VStack(alignment: .leading, spacing: 8) { Text("測試"); Text("候選"); Text("文字") }
                    } else {
                        HStack(spacing: 24) { Text("測試"); Text("候選"); Text("文字") }
                    }
                }.font(.system(size: CGFloat(model.preferences.candidateFontSize)))
                    .frame(maxWidth: .infinity, alignment: .leading).padding(12)
            }
            Text("已置頂的詞").font(.headline)
            Text("在候選字右側按星號即可置頂；置頂依讀音儲存，不會插入文字。")
                .font(.caption).foregroundStyle(.secondary)
            List {
                if model.pinnedCandidates.isEmpty { Text("尚未置頂候選詞").foregroundStyle(.secondary) }
                ForEach(model.pinnedCandidates) { pin in
                    HStack {
                        Image(systemName: "star.fill").foregroundStyle(.orange)
                        Text(pin.text)
                        Text(pin.readingDisplay).foregroundStyle(.secondary)
                        Spacer()
                        Button("取消置頂") { model.removePin(pin) }.buttonStyle(.borderless)
                    }
                }
            }.frame(height: 150)
        }.padding(24)
    }

    var backupSettings: some View {
        VStack(alignment: .leading, spacing: 20) {
            Text("備份與還原").font(.title2.weight(.semibold))
            Text("把個人詞庫、快捷片語與設定存成檔案，方便備份或搬到另一台 Mac。")
                .foregroundStyle(.secondary)
            GroupBox("目前資料") {
                VStack(alignment: .leading, spacing: 12) {
                    Text("個人中文詞彙：\(model.userPhrases.count) 個")
                    Text("個人英文詞彙：\(model.terms.count) 個")
                    Text("快捷片語：\(model.snippets.count) 個")
                    Text("置頂候選詞：\(model.pinnedCandidates.count) 個")
                    Text("備份也包含選字頻率、快捷鍵、模式提示、候選字外觀與標點偏好。")
                        .font(.caption).foregroundStyle(.secondary)
                }.frame(maxWidth: .infinity, alignment: .leading).padding(10)
            }
            HStack(spacing: 12) {
                Button("匯出備份…", action: exportBackup).buttonStyle(.borderedProminent)
                Button("匯入並還原…", action: importBackup)
            }
            Text("備份格式為 JSON，上限 16 MiB。匯入會取代目前的個人資料與設定，確認前不會變更資料；建議先匯出現有備份。")
                .font(.callout).foregroundStyle(.secondary)
            Text("不包含內建字典、尚未確認的組字或逐鍵輸入紀錄。")
                .font(.caption).foregroundStyle(.secondary)
        }.padding(24)
    }

    private func exportBackup() {
        let panel = NSSavePanel()
        panel.title = "匯出 EasySmartInput 備份"
        panel.allowedContentTypes = [.json]
        panel.canCreateDirectories = true
        let formatter = DateFormatter(); formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.dateFormat = "yyyy-MM-dd-HHmmss"
        panel.nameFieldStringValue = "EasySmartInput-" + formatter.string(from: Date()) + ".json"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let access = url.startAccessingSecurityScopedResource()
        defer { if access { url.stopAccessingSecurityScopedResource() } }
        model.exportBackup(to: url)
    }
    private func importBackup() {
        let panel = NSOpenPanel()
        panel.title = "選擇 EasySmartInput 備份"
        panel.allowedContentTypes = [.json]
        panel.canChooseFiles = true; panel.canChooseDirectories = false; panel.allowsMultipleSelection = false
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let access = url.startAccessingSecurityScopedResource()
        defer { if access { url.stopAccessingSecurityScopedResource() } }
        do {
            let document = try BackupDocument.read(from: url)
            let alert = NSAlert()
            alert.alertStyle = .warning
            alert.messageText = "還原這份備份？"
            alert.informativeText = "包含 \(document.userPhrases.count) 個中文詞彙、\(document.englishTerms.count) 個英文詞彙、\(document.snippets.count) 個快捷片語、\(document.pinnedCandidates.count) 個置頂詞。\n\n這會取代目前的個人詞庫、快捷片語、置頂詞、選字頻率與偏好設定。"
            alert.addButton(withTitle: "匯入並取代")
            alert.addButton(withTitle: "取消")
            guard alert.runModal() == .alertFirstButtonReturn else { return }
            model.importBackup(from: url)
        } catch { model.error = error.localizedDescription }
    }
}
