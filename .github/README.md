# <img src="../assets/ui/kinetra-icon.png" width="40" alt="" align="absmiddle"> Кинетра

Настольная САПР для Windows и РЕД ОС. В «Кинетре» можно построить деталь по эскизу, проверить движение сборки, оформить чертёж по ЕСКД и запустить схему Arduino в симуляторе.

[Сайт Кинетры](https://kinetra3d.ru/) · [Что нового в 0.8.0-preview.9](https://github.com/roboticsRays/kinetra/releases/tag/v0.8.0-preview.9) · [Все выпуски](https://github.com/roboticsRays/kinetra/releases)

## Скачать Кинетру 0.8.0-preview.9

| Система | Установщик | Контрольная сумма |
| --- | --- | --- |
| Windows x64 | [Скачать EXE](https://github.com/roboticsRays/kinetra/releases/download/v0.8.0-preview.9/Kinetra-Setup-0.8.0-preview.9-win64.exe) | [SHA-256 для EXE](https://github.com/roboticsRays/kinetra/releases/download/v0.8.0-preview.9/Kinetra-Setup-0.8.0-preview.9-win64.exe.sha256) |
| РЕД ОС 7.3 «Муром» x86-64 | [Скачать RPM](https://github.com/roboticsRays/kinetra/releases/download/v0.8.0-preview.9/kinetra-0.8.0-0.preview.9.1.redos7_3.x86_64.rpm) | [SHA-256 для RPM](https://github.com/roboticsRays/kinetra/releases/download/v0.8.0-preview.9/kinetra-0.8.0-0.preview.9.1.redos7_3.x86_64.rpm.sha256) |

Обе сборки предварительные, без цифровой подписи. Перед обновлением сохраните копии важных проектов.

### Windows x64

Закройте «Кинетру», запустите EXE и выберите папку установки. Для обновления укажите прежнюю папку. Откройте программу через ярлык в меню «Пуск». Следующие выпуски можно загрузить через **Справка → Проверить обновления**. [Подробнее об установке и обновлении](../docs/windows-release.md).

### РЕД ОС 7.3 «Муром»

Сохраните RPM и его файл `.sha256` в отдельную пустую папку. Откройте в ней терминал и проверьте пакет.

```bash
sha256sum -c kinetra-*.rpm.sha256
```

Если проверка прошла успешно, установите пакет через DNF и запустите программу от обычного пользователя.

```bash
sudo dnf install ./kinetra-*.rpm
kinetra
```

Для графического интерфейса нужен сеанс X11 или Wayland. [Установка без сети, примеры и удаление](../docs/redos.md).

![Манипулятор в редакторе 3D-сборок](../output/Kinetra-desktop/00-3D-100.png)

## Что попробовать

| Задача | Пример | Руководство |
| --- | --- | --- |
| Преобразовать STL в твёрдое тело | [Г-образная деталь](../examples/step-stl-block.stl) | [Импорт STEP и STL](../docs/step-stl.md) |
| Построить эскиз с размерами | [Эскиз фланца](../examples/flange-sketch.sldrcad) | [Редактор эскизов](../docs/sketcher-ui-r55.md) |
| Проверить движение сборки | [Манипулятор](../examples/Манипулятор.sldrcad) | [Работа с проектами](../docs/project-workflow.md) |
| Построить трубу по траектории | [Исходный эскиз](../examples/pipe-path.sldrcad) и [результат](../examples/pipe-result.sldrcad) | [Инструменты 3D-вида](../docs/view3d-tools.md) |
| Изменить маршрут провода | [Схема](../examples/ArduinoDrawing/Wires.sldrcad) и [два листа PDF](../output/pdf/ESKD-Arduino-wires.pdf) | [Редактор схем](../docs/eskd-editor.md) |
| Оформить чертёж | [Модель фланца](../examples/flange.sldrcad) и [лист PDF](../output/pdf/ESKD-flange.pdf) | [Редактор ЕСКД](../docs/eskd-editor.md) |
| Собрать и запустить схему | [Сервопривод SG90](../examples/SerialSG90) | [Симулятор Arduino](../docs/arduino-uno.md) |
| Проверить движение робота на полигоне | [DriveBot с двумя моторами](../examples/DriveBot) | [Схема, сборка и полигон](../docs/robot-simulation.md) |

Чтобы запустить DriveBot, откройте **Программирование → Примеры → Моторы → Робот на двух моторах**. Для движения на полигоне достаточно встроенного примера. Для отображения компонентов в 3D можно привязать собственные модели STEP.

## Сборка из исходников

Для РЕД ОС доступна [сборка RPM в Linux или из Windows](../packaging/README.md). Пакет можно проверить на целевой машине с помощью [verify-redos.sh](../tools/verify-redos.sh).

### Windows x64

Откройте PowerShell 7. Понадобятся Git, Python 3 с pip и доступ в интернет для первой загрузки зависимостей.

```powershell
git clone https://github.com/roboticsRays/kinetra.git
Set-Location kinetra
./tools/p0-setup.ps1
./tools/release.ps1 -Installer
./Kinetra.cmd
```

Сценарий подготовки загружает Rust и закреплённую версию SolidCraft в `tmp`. Сценарий выпуска собирает программу, запускает тесты и создаёт папку с `Kinetra.exe`, примерами и лицензиями, а также ZIP и установщик в `output`. С ключом `-Installer` при первом запуске скачивается переносимый NSIS 3.13 с проверкой SHA-256. [Порядок выпуска обновлений](../docs/windows-release.md). При повторной сборке новая папка получает отметку времени. Откройте из неё `Kinetra.exe`, чтобы запустить именно эту сборку.

## Исходники и сайт

- [Настольное приложение](../apps/desktop) и [командная строка](../apps/cli)
- [Модули CAD и симулятора](../crates)
- [Примеры](../examples), [тесты](../tests) и [документация](../docs)
- [Опубликованный сайт](https://kinetra3d.ru/) и [шаблон страницы](../website)

Для сборки сайта после первого выпуска запустите `python website/build.py --pack` из корня репозитория с Python 3.11 или новее. Скрипт проверит контрольные суммы дистрибутива из `Кинетра.cmd` и создаст `output/Kinetra-site/index.html` и `output/Kinetra-site.zip`.

В [рабочем справочнике](../README.md) есть ссылки на результаты локальных сборок. Готовые программы, архивы предыдущих версий и личные проекты в Git не входят.
