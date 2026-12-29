"""Check the packaged Rust ABI through the native C++ executable."""
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

driver, resources = map(Path, sys.argv[1:])


def run(folder, profile, events, expected=0):
    requests = [json.dumps({"version": 1, "event": event}) for event in events]
    payload = "\n".join([str(folder), str(profile), *requests]) + "\n"
    proc = subprocess.run([driver.resolve()], input=payload.encode(), capture_output=True, timeout=30)
    assert proc.returncode == expected, (proc.returncode, proc.stderr, proc.stdout[-500:])
    return [json.loads(line) for line in proc.stdout.splitlines()]


def keys(raw):
    return [{"type": "key", "key": "space" if c == " " else "character", "text": c} for c in raw]


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    folder = root / "測試 詞庫"
    profile = root / "測試 使用者"
    shutil.copytree(resources, folder)
    profile.mkdir()
    assert run(root / "missing", profile, [], 1)[0]["error"]
    for raw, expected in [("su3cl3", "你好"), ("g3m/4API", "使用API"), ("englishu h4", "english一次")]:
        replies = run(folder, profile, keys(raw) + [{"type": "commit"}])
        assert len(replies) == len(raw) + 1
        assert all(not r.get("error") for r in replies)
        assert replies[-1]["commit_text"] == expected, replies[-1]
    settings = {"type": "update_preferences", "preferences": {"additional_domains": 65536}}
    assert not run(folder, profile, [settings])[0].get("error")
    menu = run(folder, profile, keys("j6w;6fm41u/ ") + [{"type": "key", "key": "down"}])[-1]
    assert menu["candidates"][0]["display_text"] == "無糖去冰", menu
    print("C ABI, UTF-8 paths, persisted preferences and pack 21 passed")
