import SwiftUI
import EasySmartInputBridge

enum SettingsSection: String, CaseIterable, Identifiable {
    case general, candidates, intelligence, punctuation, domains, snippets, englishTerms, backup, about
    var id: String { rawValue }
    var title: String {
        switch self {
        case .general: return "一般與快捷鍵"
        case .candidates: return "候選字"
        case .intelligence: return "智慧選字"
        case .punctuation: return "標點符號"
        case .domains: return "專業詞庫"
        case .snippets: return "快捷片語"
        case .englishTerms: return "英文詞庫"
        case .backup: return "備份與還原"
        case .about: return "關於"
        }
    }
    var symbol: String {
        switch self {
        case .general: return "keyboard"
        case .candidates: return "textformat.size"
        case .intelligence: return "brain"
        case .punctuation: return "character.cursor.ibeam"
        case .domains: return "books.vertical"
        case .snippets: return "text.badge.plus"
        case .englishTerms: return "character.book.closed"
        case .backup: return "externaldrive"
        case .about: return "info.circle"
        }
    }
}

struct SettingsView: View {
    @ObservedObject var model: SettingsModel
    @ObservedObject private var aiModel = LocalAIModelManager.shared
    @State private var selection: SettingsSection?
    @State private var domainSearch = ""
    init(model: SettingsModel, initialSection: SettingsSection = .general) {
        self.model = model
        _selection = State(initialValue: initialSection)
    }
    var body: some View {
        HStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 6) {
                Text("EasySmartInput").font(.headline).padding(.horizontal, 12).padding(.top, 20).padding(.bottom, 14)
                ForEach(SettingsSection.allCases) { section in
                    Button { selection = section } label: {
                        HStack(spacing: 9) {
                            Image(systemName: section.symbol).frame(width: 20)
                            Text(section.title)
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, 10).padding(.vertical, 10)
                        .contentShape(Rectangle())
                        .background(RoundedRectangle(cornerRadius: 7).fill(selection == section ? Color.accentColor.opacity(0.14) : Color.clear))
                    }
                    .buttonStyle(.plain)
                    .foregroundStyle(selection == section ? Color.accentColor : Color.primary)
                    .accessibilityValue(selection == section ? "已選取" : "")
                }
                Spacer()
            }
            .padding(.horizontal, 8).frame(width: 180)
            .background(Color(nsColor: .windowBackgroundColor))
            .accessibilityLabel("設定分頁")
            Divider()
            VStack(alignment: .leading, spacing: 0) {
                ScrollView {
                    Group {
                        switch selection ?? .general {
                        case .general: generalSettings
                        case .candidates: candidateSettings
                        case .intelligence: intelligence
                        case .punctuation: punctuation
                        case .domains: domainSettings
                        case .snippets: snippets
                        case .englishTerms: englishTerms
                        case .backup: backupSettings
                        case .about: AboutView()
                        }
                    }.frame(maxWidth: .infinity, alignment: .leading)
                }
                Divider()
                VStack(alignment: .leading, spacing: 5) {
                    if let error = model.error {
                        Text(error).foregroundStyle(.red).textSelection(.enabled)
                    }
                    if let notice = model.notice {
                        Text(notice).foregroundStyle(.secondary).textSelection(.enabled)
                    }
                    Text("英文與數字固定半形・快捷片語需確認插入")
                        .foregroundStyle(.secondary)
                }.font(.caption).padding(14)
            }
        }
        .frame(minWidth: 760, minHeight: 580)
        .onAppear { model.reload() }
    }

    func preferenceBinding<Value>(_ key: WritableKeyPath<InputPreferences, Value>) -> Binding<Value> {
        Binding(get: { model.preferences[keyPath: key] },
                set: { value in model.editPreferences { $0[keyPath: key] = value } })
    }

    private var intelligence: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("AI 智慧選字").font(.title2.weight(.semibold))
            Toggle("啟用 AI 智慧選字", isOn: Binding(
                get: { model.preferences.aiCandidateRankingEnabled },
                set: { model.setAIEnabled($0) }))
                .disabled(!LocalAIWorker.shared.hasRuntime)
            Text("依輸入句子的前後文判斷同音字詞，例如「在」與「再」。手動選字優先。")
                .foregroundStyle(.secondary)
            Toggle("顯示 AI 提示視窗", isOn: preferenceBinding(\.showAiHint))
            Text("關閉提示後，智慧選字仍可在背景運作。")
                .font(.caption).foregroundStyle(.secondary)
            GroupBox("本機模型") {
                VStack(alignment: .leading, spacing: 10) {
                    LabeledContent("模型", value: "CKIP BERT（繁體中文）")
                    LabeledContent("推論框架", value: "Core ML · FP16")
                    LabeledContent("允許的運算裝置", value: "CPU 與 Neural Engine")
                    LabeledContent("下載大小", value: "約 189 MB")
                    switch aiModel.status {
                    case .notInstalled:
                        LabeledContent("狀態", value: "尚未下載")
                        if model.preferences.aiCandidateRankingEnabled {
                            Button("下載模型") { aiModel.download() }
                        }
                    case .downloading(let fraction):
                        LabeledContent("狀態", value: "模型下載中… \(Int(fraction * 100))%")
                        ProgressView(value: fraction)
                        Button("取消下載") { model.setAIEnabled(false) }
                    case .verifying:
                        LabeledContent("狀態", value: "正在驗證與安裝模型…")
                        ProgressView().controlSize(.small)
                        Button("取消安裝") { model.setAIEnabled(false) }
                    case .installed:
                        TimelineView(.periodic(from: .now, by: 1)) { _ in
                            let state = !model.preferences.aiCandidateRankingEnabled ? "已安裝・已停用"
                                : LocalAIWorker.shared.startupFailed ? "Core ML 啟動失敗"
                                : LocalAIWorker.shared.isReady ? "已就緒・Core ML"
                                : "正在載入・Core ML"
                            LabeledContent("狀態", value: state)
                        }
                        Button("移除模型", role: .destructive) { model.removeAIModel() }
                    case .failed(let message):
                        LabeledContent("狀態", value: "模型下載失敗")
                        Text(message).font(.caption).foregroundStyle(.red)
                        if model.preferences.aiCandidateRankingEnabled {
                            Button("重新下載") { aiModel.download() }
                        }
                        Button("移除模型", role: .destructive) { model.removeAIModel() }
                    }
                }.frame(maxWidth: .infinity, alignment: .leading).padding(10)
            }
            Text("首次啟用時下載模型，完成後使用 Core ML 於本機離線執行。移除模型後再次啟用將重新下載。")
                .font(.callout).foregroundStyle(.secondary)
        }.padding(24)
            .onAppear {
                aiModel.refreshStatus()
                if model.preferences.aiCandidateRankingEnabled, aiModel.status == .notInstalled,
                   LocalAIWorker.shared.hasRuntime { aiModel.download() }
            }
    }

    private var punctuation: some View {
        VStack(alignment: .leading, spacing: 18) {
            Text("混打時的標點符號").font(.title2.weight(.semibold))
            Picker("標點模式", selection: preferenceBinding(\.punctuationWidth)) {
                Text("半形 , . [ ]").tag(PunctuationWidth.half)
                Text("全形 ，。「」").tag(PunctuationWidth.full)
                Text("智慧").tag(PunctuationWidth.smart)
            }.pickerStyle(.segmented)
            Text("Shift／Option 送出的標點依這個設定輸出。全英文模式始終使用半形。")
                .foregroundStyle(.secondary)
            if model.preferences.punctuationWidth == .smart {
                Text("中文後用全形，英文與數字後用半形。例如「你好！」和「Hello!」。")
            }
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
        }.padding(24)
    }

    private static let domainPacks: [(name: String, examples: String, count: Int)] = [
        ("軟體開發", "部署、快取、執行緒", 120993),
        ("金融投資", "股利、殖利率、本益比", 7162),
        ("醫療", "病歷、心率、胰島素", 35015),
        ("法律與行政", "權利、契約、損害賠償", 3941),
        ("會計", "折舊、應收帳款", 3876),
        ("企業管理與行銷", "市場區隔、品牌權益", 13466),
        ("電子工程", "半導體、積體電路", 101281),
        ("電機工程", "變壓器、電動機", 170199),
        ("通訊工程", "頻寬、調變", 9989),
        ("機械與航太", "齒輪、渦輪機", 127675),
        ("土木工程", "混凝土、橋梁", 26596),
        ("數學", "矩陣、微分", 15807),
        ("統計學", "標準差、信賴區間", 11054),
        ("物理學", "量子力學、光子", 19462),
        ("化學", "催化劑、化學反應", 24657),
        ("生命科學與生態", "細胞、生態系", 12182),
        ("藥學", "藥物動力學、生體可用率", 4748),
        ("心理學", "認知失調、古典制約", 11520),
        ("教育學", "課程設計、形成性評量", 3216),
        ("新聞傳播", "議題設定、媒體識讀", 13855),
    ]

    private func domainBinding(_ index: Int) -> Binding<Bool> {
        switch index {
        case 0: return preferenceBinding(\.softwareTerms)
        case 1: return preferenceBinding(\.financeTerms)
        case 2: return preferenceBinding(\.medicalTerms)
        case 3: return preferenceBinding(\.legalTerms)
        default:
            let bit = UInt16(1) << (index - 4)
            return Binding(get: { model.preferences.additionalDomains & bit != 0 }, set: { enabled in
                model.editPreferences { prefs in
                    if enabled { prefs.additionalDomains |= bit }
                    else { prefs.additionalDomains &= ~bit }
                }
            })
        }
    }

    private var domainSettings: some View {
        let indices = Self.domainPacks.indices.filter { index in
            let pack = Self.domainPacks[index]
            return domainSearch.isEmpty || pack.name.contains(domainSearch) || pack.examples.contains(domainSearch)
        }
        let enabled = Self.domainPacks.indices.filter { domainBinding($0).wrappedValue }.count
        return VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text("專業詞庫").font(.title2.weight(.semibold))
                Spacer()
                Text("已啟用 \(enabled) / \(Self.domainPacks.count) 套").foregroundStyle(.secondary)
            }
            Text("可同時啟用多套詞庫，從下次組字生效。個人置頂與選字紀錄優先。")
                .foregroundStyle(.secondary)
            TextField("搜尋領域或範例詞", text: $domainSearch).textFieldStyle(.roundedBorder)
            if indices.isEmpty { Text("找不到符合的詞庫").foregroundStyle(.secondary) }
            ForEach(indices, id: \.self) { index in
                let pack = Self.domainPacks[index]
                Toggle(isOn: domainBinding(index)) {
                    VStack(alignment: .leading, spacing: 4) {
                        HStack {
                            Text(pack.name).font(.headline)
                            Text("\(pack.count.formatted()) 詞").font(.caption).foregroundStyle(.secondary)
                        }
                        Text(pack.examples).foregroundStyle(.secondary)
                    }
                }.toggleStyle(.switch)
                Divider()
            }
        }.padding(24)
    }

    private var snippets: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("快捷片語").font(.title2.weight(.semibold))
            Toggle("啟用快捷片語提示", isOn: preferenceBinding(\.snippetsEnabled))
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
            }.frame(height: 160)
            HStack {
                TextField("代號，例如 apiurl", text: $model.snippetTrigger)
                    .textFieldStyle(.roundedBorder).disabled(model.editingTrigger != nil)
                if model.editingTrigger != nil { Button("取消編輯") { model.clearSnippetEditor() } }
                Button(model.editingTrigger == nil ? "新增" : "儲存內容") { model.saveSnippet() }
                    .disabled(model.snippetTrigger.isEmpty || model.snippetExpansion.isEmpty)
            }
            Text("插入內容（可多行）").font(.callout)
            TextEditor(text: $model.snippetExpansion)
                .font(.system(.body, design: .monospaced)).frame(height: 140)
                .border(Color(nsColor: .separatorColor)).accessibilityLabel("片語插入內容")
            Text("代號區分大小寫，限 1–64 個字元，以英文字母開頭，可含數字、底線與連字號。")
                .font(.caption).foregroundStyle(.secondary)
        }.padding(24)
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
            }.frame(height: 300)
        }.padding(24)
    }
}
