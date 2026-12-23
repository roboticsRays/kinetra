"""Check the desktop configuration menu and sample. Pass a release folder to re-read its STEP exports with OCP."""
import csv
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
FAMILY = "configuration-family.sldrcad"
CASES = [
    ("Компактный", 32, 8, "АБС", "КФ.01"),
    ("Стандарт", 40, 12, "Алюминий", "КФ.02"),
    ("Усиленный", 55, 16, "Сталь", "КФ.03"),
]


def check_source():
    workbench = ROOT / "apps/desktop/src/editor/atelier/workbench"
    catalog = (workbench / "solid_catalog.rs").read_text(encoding="utf-8")
    icons = (ROOT / "assets/ui/solid-icons.txt").read_text(encoding="utf-8").splitlines()
    section = catalog.split("const CONFIG:", 1)[1].split("];")[0]
    entries = re.findall(r'\("%([^"]+)", "([^"]+)", "([^"]+)"\)', section)
    assert [(key, title) for key, _, title in entries] == [
        ("new_config", "Создать конфигурацию"),
        ("config", "Таблица конфигураций"),
        ("variants", "Варианты параметров"),
    ]
    assert all(icon in icons for _, icon, _ in entries)
    sample = json.loads((ROOT / "examples" / FAMILY).read_bytes())["views"]
    table, aspects = sample["configs"], sample["aspects"]
    assert table["active"] == "Стандарт"
    assert len(table["rows"]) == len(CASES)
    for row, (name, length, height, material, code) in zip(table["rows"], CASES):
        assert row["name"] == name and float(row["cells"][0]) == height
        props = aspects["rows"][str(row["id"])]
        assert props["code"] == code
        assert float(props["cells"][0]["text"]) == length
        assert props["cells"][1]["stock"][0] == material
    print("Verified three configuration commands, icons and sample rows.")


def check_package(package, directory):
    from OCP.Bnd import Bnd_Box
    from OCP.BRepBndLib import BRepBndLib
    from OCP.BRepCheck import BRepCheck_Analyzer
    from OCP.BRepGProp import BRepGProp
    from OCP.GProp import GProp_GProps
    from OCP.IFSelect import IFSelect_RetDone
    from OCP.STEPControl import STEPControl_Reader

    source = package / FAMILY
    original = (ROOT / "examples" / FAMILY).read_bytes()
    assert source.read_bytes() == original
    for i, (name, length, height, _, code) in enumerate(CASES):
        folder = directory / str(i)
        subprocess.run([package / "Kinetra.exe", "--export-configuration",
                        source, name, folder], check=True)
        with (folder / "components.csv").open(encoding="utf-8-sig") as file:
            _, row = csv.reader(file, delimiter=";")
        assert row[1] == code
        path, = folder.glob("*.step")
        reader = STEPControl_Reader()
        assert reader.ReadFile(str(path)) == IFSelect_RetDone
        assert reader.TransferRoots() == 1
        body = reader.OneShape()
        assert BRepCheck_Analyzer(body).IsValid()
        box = Bnd_Box()
        BRepBndLib.AddOptimal_s(body, box)
        lo, hi = box.CornerMin(), box.CornerMax()
        x, y, z = lo.X(), lo.Y(), lo.Z()
        u, v, t = hi.X(), hi.Y(), hi.Z()
        assert all(abs(n-m) < 1e-4 for n, m in zip((u-x, v-y, t-z), (length, 20, height)))
        props = GProp_GProps()
        BRepGProp.VolumeProperties_s(body, props)
        assert abs(props.Mass()-length*20*height) < 1e-4
        print(name, code, props.Mass())
    assert source.read_bytes() == original


if __name__ == "__main__":
    check_source()
    if len(sys.argv) > 1:
        with tempfile.TemporaryDirectory() as work:
            check_package(Path(sys.argv[1]).resolve(), Path(work))
