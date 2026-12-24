"""Independent STEP check. Install cadquery-ocp-novtk in a separate environment.
Give a directory of packages made by --export-components (or a single package).
Reads STEP in millimetres and compares all solids with the exported CSV.
"""
import argparse
import csv
import math
import sys
import subprocess
import tempfile
from pathlib import Path

from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.STEPControl import STEPControl_Reader
from OCP.TopAbs import TopAbs_SOLID
from OCP.TopExp import TopExp_Explorer


def measure(path):
    reader = STEPControl_Reader()
    if reader.ReadFile(str(path)) != IFSelect_RetDone or not reader.TransferRoots():
        raise ValueError("STEP transfer failed")
    shape = reader.OneShape()
    if shape.IsNull():
        raise ValueError("Empty STEP")
    valid = BRepCheck_Analyzer(shape, True).IsValid()
    solids = TopExp_Explorer(shape, TopAbs_SOLID)
    count, volume = 0, 0.0
    while solids.More():
        props = GProp_GProps()
        BRepGProp.VolumeProperties_s(solids.Current(), props, 1e-8, True)
        count += 1
        volume += abs(props.Mass())
        solids.Next()
    return count, volume, valid


def packages(source, exe):
    if not exe:
        for table in sorted(source.rglob("components.csv")):
            yield table.parent.relative_to(source).as_posix(), table, None
        return

    # Only import read-only fixtures from this repository. Use numeric paths
    # for the temporary STEP trees to support readers with ASCII-only I/O.
    projects = {}
    root = Path("examples").resolve(strict=True)
    with source.open(encoding="utf-8-sig", newline="") as src:
        for row in list(csv.reader(src, delimiter=";"))[1:]:
            name, part, solids, volume = row[:4]
            path = Path(name).resolve(strict=True)
            if path.suffix != ".sldrcad" or not path.is_relative_to(root):
                raise ValueError(f"Unexpected example {name}")
            entries = projects.setdefault(name, {})
            if part in entries:
                raise ValueError(f"Duplicate part {name}/{part}")
            entries[part] = (int(solids), float(volume.replace(",", ".")))
    with tempfile.TemporaryDirectory() as work:
        for i, (name, entries) in enumerate(projects.items()):
            dest = Path(work) / str(i)
            subprocess.run([exe, "--export-components", name, dest],
                           check=True, stdout=subprocess.DEVNULL, timeout=180)
            yield name, dest / "components.csv", entries


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="STEP directory or audit_step CSV with --exe")
    parser.add_argument("report", type=Path)
    parser.add_argument("--exe", type=Path, help="Re-export the examples in the audit_step CSV")
    args = parser.parse_args()
    count = errors = total = 0
    with args.report.open("x", encoding="utf-8-sig", newline="") as output:
        writer = csv.writer(output, delimiter=";", lineterminator="\n")
        writer.writerow(["Проект", "Файл STEP", "Тела", "Объём CSV, мм³", "Объём OCCT, мм³",
                         "Проверка формы", "Проверка объёма", "Диагностика"])
        for project, table, ref in packages(args.source, args.exe):
            with table.open(encoding="utf-8-sig", newline="") as src:
                rows = list(csv.reader(src, delimiter=";"))[1:]
            if not rows or (ref is not None and len(rows) != len(ref)):
                raise ValueError(f"{project} has an unexpected number of parts")
            for i, row in enumerate(rows, 1):
                if row[-1] != f"part-{i:03}.step":
                    raise ValueError(f"Unexpected part name in {table}")
                path = table.parent / row[-1]
                expected = float(row[-2].replace(",", "."))
                msg = ""
                try:
                    n, actual, valid = measure(path)
                except Exception as exc:
                    n, actual, valid = 0, 0., False
                    msg = str(exc)
                equal = (n > 0 and math.isfinite(actual) and actual > 0
                         and math.isclose(actual, expected, rel_tol=1e-6, abs_tol=1e-4))
                if ref is not None and ref[path.name] != (n, expected):
                    valid = False
                    msg = msg or "Количество тел или исходный объём отличаются от audit_step"
                writer.writerow([project, path.name, n, row[-2], str(actual).replace(".", ","),
                                 "OK" if valid else "Ошибка", "OK" if equal else "Ошибка", msg])
                count += 1
                total += n
                errors += int(not (equal and valid))
            output.flush()
    print(f"STEP {count}, solids {total}, failed {errors}", file=sys.stderr)
    return int(bool(errors) or count == 0)


if __name__ == "__main__":
    sys.exit(main())
