"""Verify and stage the original CKIP weights used to build the Core ML model."""

import argparse
import hashlib
from pathlib import Path
import shutil
from urllib.request import urlopen

REVISION = "efe27bb4a9373384e0120ffe1cf327714ceb61bf"
SOURCE = f"https://huggingface.co/ckiplab/bert-base-chinese/resolve/{REVISION}"
FILES = {
    "pytorch_model.bin": (409251346, "c8f9ef93f8cdd38195915be80c329ed246f8e6243ca82a54fb345ecb4edd459c"),
    "config.json": (701, "5783a7e0903be754f62ee42cec1267a68368bf9d92ff0bbf67b100a51c3fe3aa"),
    "vocab.txt": (109540, "45bbac6b341c319adc98a532532882e91a9cefc0329aa57bac9ae761c27b291c"),
    "tokenizer_config.json": (174, "faabe4906590b95441ec7f343bea36b18a77b4797f3656d3e056567e1001e62e"),
    "special_tokens_map.json": (112, "303df45a03609e4ead04bc3dc1536d0ab19b5358db685b6f3da123d05ec200e3"),
}


def verified(path, size, checksum):
    if not path.is_file() or path.stat().st_size != size:
        return False
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest() == checksum


def prepare(stage, existing):
    stage.mkdir(parents=True, exist_ok=True)
    for name, (size, checksum) in FILES.items():
        destination = stage / name
        if verified(destination, size, checksum):
            continue
        temporary = stage / (name + ".partial")
        try:
            local = existing / name
            if local.is_file() and local.stat().st_size == size:
                shutil.copyfile(local, temporary)
            if not verified(temporary, size, checksum):
                print(f"Downloading {name}", flush=True)
                with urlopen(f"{SOURCE}/{name}", timeout=60) as source, temporary.open("wb") as stream:
                    remaining = size + 1
                    while remaining:
                        chunk = source.read(min(remaining, 1024 * 1024))
                        if not chunk:
                            break
                        stream.write(chunk)
                        remaining -= len(chunk)
            if not verified(temporary, size, checksum):
                raise ValueError(f"CKIP checkpoint verification failed: {name}")
            temporary.replace(destination)
        finally:
            temporary.unlink(missing_ok=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage", type=Path)
    parser.add_argument("existing", type=Path)
    args = parser.parse_args()
    prepare(args.stage, args.existing)
