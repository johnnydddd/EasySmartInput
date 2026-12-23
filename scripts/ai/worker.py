"""Private line-delimited CPU inference worker. No request logging or network."""
import json
import math
import os
import sys

os.environ["EDGEJEV_PROVIDER"] = "cpu"
os.environ["HF_HUB_OFFLINE"] = "1"
os.environ["TRANSFORMERS_OFFLINE"] = "1"

import onnxruntime as ort
from edgejev import Agent

# EdgeJev accepts intra-op threads but leaves the remaining ORT options at
# their defaults. Configure them before constructing its sole ONNX session.
original_options = ort.SessionOptions

def cpu_options():
    options = original_options()
    options.inter_op_num_threads = 1
    options.execution_mode = ort.ExecutionMode.ORT_SEQUENTIAL
    options.add_session_config_entry("session.intra_op.allow_spinning", "0")
    options.add_session_config_entry("session.inter_op.allow_spinning", "0")
    return options

ort.SessionOptions = cpu_options

def send(value):
    print(json.dumps(value, ensure_ascii=False, allow_nan=False), flush=True)

def choose(agent, request):
    left, right, options = request["left"], request["right"], request["options"]
    if not isinstance(left, str) or not isinstance(right, str) or len(left) > 48 or len(right) > 48:
        raise ValueError("Invalid context")
    if not 2 <= len(options) <= 6 or any(not isinstance(o, str) or not 1 <= len(o) <= 4 for o in options):
        raise ValueError("Invalid options")
    meanings = {
        "在": "表示目前的動作、處所或時間",
        "再": "表示下一次、重複、接著",
        "已": "事情已經完成或發生",
        "以": "使用某種手段、依據或目的",
        "做": "執行、從事或製作某件事",
        "作": "創作、作為或形成",
        "的": "修飾名詞或表明所屬",
        "得": "描述動作完成的程度或結果",
        "地": "修飾後面動作的方式",
        "部署": "安排軟體、系統或資源到執行環境",
        "部屬": "受上級管轄的人員"
    }
    criteria = {option: meanings.get(option, option) for option in options}
    result = agent.system_one(
        left + "＿" + right,
        {"word": {"type": "choice", "instructions": "依台灣繁體中文上下文，選擇最符合語意且常用的同音字詞填入空格，避免生僻字。", "criteria": criteria}},
    )["answers"]["word"]
    probabilities = result["probabilities"]
    selected = result["choice"]
    if selected not in criteria or set(probabilities) != set(criteria):
        raise ValueError("Invalid answer")
    if any(not math.isfinite(p) or not 0 <= p <= 1 for p in probabilities.values()) or abs(sum(probabilities.values()) - 1) > 0.01:
        raise ValueError("Invalid probabilities")
    original = probabilities[options[0]]
    probability = probabilities[selected]
    return {"revision": request["revision"], "choice": options.index(selected),
            "probability": probability, "margin": max(0.0, probability - original)}

def main():
    agent = Agent(sys.argv[1], threads=2, provider="cpu")
    if agent.sess.get_providers() != ["CPUExecutionProvider"]:
        raise RuntimeError("CPU provider required")
    send({"ready": True, "provider": "CPUExecutionProvider"})
    for line in sys.stdin:
        try:
            if len(line) > 8192:
                raise ValueError("Request too large")
            send(choose(agent, json.loads(line)))
        except Exception:
            send({"error": "Inference failed"})

if __name__ == "__main__":
    main()
