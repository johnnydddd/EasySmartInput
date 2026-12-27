# CKIP BERT 的 Metal 與 Core ML 比較

獨立測試會讀取 EasySmartInput 現有的 CKIP BERT 權重和 Metal helper。產生的 Core ML 模型、Python 環境及結果各自存放在測試目錄，不連入 App。

## 重跑測試

在專案根目錄執行。使用已取得的 CKIP 原始權重和 Metal helper。現行 App 使用 Core ML。

```bash
work=.cache/ai/coreml-comparison
checkpoint="$HOME/Library/Application Support/EasySmartInput/Models/ckip-bert-base-chinese-mlm"
# Metal 對照組可由 cargo build --release --locked --manifest-path crates/easysmartinput-ai/Cargo.toml 建置。
metal=crates/easysmartinput-ai/target/release/EasySmartInputAI

uv venv --python 3.11 "$work/venv"
uv pip install --python "$work/venv/bin/python" \
  'coremltools==9.0' 'torch==2.7.0' 'transformers==4.52.4' 'numpy==2.2.6'

"$work/venv/bin/python" scripts/ai/coreml-comparison/convert.py \
  "$checkpoint" "$work/CKIP.mlpackage"

"$work/venv/bin/python" scripts/ai/coreml-comparison/compare.py \
  --checkpoint "$checkpoint" --package "$work/CKIP.mlpackage" --metal "$metal" \
  --rounds 4 --repeats 1 --rate 8 --output artifacts/coreml-comparison/m4-results.json
```

若只要快速核對輸出，可使用 `--rounds 1 --repeats 1 --rate 0`。這會取消固定頻率和能耗取樣。若只要比較指定的 Core ML 硬體配置，可加上 `--units ALL` 或 `--units CPU_AND_NE`。

若要比較現行 App 的 Swift Core ML helper，可先執行 `./scripts/build-app.sh`，再改用下列參數。空的 `--units` 略過 Python Core ML 配置。

```bash
"$work/venv/bin/python" scripts/ai/coreml-comparison/compare.py \
  --checkpoint "$checkpoint" --metal "$metal" --units \
  --native-coreml-runtime dist/EasySmartInput.app/Contents/Resources/LocalAI/EasySmartInputAI \
  --output artifacts/coreml-comparison/native-results.json
```

可另行檢查 Core ML 的運算裝置規劃。裝置規劃是預估，實際硬體活動另以能耗計數器核對。

```bash
"$work/venv/bin/python" scripts/ai/coreml-comparison/compute_plan.py "$work/CKIP.mlpackage"
```

## 測量方式

- 使用專案既有 66 組繁中語境及另外 8 組長語境。四種配置收到相同的候選順序與內容。無推論基準以相同通訊流程回傳第一個候選詞。
- Core ML 轉換沿用原始權重、WordPiece 詞表與遮罩位置的 logits。FP16 模型使用 16、32、64、128 個 token 的輸入尺寸，右側補齊的 token 不參與注意力。
- 所有配置先重播整套案例暖機。計時從送出 JSON 到讀取回覆，包含分詞、推論、排序及程序通訊。報告另外列出各 worker 的就緒時間，兩種 worker 的就緒前暖機流程不同。
- 固定頻率的測試每輪調換執行順序。透過 macOS 的 IOReport 讀取 CPU、GPU、Neural Engine 與 DRAM 的系統級計數器，並扣除同輪無推論基準。這是晶片所選子系統的能耗估計，會受同機背景工作影響。整機功耗、電池續航與 App 內實際打字仍需分開驗證。
- `quality_after_gate` 計算套用現有信心門檻後對照語料答案的正確數。`decision_matches_metal` 計算與實際 Metal helper 的最終選字一致數。這組測試粒度為推論請求，未經過 macOS 文字欄位或輸入法的選字請求排程。

IOReport 介面與支援範圍可參考 [macmon 的技術說明](https://github.com/vladkens/macmon/blob/main/readme.md)。
