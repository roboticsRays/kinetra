"""Verify the supplied 3D menus and re-read the manipulator with CadQuery.

Pass the release folder as the only argument. With no arguments this checks
the source tables, atlas and example without loading CAD libraries.
"""
import csv
import json
import math
from pathlib import Path
import re
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[1]
src = root / "apps/desktop/src/editor/atelier/workbench"
catalog = (src / "solid_catalog.rs").read_text(encoding="utf-8")
icons = (root / "assets/ui/solid-icons.txt").read_text(encoding="utf-8").splitlines()
assert len(icons) == len(set(icons))
with (root / "output/SolidarCAD-3D/Tools-RU.csv").open(encoding="utf-8-sig") as f:
    reference = list(csv.reader(f, delimiter=";"))[1:]
shortcuts = dict(re.findall(r'"%([^"]+)" => "([^"]+)"', catalog))
actual = []
for key, group in [
    ("CREATE", "Создание"), ("MODIFY", "Изменение"), ("ASSEMBLE", "Сборка"),
    ("CONSTRUCT", "Построения"), ("INSPECT", "Анализ"), ("INSERT", "Вставка")
]:
    block = catalog.split("const " + key + ":")[1].split("];")[0]
    for action, icon, name in re.findall(r'\(">?%([^"]+)", "([^"]+)", "([^"]+)"\)', block):
        assert icon in icons, (action, icon)
        actual.append((group, name, shortcuts.get(action, "")))
# Keep the original prototype inventory as a baseline for all other commands.
retired = {
    ("Создание", "Отверстие"), ("Создание", "Создать форму"),
    ("Создание", "Производная модель"), ("Вставка", "Вставить производную модель"),
    ("Сборка", "Копировать с соединениями"), ("Сборка", "Начало координат соединения"),
}
assert len(reference) == 119
expected = [(group, name, hint) for group, _, name, hint in reference if (group, name) not in retired]
assert len(expected) == 113
# The desktop adds conversion after Revolve and both imports at the top of Insert.
at = expected.index(("Создание", "Вращение", "")) + 1
expected.insert(at, ("Создание", "STL в твёрдое тело…", ""))
at = next(i for i, row in enumerate(expected) if row[0] == "Вставка")
expected[at:at] = [("Вставка", "Импорт STEP…", ""), ("Вставка", "Импорт STL…", "")]
assert len(actual) == len(expected) == 116
assert not {"hole", "form", "derive"}.intersection(shortcuts)
assert "derive3" not in icons
assert not any((group, name) in retired for group, name, _ in actual)
strip = (src / "solid/strip.rs").read_text(encoding="utf-8").split("impl Editor")[0]
pins = re.findall(r">?%[a-z_.]+", strip)
assert not {"%hole", "%form", "%derive"}.intersection(pins)
assert {"%extrude", "%revolve", "%auto"}.issubset(pins)
classic = (src / "catalog.rs").read_text(encoding="utf-8")
assert '$hole' not in classic
solid_rows = classic.split('"solid" => &[', 1)[1].split('],', 1)[0]
solid_pins = re.search(r'const MODEL_QUICK:.*?= \[\s*&\[([^\]]+)\]', classic)
assert solid_pins and max(map(int, re.findall(r'\d+', solid_pins[1]))) < solid_rows.count('("')
for row, want in zip(actual, expected):
    assert row == want, (row, want)
extensions = (src / "solid.rs").read_text(encoding="utf-8").split("const KINEMATIC_PAIRS:")[1].split("];")[0]
pairs = re.findall(r'\("%([^"]+)", "([^"]+)", "([^"]+)"\)', extensions)
assert [(key, name) for key, _, name in pairs] == [
    ("revolute", "Вращательная пара"), ("prismatic", "Поступательная пара")
]
assert all(icon in icons for _, icon, _ in pairs)
print(f"Verified {len(actual)} menu entries and 2 joint commands in search including icons.")

release = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else None
sample = (release or root / "examples") / "Манипулятор.sldrcad"
data = json.loads(sample.read_text(encoding="utf-8"))
assert len(data["profiles"]) == 16
if release:
    import cadquery as cq

    assert sample.read_bytes() == (root / "examples" / sample.name).read_bytes()
    assert sample.name in (release / "3D.cmd").read_text(encoding="utf-8")
    with tempfile.TemporaryDirectory() as temp:
        target = Path(temp) / "Manipulator"
        subprocess.run([release / "Kinetra.exe", "--export-components", sample, target],
                       check=True, timeout=180)
        with (target / "components.csv").open(encoding="utf-8-sig") as f:
            components = list(csv.reader(f, delimiter=";"))[1:]
        assert len(components) == len(list(target.glob("*.step"))) == 16
        assert components[11][2] == "Корпус запястья"
        for row in components:
            objects = cq.importers.importStep(str(target / row[-1])).solids().vals()
            assert objects and all(obj.isValid() for obj in objects), row
            volume = sum(obj.Volume() for obj in objects)
            assert math.isclose(volume, float(row[-2].replace(",", ".")), abs_tol=0.0001), row
        print("Verified 16 STEP components, solid validity and volumes.")
