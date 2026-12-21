"""Cross-reference observations in released builds without treating them as current passes."""
from collections import Counter
from pathlib import Path
import re

docs = Path(__file__).resolve().parents[1] / "docs"
matrix = (docs / "view3d-matrix.md").read_text("utf8")
commands = re.findall(r"^\| `([\w.]+)` \|", matrix, re.M)
assert len(set(commands)) == len(commands) == 298
sources = sorted((int(f.stem.split("-r")[-1]), f) for f in docs.glob("view3d-manual-r[0-9]*.md"))
scales = (100, 150, 200)
last = {}
for n, f in sources:
    observed = 0
    data = f.read_text("utf8")
    rows = [line.split("|")[1:-1] for line in data.splitlines() if line.startswith("| `")]
    assert len(rows) == len(commands), f
    assert {row[0].strip(" `") for row in rows} == set(commands), f
    report = docs / f"view3d-check-r{n}.md"
    content = report.read_text("utf8")
    for row in rows:
        key = row[0].strip(" `")
        assert len(row) == 4
        for dpi, cell in zip(scales, row[1:]):
            if cell.strip() == "—":
                continue
            link = re.fullmatch(r"\[([A-Z])\]\((.+)#([a-z])\)", cell.strip())
            assert link and link[2] == report.name and link[1].lower() == link[3], (f, cell)
            assert f"### {link[1]}\n" in content
            observed += 1
            last[key, dpi] = f"[R{n} · {link[1]}]({link[2]}#{link[3]})"
    assert observed == int(re.search(r"Зафиксировано (\d+)", data)[1]), f

counts = Counter(sum((key, d) in last for d in scales) for key in commands)
rows = [
    "# Ручные наблюдения по версиям Preview 5",
    "",
    f"Сводка R{sources[0][0]}–R{n}. Для каждой команды и масштаба указана последняя версия, в которой записано действие. Ссылка ведёт к результату, включая отказы и дефекты. Прочерк означает отсутствие наблюдения. Данные разных версий нельзя использовать как подтверждение работы одной сборки.",
    "",
    f"[Проверка только R{n}]({f.name}) · [Ограничения реализации](view3d-matrix.md)",
    "",
    f"За все версии отмечено {len(last)} из 894 сочетаний. В последней версии отмечено {observed} из 894.",
    "",
    "| Масштабы с наблюдениями | Команд |",
    "|---|---:|",
    *[f"| {label} | {counts[i]} |" for i, label in enumerate(["Ни одного", "Один", "Два", "Все три"])],
    "",
    "| Команда | 100 % | 150 % | 200 % |",
    "|---|---|---|---|",
]
for key in commands:
    rows.append(f"| `{key}` | " + " | ".join(last.get((key, dpi), "—") for dpi in scales) + " |")
(docs / "view3d-observations.md").write_text("\n".join(rows) + "\n", encoding="utf8")
print(n, observed, len(last), counts)

