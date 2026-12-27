"""Compare CKIP model workers with identical JSON requests and pacing."""

import argparse
from contextlib import ExitStack, contextmanager
import json
import math
from pathlib import Path
import platform
import statistics
import subprocess
import sys
import time

from energy import EnergyMeter

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from benchmark import CASES, VALIDATION_CASES, accepts


def cases():
    result = []
    for name, examples in [("original", CASES), ("validation", VALIDATION_CASES)]:
        for index, (left, right, options, expected) in enumerate(examples):
            if index % 2 and (name != "original" or index < 20):
                options = options[::-1]
            result.append((left, right, options, expected))

    # Preserve nearby context and add complete sentences around it to exercise
    # the model's longer input shapes without changing the intended option.
    before = "團隊已經完成規格討論，也確認測試環境與各項需求。"
    after = "接著我們會檢查結果，並記錄後續需要處理的事項。"
    for index, (left, right, options, expected) in enumerate(result[:8]):
        prefix = before if index < 4 else before * 2
        suffix = after if index < 4 else after * 2
        result.append(((prefix + left)[-48:], (right + "。" + suffix)[:48], options, expected))

    return [
        ({"revision": index, "left": left, "right": right, "options": options}, expected)
        for index, (left, right, options, expected) in enumerate(result)
    ]


@contextmanager
def worker(command, provider):
    started = time.perf_counter()
    process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                               text=True, encoding="utf-8", bufsize=1)
    try:
        line = process.stdout.readline()
        if not line:
            raise RuntimeError(f"{provider} exited before reporting readiness")
        ready = json.loads(line)
        if not ready.get("ready") or ready.get("provider") != provider:
            raise RuntimeError(f"Unexpected {provider} handshake: {ready!r}")
        yield process, (time.perf_counter() - started) * 1000
    finally:
        process.stdin.close()
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
        process.stdout.close()


def request_from(process, request):
    process.stdin.write(json.dumps(request, ensure_ascii=False) + "\n")
    process.stdin.flush()
    line = process.stdout.readline()
    if not line:
        raise RuntimeError("Worker closed its response pipe")
    response = json.loads(line)
    if response.get("revision") != request["revision"]:
        raise RuntimeError(f"Worker failed to score request {request}: {response}")
    return response


def decision(request, response):
    options = request["options"]
    candidate = options[response["choice"]]
    applied = accepts(len(candidate), request["left"], request["right"],
                      response["probability"], response["margin"], True)
    return candidate, candidate if applied else options[0]


def percentile(values, quantile):
    ordered = sorted(values)
    return ordered[math.ceil(len(ordered) * quantile) - 1]


def timed_phase(process, examples, repeats, rate, meter):
    interval = 1 / rate if rate else 0
    first_sample = meter.begin() if meter else None
    timings = []
    overshoots = 0
    started = time.perf_counter()
    try:
        for index, (request, _) in enumerate(examples * repeats):
            target = started + index * interval
            remaining = target - time.perf_counter()
            if remaining > 0:
                time.sleep(remaining)
            before = time.perf_counter()
            request_from(process, request)
            elapsed = time.perf_counter() - before
            timings.append(elapsed * 1000)
            overshoots += bool(rate and elapsed > interval)

        remaining = started + len(timings) * interval - time.perf_counter()
        if remaining > 0:
            time.sleep(remaining)
    finally:
        duration = time.perf_counter() - started
        domains = meter.finish(first_sample) if meter else None
    return {
        "elapsed_seconds": duration,
        "timings_ms": timings,
        "slower_than_interval": overshoots,
        "domain_joules": domains,
    }


def compare(args):
    examples = cases()
    worker_path = Path(__file__).resolve().with_name("worker.py")
    python_worker = [sys.executable, str(worker_path)]
    commands = {
        "NoInference": python_worker,
        "CandleMetal": [str(args.metal.resolve()), str(args.checkpoint)],
        **{
            "CoreML-" + units: python_worker + [
                "--checkpoint", str(args.checkpoint), "--package", str(args.package), "--units", units
            ]
            for units in args.units
        },
    }
    if args.native_coreml_runtime:
        directory = args.native_coreml_runtime.resolve()
        commands["CoreML"] = [str(directory / "EasySmartInputAI"), str(directory)]
    results = {}
    with ExitStack() as stack:
        meter = None
        energy_issue = None
        if not args.rate:
            energy_issue = "Energy disabled for unpaced latency-only runs."
        elif args.no_energy:
            energy_issue = "Energy disabled by request."
        else:
            try:
                meter = EnergyMeter()
                if not {"cpu", "gpu", "ane", "dram"}.issubset(meter.read_and_release()):
                    raise RuntimeError("The OS does not expose all four expected energy domains")
                stack.callback(meter.close)
            except (OSError, AttributeError, RuntimeError) as error:
                if meter:
                    meter.close()
                energy_issue = str(error)
                meter = None
                print(f"Energy unavailable: {error}", file=sys.stderr)

        workers = {}
        quality = {}
        for name, command in commands.items():
            process, startup = stack.enter_context(worker(command, name))
            workers[name] = process
            quality[name] = []
            # One prediction per example initializes every shape used in the
            # timed workload and supplies the output-parity comparison.
            began = time.perf_counter()
            for request, _ in examples:
                quality[name].append(request_from(process, request))
            results[name] = {
                "startup_to_ready_ms": startup,
                "first_pass_ms": (time.perf_counter() - began) * 1000,
                "phases": [],
            }
            print(f"{name}: ready, all {len(examples)} requests scored", flush=True)

        order = list(workers)
        for round_index in range(args.rounds):
            for name in order:
                time.sleep(1)
                phase = timed_phase(workers[name], examples, args.repeats, args.rate, meter)
                results[name]["phases"].append(phase)
                message = f"{name}: round {round_index + 1}, P95 {percentile(phase['timings_ms'], .95):.2f} ms"
                if phase["domain_joules"] and {"cpu", "gpu", "ane", "dram"}.issubset(phase["domain_joules"]):
                    message += f", {sum(phase['domain_joules'].values()):.3f} J"
                print(message, flush=True)
            order = order[1:] + order[:1]

    baseline = quality["CandleMetal"]
    for name, result in results.items():
        outputs = quality[name]
        selected = []
        candidate_matches = 0
        correct = 0
        differences = []
        for (request, expected), response, metal in zip(examples, outputs, baseline):
            candidate, applied = decision(request, response)
            metal_candidate, metal_applied = decision(request, metal)
            selected.append(applied == metal_applied)
            candidate_matches += candidate == metal_candidate
            correct += applied == expected
            if applied != metal_applied:
                differences.append({"request": request, "expected": expected,
                                    "metal": metal_applied, "backend": applied})
        timings = [duration for phase in result["phases"] for duration in phase.pop("timings_ms")]
        result.update({
            "requests": len(timings),
            "p50_ms": statistics.median(timings),
            "p95_ms": percentile(timings, .95),
            "quality_after_gate": correct,
            "top_candidate_matches_metal": candidate_matches,
            "decision_matches_metal": selected.count(True),
            "decision_differences": differences,
            "max_probability_delta_vs_metal": max(
                abs(candidate_probability - reference_probability)
                for response, reference in zip(outputs, baseline)
                for candidate_probability, reference_probability in zip(
                    response["probabilities"], reference["probabilities"]
                )
            ),
        })

    for result in results.values():
        for phase, idle in zip(result["phases"], results["NoInference"]["phases"]):
            energy, idle_energy = phase["domain_joules"], idle["domain_joules"]
            if not energy or not idle_energy or set(energy) != set(idle_energy):
                continue
            # Compare equal request counts at the same pacing and adjust the
            # reference by observed run duration if a backend overruns.
            duration_ratio = phase["elapsed_seconds"] / idle["elapsed_seconds"]
            phase["incremental_joules"] = sum(energy.values()) - sum(idle_energy.values()) * duration_ratio

    return {
        "os": platform.mac_ver()[0],
        "chip": subprocess.check_output(["sysctl", "-n", "machdep.cpu.brand_string"], text=True).strip(),
        "cases": len(examples),
        "scheduled_requests_per_second": args.rate,
        "rounds": args.rounds,
        "repeats": args.repeats,
        "energy_source": "system-wide IOReport CPU + GPU + ANE + DRAM" if meter else None,
        "energy_issue": energy_issue,
        "backends": results,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checkpoint", type=Path, required=True)
    parser.add_argument("--package", type=Path)
    parser.add_argument("--metal", type=Path, required=True)
    parser.add_argument("--units", choices=["ALL", "CPU_AND_NE"], nargs="*", default=["ALL", "CPU_AND_NE"])
    parser.add_argument("--native-coreml-runtime", type=Path, help="Also test the bundled Swift worker")
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--repeats", type=int, default=2)
    parser.add_argument("--rate", type=float, default=16, help="Requests per second, or 0 for latency only")
    parser.add_argument("--no-energy", action="store_true")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if args.rounds < 1 or args.repeats < 1 or not math.isfinite(args.rate) or args.rate < 0:
        parser.error("Rounds and repeats must be positive, and rate must be finite and nonnegative")
    if args.units and not args.package:
        parser.error("--package is required for Python Core ML configurations")
    if not args.units and not args.native_coreml_runtime:
        parser.error("Select at least one Core ML configuration")
    report = compare(args)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
