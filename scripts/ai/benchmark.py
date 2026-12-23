"""Repeatable CKIP masked-language-model benchmark for semantically ambiguous Traditional Chinese."""
import json
import statistics
import subprocess
import sys
import time

CASES = [
    ("我", "寫程式", ["在", "再"], "在"),
    ("我", "試一次", ["在", "再"], "再"),
    ("他", "公司上班", ["在", "再"], "在"),
    ("請", "執行一次 Python", ["在", "再"], "再"),
    ("我", "測試 API", ["在", "再"], "在"),
    ("等測試完成", "部署 API", ["在", "再"], "再"),
    ("程式正", "執行", ["在", "再"], "在"),
    ("失敗後", "試一次", ["在", "再"], "再"),
    ("服務", "伺服器上執行", ["在", "再"], "在"),
    ("明天", "開會", ["在", "再"], "再"),
    ("測試", "完成", ["已", "以"], "已"),
    ("請", "Python 開發", ["已", "以"], "以"),
    ("這是我", "電腦", ["的", "地", "得"], "的"),
    ("他跑", "很快", ["的", "得", "地"], "得"),
    ("仔細", "檢查程式", ["的", "得", "地"], "地"),
    ("服務", "到測試環境", ["部署", "部屬"], "部署"),
    ("主管的", "完成工作", ["部署", "部屬"], "部屬"),
    ("我們", "一個測試", ["做", "作"], "做"),
    ("這個畫面很", "之前的版本", ["像", "向"], "像"),
    ("請", "伺服器提出請求", ["像", "向"], "向"),
    ("我在", "智慧", ["測試", "策試", "策士", "側視", "側室"], "測試"),
    ("我在測試智慧輸入自動選", "功能", ["字", "自", "恣", "眥", "漬", "倳"], "字"),
    ("我在測試智慧", "入", ["輸", "書", "梳", "紓", "舒", "疏"], "輸"),
    ("使用 Python", "發後端 API", ["開", "揩", "楷"], "開"),
    ("將資料儲存至", "庫", ["資料", "資寮", "姿料"], "資料"),
    ("請先", "程式碼再提交", ["撰寫", "轉寫"], "撰寫"),
    ("使用者", "頁面後點選確認", ["開啟", "開起"], "開啟"),
    ("我在測試智慧輸入自動選字功", "", ["能", "薴", "儜", "膿", "嬣", "癑"], "能"),
    ("今天", "完成這項工作", ["必須", "必需"], "必須"),
    ("食物是生活的", "品", ["必須", "必需"], "必需"),

]

# Additional contexts used to check that the calibrated policy generalizes.
VALIDATION_CASES = [
    ("程式", "背景執行", ["在", "再"], "在"),
    ("等我完成", "通知你", ["在", "再"], "再"),
    ("他", "會議室討論需求", ["在", "再"], "在"),
    ("請稍等一下", "試試看", ["在", "再"], "再"),
    ("他寫", "很清楚", ["的", "得", "地"], "得"),
    ("這是使用者", "設定", ["的", "得", "地"], "的"),
    ("程式執行", "相當順暢", ["的", "得", "地"], "得"),
    ("他非常仔細", "閱讀文件", ["的", "得", "地"], "地"),
    ("我們需要", "出正確的決策", ["做", "作"], "做"),
    ("請", "好備份", ["做", "作"], "做"),
    ("他被視為優秀的", "者", ["做", "作"], "作"),
    ("請", "管理員請求權限", ["像", "向"], "向"),
    ("這個圖示很", "一顆星星", ["像", "向"], "像"),
    ("資料庫", "經更新", ["已", "以"], "已"),
    ("請", "最新版本為準", ["已", "以"], "以"),
    ("請確認", "是否正常", ["連線", "聯線"], "連線"),
    ("使用者", "系統", ["登入", "登錄"], "登入"),
    ("請將檔案", "到伺服器", ["上傳", "上船"], "上傳"),
    ("他們", "完成任務", ["必須", "必需"], "必須"),
    ("這些是生活", "品", ["必須", "必需"], "必需"),
    ("將服務", "至正式環境", ["部署", "部屬"], "部署"),
    ("他指派", "處理問題", ["部署", "部屬"], "部屬"),
    ("請", "程式執行結果", ["檢查", "檢察"], "檢查"),
    ("這名", "官負責案件", ["檢查", "檢察"], "檢察"),
    ("我們需要", "這個錯誤", ["修正", "修政"], "修正"),
    ("請先", "程式碼", ["編譯", "編繹"], "編譯"),
    ("請將", "存到資料庫", ["資料", "資寮"], "資料"),
    ("這是最新的", "檔案", ["設定", "設訂"], "設定"),
    ("執行前請先", "版本", ["確認", "確任"], "確認"),
    ("這份文件", "詳細說明", ["包含", "包涵"], "包含"),
    ("請", "伺服器是否有回應", ["測試", "側視"], "測試"),
    ("請使用鍵盤", "文字", ["輸入", "書入"], "輸入"),
    ("這個功能可以", "資料", ["輸出", "書出"], "輸出"),
    ("請給我一個", "的答案", ["正確", "政確"], "正確"),
    ("這個問題需要", "處理", ["立即", "立及"], "立即"),
    ("請", "察程式執行情況", ["觀", "關"], "觀"),
]


def accepts(length, left, right, probability, margin, calibrated):
    """Mirror the Rust confidence gate; manual pins and word locks are engine-side."""
    if not right:
        return len(left) >= 3 and probability >= .90 and margin >= .35
    if len(right) == 1:
        return calibrated and len(left) >= 3 and probability >= .95 and margin >= .70
    threshold = .90 if length == 1 else .85
    return ((probability >= threshold and margin >= .25)
            or (calibrated and length == 1 and left and probability >= .85 and margin >= .55))


def evaluate(process, name, cases):
    timings = []
    baseline = model_correct = previous_correct = correct = changed = incorrect = previous_incorrect = 0
    for index, (left, right, options, expected) in enumerate(cases):
        # Keep the original 30-case ordering comparable; alternate validation options.
        if index % 2 and (name != "original" or index < 20):
            options = list(reversed(options))
        started = time.perf_counter()
        process.stdin.write(json.dumps({"revision": index, "left": left, "right": right, "options": options}, ensure_ascii=False) + "\n")
        process.stdin.flush()
        response = json.loads(process.stdout.readline())
        timings.append((time.perf_counter() - started) * 1000)
        candidate = options[response["choice"]]
        previous = candidate if accepts(len(candidate), left, right, response["probability"], response["margin"], False) else options[0]
        applied = candidate if accepts(len(candidate), left, right, response["probability"], response["margin"], True) else options[0]
        baseline += options[0] == expected
        model_correct += candidate == expected
        previous_correct += previous == expected
        correct += applied == expected
        changed += applied != options[0]
        previous_incorrect += previous != expected and options[0] == expected
        incorrect += applied != expected and options[0] == expected
        print(f"{left}＿{right}: {candidate} p={response['probability']:.3f}, applied={applied}, expected={expected}")
    ordered = sorted(timings)
    print(json.dumps({"dataset": name, "cases": len(cases), "baseline_correct": baseline,
                      "model_correct": model_correct, "previous_policy_correct": previous_correct,
                      "correct_after_threshold": correct, "changed": changed,
                      "previous_incorrect_changes": previous_incorrect, "incorrect_changes": incorrect,
                      "p50_ms": round(statistics.median(timings), 2),
                      "p95_ms": round(ordered[int(len(ordered)*.95)-1], 2)}, ensure_ascii=False))


def run(helper, model):
    process = subprocess.Popen([helper, model], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
    try:
        ready = json.loads(process.stdout.readline())
        assert ready["provider"] == "CandleMetal"
        evaluate(process, "original", CASES)
        evaluate(process, "validation", VALIDATION_CASES)
    finally:
        process.stdin.close()
        process.wait(timeout=10)


if __name__ == "__main__":
    run(sys.argv[1], sys.argv[2])
