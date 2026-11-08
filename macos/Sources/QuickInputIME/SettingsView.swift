import SwiftUI
import QuickInputBridge

@MainActor
final class SettingsModel: ObservableObject {
    @Published var terms: [String] = []
    @Published var input = ""
    @Published var error: String?
    private let engine: EngineSession
    init(engine: EngineSession) { self.engine = engine; reload() }
    func reload() {
        do {
            let response = try engine.handle(.listEnglishTerms)
            terms = response.englishTerms ?? []
            error = response.error
        } catch { self.error = error.localizedDescription }
    }
    func add() {
        do {
            let response = try engine.handle(.addEnglishTerm(input))
            if let error = response.error { self.error = error; return }
            input = ""
            reload()
        } catch { self.error = error.localizedDescription }
    }
    func remove(_ term: String) {
        do {
            let response = try engine.handle(.removeEnglishTerm(term))
            if let error = response.error { self.error = error; return }
            reload()
        } catch { self.error = error.localizedDescription }
    }
}

struct SettingsView: View {
    @ObservedObject var model: SettingsModel
    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("英文辨識詞彙").font(.title2.weight(.semibold))
            Text("加入常用套件或專案名稱，協助中英辨識。英文會保留你輸入的大小寫。")
                .font(.callout).foregroundStyle(.secondary)
            HStack {
                TextField("例如 MyBackend 或 Node.js", text: $model.input)
                    .textFieldStyle(.roundedBorder).onSubmit { model.add() }
                Button("新增") { model.add() }.disabled(model.input.isEmpty)
            }
            List {
                if model.terms.isEmpty {
                    Text("尚未加入個人詞彙").foregroundStyle(.secondary)
                }
                ForEach(model.terms, id: \.self) { term in
                    HStack {
                        Text(term).font(.system(.body, design: .monospaced))
                        Spacer()
                        Button { model.remove(term) } label: { Image(systemName: "minus.circle") }
                            .buttonStyle(.borderless).accessibilityLabel("刪除 " + term)
                    }
                    .accessibilityElement(children: .contain)
                }
            }.frame(minHeight: 220)
            if let error = model.error { Text(error).font(.caption).foregroundStyle(.red).textSelection(.enabled) }
            Text("英文固定半形・不提供補全").font(.caption).foregroundStyle(.secondary)
        }
        .padding(24).frame(width: 470).onAppear { model.reload() }
    }
}
