"""Cross-check the output directory from sketch_exchange.py with build123d 0.14."""
import argparse
import math
from pathlib import Path

import build123d as cad
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps


def close(actual, expected, path):
    # The independent SVG reader converts CSS units before constructing edges.
    assert math.isclose(actual, expected, rel_tol=3e-6, abs_tol=0.001), (
        path, actual, expected
    )


def solid(root, name, volume, dims):
    path = root / name / "part-001.step"
    part = cad.import_step(path)
    assert part.is_valid and len(part.solids()) == 1, path
    properties = GProp_GProps()
    BRepGProp.VolumeProperties_s(part.wrapped, properties, 1e-10)
    assert math.isclose(properties.Mass(), volume, rel_tol=1e-8, abs_tol=1e-4), path
    for value, expected in zip(part.bounding_box().size, dims, strict=True):
        close(value, expected, path)


def perimeter(root, name, length, formats=("svg", "dxf")):
    for ext in formats:
        path = root / f"{name}.{ext}"
        reader = cad.import_svg if ext == "svg" else cad.import_dxf
        shapes = reader(path)
        assert shapes and all(item.is_valid for item in shapes), path
        close(sum(edge.length for item in shapes for edge in item.edges()), length, path)


def verify(root):
    print("build123d", cad.__version__)
    if (root / "symmetric").is_dir():
        solid(root, "symmetric", 25600, (80, 40, 8))
        solid(root, "two-bores", 25600 - 576 * math.pi, (80, 40, 8))
        print("Symmetric plate and two through holes OK")
    for width in (80, 100):
        height = width / 2
        for model in ("parameters", "history"):
            name = f"{model}-{width}"
            depth = 8 if model == "history" else width / 10
            removed = 216 if model == "history" else 0
            solid(root, name, width * height * depth - removed, (width, height, depth))
            perimeter(root, name + "-body-1-selected", 2 * (width + height))
            count = 2 if model == "history" else 1
            formats = ("dxf",) if count == 2 else ("dxf", "svg")
            perimeter(root, name + "-sketch-1-geometry", count * math.pi * width / 5, formats)
            print(name, "OK")
    solid(root, "sector", math.pi * 200, (10, 10, 8))
    perimeter(root, "sketch-sector-body-1-selected", 20 + 5 * math.pi)
    solid(root, "plate", 8 * (5504 + 7 * math.pi), (100, 60, 8))
    # Straight outline 256, slot sides 48. Arcs include corners, slot and both bores.
    perimeter(root, "sketcher-body-1-geometry", 304 + 42 * math.pi)
    for name in ("sketch-locked", "sketch-snaps"):
        perimeter(root, name + "-sketch-1-geometry", 160, ("dxf",))
    print("Sector, plate and open line drawings OK")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exchange_directory", type=Path)
    verify(parser.parse_args().exchange_directory.resolve())
