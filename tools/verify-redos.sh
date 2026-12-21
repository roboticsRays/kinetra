#!/usr/bin/env bash
# Run as a regular user after installing the RPM.
set -euo pipefail
rpm -V kinetra
desktop-file-validate /usr/share/applications/kinetra.desktop
kinetra --version
samples=/usr/share/kinetra/examples
work=$(mktemp -d "$HOME/Кинетра.XXXXXX")
echo "Результаты проверки в $work"
cd "$work"
cp -R "$samples/Робот" .
kinetra --drawing Робот/Сборка.sldrcad Сборка.pdf
test -s Сборка.pdf
kinetra --drawing "$samples/ArduinoDrawing/Wires.sldrcad" Схема.pdf
grep -aq '/Count 2 ' Схема.pdf
kinetra --sketch "$samples/flange-sketch.sldrcad" sketch:1 view Фланец.svg
test -s Фланец.svg
kinetra --export-components "$samples/mated.sldrcad" STEP
parts=(STEP/*.step)
test "${#parts[@]}" -eq 7
test -s STEP/components.csv
echo "Проверка RPM и экспорта PDF, SVG, STEP прошла успешно."
