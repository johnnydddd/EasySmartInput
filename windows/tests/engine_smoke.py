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

    def start():
        proc = subprocess.Popen([driver.resolve()], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        proc.stdin.write((str(folder) + "\n" + str(profile) + "\n").encode())
        proc.stdin.flush()
        return proc

    def send(proc, **event):
        proc.stdin.write((json.dumps({"version": 1, "event": event}) + "\n").encode())
        proc.stdin.flush()
        reply = json.loads(proc.stdout.readline())
        assert not reply.get("error"), reply
        return reply

    reader = start()
    try:
        assert not send(reader, type="get_settings")["pinned_candidates"]
        run(folder, profile, [
            {"type": "set_pinned_candidate", "reading": "su3", "text": "妳", "pinned": True},
            {"type": "upsert_snippet", "trigger": "sigx", "expansion": "謝謝"},
            {"type": "upsert_user_phrase", "reading": "ㄋㄧˇ ㄏㄠˇ", "text": "星河"},
            {"type": "flush_user_data"},
        ])
        for key in keys("su3"):
            send(reader, **key)
        candidates = send(reader, type="key", key="down")["candidates"]
        assert candidates[0]["text"] == "妳" and candidates[0]["is_pinned"], candidates
        settings = send(reader, type="get_settings")
        assert settings["snippets"][0]["trigger"] == "sigx"
        assert settings["user_phrases"][0]["text"] == "星河"
        path = root / "個人備份.json"
        send(reader, type="export_backup", path=str(path))
        original = json.loads(path.read_text(encoding="utf-8"))
        duplicate_result = run(folder, profile, [{"type": "export_backup", "path": str(path)}])
        assert duplicate_result[0]["error"] and original == json.loads(path.read_text(encoding="utf-8"))
        destination = root / "還原 備份"
        destination.mkdir()
        result = run(folder, destination, [
            {"type": "import_backup", "path": str(path)}, {"type": "get_backup"}
        ])
        assert result[-1]["backup"] == original
        original["pinned_candidates"] = [{"reading": "", "text": "壞資料"}]
        path.write_text(json.dumps(original), encoding="utf-8")
        result = run(folder, destination, [
            {"type": "import_backup", "path": str(path)}, {"type": "get_settings"}
        ])
        assert result[0]["error"] and result[1]["pinned_candidates"][0]["text"] == "妳"
        print("Live process refresh, pins, snippets, phrases and portable backups passed")
    finally:
        reader.stdin.close()
        reader.wait(timeout=15)

    fixture = Path(__file__).resolve().with_name("macos-backup-m2.json")
    reference = json.loads(fixture.read_text(encoding="utf-8"))
    portable = root / "Mac 備份"
    portable.mkdir()
    out = root / "跨平台備份.json"
    result = run(folder, portable, [
        {"type": "import_backup", "path": str(fixture)},
        {"type": "export_backup", "path": str(out)},
        {"type": "get_settings"},
        {"type": "update_typing_preferences", "domains": 0, "punctuation_width": "half",
         "emoji_enabled": True, "snippets_enabled": True, "candidate_page_size": 8},
        {"type": "flush_user_data"},
        {"type": "get_backup"},
    ])
    assert all(not reply.get("error") for reply in result), result
    exported = json.loads(out.read_text(encoding="utf-8"))
    for key, value in reference.items():
        if key == "preferences":
            for pref_key, pref_val in value.items():
                assert exported["preferences"][pref_key] == pref_val, (pref_key, exported["preferences"])
            assert exported["preferences"]["windows_mode_toggle_key"] == "shift_tap"
            assert exported["preferences"]["ai_execution_provider"] == "auto"
        else:
            assert exported[key] == value, (key, exported[key], value)
    assert 20 in result[2]["active_domains"]
    assert result[-1]["backup"]["preferences"]["additional_domains"] == 1 << 55
    print("macOS reference backup and exact 64-bit values passed")
