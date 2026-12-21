"""Run Preview 5 package, geometry and reference checks in one Python process.

Requires CadQuery and solidcraft-cli. Pass the unpacked release folder.
The optional directories contain files created in manual UI checks.
"""
import argparse
import os
from pathlib import Path
import re
import runpy
import sys
import traceback


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("release", type=Path)
    parser.add_argument("--production", type=Path, help="R18 UI print and robot exports")
    parser.add_argument("--resize", type=Path, help="R23 UI history edits")
    parser.add_argument("--insert", type=Path, help="Files from the INSERT_EXAMPLE test")
    parser.add_argument("--reorder", type=Path, help="Files from the REORDER_EXAMPLE tests")
    parser.add_argument("--suppress", type=Path, help="Files from the SUPPRESS_EXAMPLE tests")
    parser.add_argument("--stops", type=Path, help="Files from the STOP_EXAMPLE tests")
    opts = parser.parse_args()
    if not __debug__:
        parser.error("Tests require Python assertions, disable -O.")
    folder = opts.release.resolve(strict=True)
    cases = {
        "view3d_package": [folder],
        "view3d_exchange": [folder / "View3dSTEP" / "part-001.step"],
    }
    inputs = {
        "chain": ["chain-result"], "config": [], "cutter": ["cut"],
        "derived": [], "history": ["--split"], "motion": [], "multi": ["multi-result"],
        "params": [], "patches": ["patches-result"], "rays": [],
        "sections": [], "sequence": [], "support": [],
    }
    if (folder / "view3d-mates-result.sldrcad").is_file():
        inputs["mates"] = ["mates-result"]
        version = re.search(r"view3d-(?:ui-)?r(\d+)", folder.name)
        if version and int(version[1]) >= 33:
            inputs["build"] = ["mates-result"]
        if version and int(version[1]) >= 35:
            inputs["split_marker"] = []
        if version and int(version[1]) >= 36:
            inputs["datum_marker"] = []
        if version and int(version[1]) >= 37:
            inputs["cascade"] = []
        if version and int(version[1]) >= 38:
            inputs["dependencies"] = []
        if version and int(version[1]) >= 39:
            inputs["inspect"] = []
        if version and int(version[1]) >= 40:
            inputs["delete"] = []
        if version and int(version[1]) >= 41:
            inputs["folders"] = []
        if version and int(version[1]) >= 50:
            inputs["nested"] = []
        if version and int(version[1]) >= 51:
            inputs["sets"] = []
        if version and int(version[1]) >= 52:
            inputs["looks"] = []
        if version and int(version[1]) >= 53:
            inputs["review"] = []
        if version and int(version[1]) >= 57:
            inputs["pairs"] = []
        if version and int(version[1]) >= 60:
            inputs["limits"] = []
        if version and int(version[1]) >= 61:
            inputs["cylindrical"] = []
        if version and int(version[1]) >= 63:
            inputs["screw"] = []
        if version and int(version[1]) >= 64:
            inputs["spherical"] = []
        if version and int(version[1]) >= 66:
            inputs["planar"] = []
        if version and int(version[1]) >= 67:
            inputs["extrusion"] = []
        if version and int(version[1]) >= 68:
            inputs["multi_cut"] = []
        if version and int(version[1]) >= 69:
            inputs["multi_join"] = []
        if version and int(version[1]) >= 70:
            inputs["revolution"] = []
    for name, extra in inputs.items():
        cases[f"view3d_{name}_exchange"] = [
            folder, *(v if v.startswith("--") else folder / f"view3d-{v}.sldrcad" for v in extra)
        ]
    for case in ("extrusion", "multi_cut", "multi_join", "revolution"):
        if case in inputs and os.environ.get("SKETCH_INPUT_CAPTURE"):
            cases[f"view3d_{case}_exchange"].append(Path(os.environ["SKETCH_INPUT_CAPTURE"]))
    if opts.insert:
        cases["view3d_insert_exchange"] = [folder, opts.insert.resolve(strict=True)]
    if opts.reorder:
        cases["view3d_reorder_exchange"] = [folder, opts.reorder.resolve(strict=True)]
    if opts.suppress:
        cases["view3d_suppress_exchange"] = [folder, opts.suppress.resolve(strict=True)]
    if opts.stops:
        cases["view3d_stops_exchange"] = [folder, opts.stops.resolve(strict=True)]
    if opts.resize:
        cases["view3d_resize_exchange"] = [folder, opts.resize.resolve(strict=True)]
    if opts.production:
        cases["view3d_production_exchange"] = [opts.production.resolve(strict=True)]
    failures = []
    for name, args in cases.items():
        original = sys.argv
        script = Path(__file__).with_name(name + ".py")
        print("START", name, flush=True)
        try:
            sys.argv = [str(script), *map(str, args)]
            runpy.run_path(str(script), run_name="__main__")
        except Exception:
            failures.append(name)
            traceback.print_exc()
        finally:
            sys.argv = original
    print(f"{len(cases)-len(failures)}/{len(cases)} passed", flush=True)
    if failures:
        sys.exit("Failed " + ", ".join(failures))


if __name__ == "__main__":
    main()
