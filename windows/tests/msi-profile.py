"""Check durable personal data across installer transactions."""
import json
from pathlib import Path
import subprocess
import sys

driver, resources, profile, mode = sys.argv[1:]
snippet = {"trigger": "msiregression", "expansion": "升級後保留資料"}
operations = [{"type": "get_settings"}]
if mode == "seed":
    operations = [{"type": "upsert_snippet", **snippet}, {"type": "flush_user_data"}] + operations
lines = [resources, profile] + [json.dumps({"version": 1, "event": e}) for e in operations]
result = subprocess.run([Path(driver).resolve()], input=("\n".join(lines) + "\n").encode(),
                        capture_output=True, timeout=15, check=True)
replies = [json.loads(line) for line in result.stdout.splitlines()]
assert len(replies) == len(operations)
assert all(not r.get("error") for r in replies), replies
assert snippet in replies[-1]["snippets"], replies[-1]["snippets"]
print(f"SQLite profile {mode} passed")
