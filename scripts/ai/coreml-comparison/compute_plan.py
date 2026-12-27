"""Inspect which devices Core ML expects to use for the converted graph."""

import argparse
from collections import Counter
import json

import coremltools as ct
from coremltools.models.compute_plan import MLComputePlan


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package")
    args = parser.parse_args()
    model = ct.models.MLModel(args.package)
    compiled = model.get_compiled_model_path()
    report = {}

    for units in (ct.ComputeUnit.ALL, ct.ComputeUnit.CPU_AND_NE):
        plan = MLComputePlan.load_from_path(compiled, compute_units=units)
        program = plan.model_structure.program
        operations = program.functions["main"].block.operations
        devices = Counter()
        for operation in operations:
            usage = plan.get_compute_device_usage_for_mlprogram_operation(operation)
            device = type(usage.preferred_compute_device).__name__ if usage else "unknown"
            devices[device] += 1
        report[units.name] = dict(devices)

    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
