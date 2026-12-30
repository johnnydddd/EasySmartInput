"""Set AI preferences in the isolated runner profile and restore them afterward."""
from pathlib import Path
import json
import subprocess
import sys

driver, resources, profile, original, mode = sys.argv[1:]
saved = Path(original)


def send(**event):
    lines = [resources, profile, json.dumps({"version": 1, "event": event})]
    result = subprocess.run([Path(driver).resolve()], input=("\n".join(lines) + "\n").encode(),
                            capture_output=True, timeout=15, check=True)
    response = json.loads(result.stdout)
    assert not response.get("error"), response
    return response


if mode == "enable":
    prefs = send(type="get_preferences")["preferences"]
    saved.write_text(json.dumps(prefs), encoding="utf-8")
    prefs.update(ai_candidate_ranking_enabled=True, punctuation_width="smart")
else:
    prefs = json.loads(saved.read_text(encoding="utf-8"))
send(type="update_preferences", preferences=prefs)
