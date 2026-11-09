import SwiftUI
import QuickInputBridge

struct SettingsView: View {
    @ObservedObject var model: SettingsModel
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            TabView {
                punctuation.tabItem { Text("標點符號") }
                snippets.tabItem { Text("快捷片語") }
                englishTerms.tabItem { Text("英文詞庫") }
            }
            if let error = model.error {
                Text(error).font(.caption).foregroundStyle(.red).textSelection(.enabled)
            }
            Text("英文與數字固定半形・片語需明確確認・設定從下一段組字生效")
                .font(.caption).foregroundStyle(.secondary)
        }
        .padding(20).frame(width: 620, height: 540).onAppear { model.reload() }
    }

    private var punctuation: some View {
        VStack(alignment: .leading, spacing: 18) {
            Text("混打時的標點符號").font(.title2.weight(.semibold))
            Picker("標點模式", selection: Binding(get: { model.preferences.punctuationWidth }, set: { model.setPunctuationWidth($0) })) {
                Text("半形 , . [ ]").tag(PunctuationWidth.half)
                Text("中文標點 ，。「」").tag(PunctuationWidth.full)
            }.pickerStyle(.segmented)
            Text("Shift／Option 送出的標點依這個設定輸出。全英文模式始終使用半形。")
                .foregroundStyle(.secondary)
            GroupBox("中文標點對照") {
                VStack(alignment: .leading, spacing: 12) {
                    Text("Option + , / .      →   ， 。")
                    Text("Option + [ / ]      →   「 」")
                    Text("Shift + [ / ]       →   『 』")
                    Text("Shift + , / .       →   〈 〉")
                    Text("Shift + 9 / 0       →   （ ）")
                }.font(.system(.body, design: .monospaced)).frame(maxWidth: .infinity, alignment: .leading).padding(10)
            }
            Text("其他標點使用對應全形字元。注音按鍵、英文識別字內的符號與片語內容維持原文。")
                .font(.callout).foregroundStyle(.secondary)
            Spacer()
        }.padding(20)
    }

    private var snippets: some View {
        VStack(alignment: .leading, spacing: 10) {
            Toggle("啟用快捷片語提示", isOn: Binding(get: { model.preferences.snippetsEnabled }, set: { model.setSnippetsEnabled($0) }))
            Text("完整代號吻合才顯示提示，Tab 插入、Esc 關閉；不會自動展開。")
                .font(.callout).foregroundStyle(.secondary)
            List {
                if model.snippets.isEmpty { Text("尚未加入快捷片語").foregroundStyle(.secondary) }
                ForEach(model.snippets) { snippet in
                    HStack(spacing: 12) {
                        Text(snippet.trigger).font(.system(.body, design: .monospaced)).frame(width: 100, alignment: .leading)
                        Text(snippet.expansion.replacingOccurrences(of: "\n", with: " ↵ "))
                            .lineLimit(1).truncationMode(.middle).foregroundStyle(.secondary)
                        Spacer(minLength: 0)
                        Button("編輯") { model.editSnippet(snippet) }.buttonStyle(.borderless)
                        Button { model.removeSnippet(snippet.trigger) } label: { Image(systemName: "minus.circle") }
                            .buttonStyle(.borderless).accessibilityLabel("刪除片語 " + snippet.trigger)
                    }
                }
            }.frame(height: 130)
            HStack {
                TextField("代號，例如 apiurl", text: $model.snippetTrigger)
                    .textFieldStyle(.roundedBorder).disabled(model.editingTrigger != nil)
                if model.editingTrigger != nil { Button("取消編輯") { model.clearSnippetEditor() } }
                Button(model.editingTrigger == nil ? "新增" : "儲存內容") { model.saveSnippet() }
                    .disabled(model.snippetTrigger.isEmpty || model.snippetExpansion.isEmpty)
            }
            Text("插入內容（可多行）").font(.callout)
            TextEditor(text: $model.snippetExpansion)
                .font(.system(.body, design: .monospaced)).frame(height: 100)
                .border(Color(nsColor: .separatorColor)).accessibilityLabel("片語插入內容")
            Text("代號區分大小寫，限 1–64 個字元，以英文字母開頭，可含數字、底線與連字號。")
                .font(.caption).foregroundStyle(.secondary)
        }.padding(16)
    }

    private var englishTerms: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("英文辨識詞彙").font(.title2.weight(.semibold))
            Text("加入常用套件或專案名稱，協助中英辨識。英文保留實際輸入的大小寫，不提供補全。")
                .font(.callout).foregroundStyle(.secondary)
            HStack {
                TextField("例如 MyBackend 或 Node.js", text: $model.input)
                    .textFieldStyle(.roundedBorder).onSubmit { model.add() }
                Button("新增") { model.add() }.disabled(model.input.isEmpty)
            }
            List {
                if model.terms.isEmpty { Text("尚未加入個人詞彙").foregroundStyle(.secondary) }
                ForEach(model.terms, id: \.self) { term in
                    HStack {
                        Text(term).font(.system(.body, design: .monospaced))
                        Spacer()
                        Button { model.remove(term) } label: { Image(systemName: "minus.circle") }
                            .buttonStyle(.borderless).accessibilityLabel("刪除 " + term)
                    }.accessibilityElement(children: .contain)
                }
            }
        }.padding(20)
    }
}
