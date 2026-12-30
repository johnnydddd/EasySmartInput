"""Native ONNX helper smoke test and shared CKIP ranking benchmark."""
from pathlib import Path
import json
import math
import statistics
import subprocess
import sys
import time
from contextlib import contextmanager

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts" / "ai"))
from benchmark import CASES, VALIDATION_CASES, accepts

@contextmanager
def running(command):
    child = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                             text=True, encoding="utf-8")
    try:
        yield child
    finally:
        if not child.stdin.closed:
            child.stdin.close()
        try:
            child.wait(timeout=10)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait()
        child.stdout.close()


worker, model = (Path(value).resolve() for value in sys.argv[1:3])
options = sys.argv[3:]
assert subprocess.run([worker, model / "missing"], capture_output=True, timeout=20).returncode != 0
start = time.perf_counter()
with running([worker, model, *options]) as child:
    provider = json.loads(child.stdout.readline())
    assert provider["type"] == "ready" and provider["provider"] in {"CPU", "DirectML"}, provider
    print(f"{provider['provider']} startup: {(time.perf_counter() - start) * 1000:.1f} ms")

    def request(**value):
        sent = time.perf_counter()
        child.stdin.write(json.dumps(value, ensure_ascii=False) + "\n")
        child.stdin.flush()
        return json.loads(child.stdout.readline()), (time.perf_counter() - sent) * 1000

    result, _ = request(task="rank", revision=123, left="目前仍", right="確認狀態", options=["衛", "未"])
    assert result["type"] == "apply_ai_ranking" and result["choice"] == 1 and result["revision"] == 123, result
    result, _ = request(task="punctuate", revision=125, text="我今天很忙晚點再回你")
    assert result["punctuated"].rstrip("。？！").replace("，", "").replace("、", "") == "我今天很忙晚點再回你" and result["revision"] == 125, result
    assert result["punctuated"][-1] in "。？！", result
    rejected, _ = request(task="punctuate", revision=126, text="案")
    assert rejected["type"] == "unavailable", rejected

    measured = []
    accuracy = applied_correct = baseline = unavailable = 0
    for index, (left, right, candidates, expected) in enumerate([*CASES, *VALIDATION_CASES]):
        response, milliseconds = request(task="rank", revision=index, left=left, right=right, options=candidates)
        if response["type"] == "unavailable":
            unavailable += 1
            baseline += candidates[0] == expected
            applied_correct += candidates[0] == expected
            measured.append(milliseconds)
            continue
        assert response["type"] == "apply_ai_ranking" and response["revision"] == index, response
        confidence = response["probability"]
        assert math.isfinite(confidence) and 0 <= confidence <= 1, response
        predicted = candidates[response["choice"]]
        accuracy += predicted == expected
        baseline += candidates[0] == expected
        applied = accepts(len(predicted), left, right, confidence, response["margin"], calibrated=True)
        applied_correct += (predicted if applied else candidates[0]) == expected
        measured.append(milliseconds)
    print(f"Ranked {accuracy}/{len(measured)}, after engine confidence gates {applied_correct}/{len(measured)}, dictionary {baseline}/{len(measured)}, unavailable {unavailable}")
    print(f"Rank latency p50 {statistics.median(measured):.1f} ms, p95 {sorted(measured)[math.ceil(.95 * len(measured))-1]:.1f} ms")
    child.stdin.close()
    assert child.wait(timeout=10) == 0
