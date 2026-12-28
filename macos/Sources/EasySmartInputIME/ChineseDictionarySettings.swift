import SwiftUI
import EasySmartInputBridge

struct ChineseDictionarySettings: View {
    @ObservedObject var model: SettingsModel
    @State private var query = ""

    private var matches: [UserPhrase] {
        model.userPhrases.filter { phrase in
            query.isEmpty || phrase.text.contains(query) || phrase.reading.contains(query)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("個人中文詞庫").font(.title2.weight(.semibold))
            Text("新增人名或專有詞彙。各音節以空白或連字號分隔，第一聲省略調號。")
                .foregroundStyle(.secondary)

            TextField("搜尋詞彙或讀音", text: $query).textFieldStyle(.roundedBorder)
            List {
                if matches.isEmpty {
                    Text(query.isEmpty ? "尚無個人中文詞彙" : "找不到符合的詞彙")
                        .foregroundStyle(.secondary)
                }
                ForEach(matches) { phrase in
                    HStack {
                        Text(phrase.text)
                        Text(phrase.reading).foregroundStyle(.secondary)
                        Spacer()
                        Button("編輯") { model.editUserPhrase(phrase) }
                        Button(role: .destructive) { model.removeUserPhrase(phrase) } label: {
                            Image(systemName: "trash")
                        }
                        .accessibilityLabel("刪除 " + phrase.text + " " + phrase.reading)
                    }
                    .buttonStyle(.borderless)
                }
            }
            .frame(height: 185)

            TextField("詞彙，例如酷音", text: $model.userPhraseText)
                .textFieldStyle(.roundedBorder)
            TextField("注音讀音，例如 ㄎㄨˋ ㄧㄣ", text: $model.userPhraseReading)
                .textFieldStyle(.roundedBorder)
            if let validationMessage = model.userPhraseValidation {
                Text(validationMessage).font(.caption).foregroundStyle(.red)
            }
            HStack {
                Button(model.editingUserPhrase == nil ? "新增詞彙" : "儲存變更") { model.saveUserPhrase() }
                    .buttonStyle(.borderedProminent)
                    .disabled(model.userPhraseText.isEmpty || model.userPhraseReading.isEmpty || model.userPhraseValidation != nil)
                if model.editingUserPhrase != nil {
                    Button("取消編輯") { model.clearUserPhraseEditor() }
                }
            }
        }
        .padding(24)
    }
}
