"""Repeatable CPU smoke benchmark for semantically ambiguous Traditional Chinese."""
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
]

def run(helper, model):
    process = subprocess.Popen([helper, model], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
    try:
        ready = json.loads(process.stdout.readline())
        assert ready["provider"] == "CPUExecutionProvider"
        timings, correct, changed, incorrect, baseline = [], 0, 0, 0, 0
        for index, (left, right, options, expected) in enumerate(CASES):
            # Alternate candidate order to exercise both comparison directions.
            if index % 2:
                options = list(reversed(options))
            started = time.perf_counter()
            process.stdin.write(json.dumps({"revision": index, "left": left, "right": right, "options": options}, ensure_ascii=False) + "\n")
            process.stdin.flush()
            response = json.loads(process.stdout.readline())
            timings.append((time.perf_counter() - started) * 1000)
            candidate = options[response["choice"]]
            applied = candidate if response["probability"] >= .85 and response["margin"] >= .25 else options[0]
            baseline += options[0] == expected
            correct += applied == expected
            changed += applied != options[0]
            incorrect += applied != expected and options[0] == expected
            print(f"{left}＿{right}: {candidate} p={response['probability']:.3f}, applied={applied}, expected={expected}")
        ordered = sorted(timings)
        print(json.dumps({"cases": len(CASES), "baseline_correct": baseline, "correct_after_threshold": correct,
                          "changed": changed, "incorrect_changes": incorrect,
                          "p50_ms": round(statistics.median(timings), 2),
                          "p95_ms": round(ordered[int(len(ordered)*.95)-1], 2)}, ensure_ascii=False))
    finally:
        process.stdin.close()
        process.wait(timeout=10)

if __name__ == "__main__":
    run(sys.argv[1], sys.argv[2])
