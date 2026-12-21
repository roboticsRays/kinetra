# PowerShell 7. Use a fresh evidence folder even when rerunning on the same day.
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
$previous = $env:SOLIDARCAD_AUDIT_DIR
try {
    . ./tools/p0-env.ps1
    $dir = Join-Path $PWD ("tmp/sketch-audit-" + [guid]::NewGuid().ToString('N'))
    $env:SOLIDARCAD_AUDIT_DIR = $dir
    cargo test --manifest-path crates/cad-solidcraft/Cargo.toml --release --locked --offline -p solidarcad-desktop
    if ($LASTEXITCODE) {throw 'Sketcher tests failed'}
    $events = Get-Content "$dir/observed.tsv"
    $catalog = Get-Content "$dir/commands.json" -Raw | ConvertFrom-Json
    $commands = @($catalog | Where-Object {$_.id -like 'sketch.*'} | Sort-Object route,id)
    if ($commands.Count -ne 169) {throw "Review sketch registry ($($commands.Count) commands)"}
    $snapshot = Get-Content tests/solidcraft-sketch-commands.json -Raw | ConvertFrom-Json -AsHashtable
    if ($snapshot.Count -ne $commands.Count) {throw 'Review the installed SolidCraft command snapshot'}
    function Get-ConstraintNames($file,$kind) {
        $src = Get-Content "tmp/sc/crates/sketch/src/$file.rs" -Raw
        $enum = [regex]::Match($src, "(?ms)^pub enum $kind \{(.*?)^\}").Groups[1].Value
        foreach ($m in [regex]::Matches($enum, '(?m)^    ([A-Z]\w+) \{')) {
            ($m.Groups[1].Value -creplace '([a-z])([A-Z])','$1_$2').ToLowerInvariant()
        }
    }
    $flat = @(Get-ConstraintNames model ConstraintKind)
    $space = @(Get-ConstraintNames wire_solve WireConstraintKind)
    if ($flat.Count -ne 39 -or $space.Count -ne 21) {throw 'Review constraint enums'}
    $details = [Collections.Generic.List[string]]::new()
    $missed = [Collections.Generic.List[string]]::new()
    $routes = @{
        create='Создать эскиз → плоскость'
        edit='Редактирование сохранённого эскиза'
        finish='Завершить эскиз'
        cancel='Отмена эскиза'
        create3d='Включение XYZ при первой пространственной операции'
        finish_auto_constrain='Автосвязи → Завершить эскиз'
        redefine='Плоскость профиля в редакторе'
        auto_project='Настройка и анализ / Автопроекция'
    }
    $details.Add('| Команда | Где искать | Проверено |')
    $details.Add('|---|---|---|')
    foreach ($s in $commands) {
        $id = $s.id
        if ($snapshot[$id] -cne $s.label) {throw "SolidCraft command differs — $id"}
        $key = $id.Substring(7)
        $route = $s.route
        if ($routes.ContainsKey($key)) { $route=$routes[$key] }
        if ($events -contains "commit`t$id" -and $events -contains "engine`t$id") {
            $scope='Журнал'
        } elseif ($events -contains "session`t$id") {
            $scope='Сеанс'
        } elseif ($events -contains "engine`t$id" -and $key -in @('drawing_bounds','copy','chain','solve','glyphs','references','snap','inspect','loose_ends','export_svg','export_dxf')) {
            $scope='Вызов'
        } else {
            $scope='Нет подтверждения'
            $missed.Add($id)
        }
        if ($events -contains "typed`t$id") {$scope+=' + размеры'}
        $details.Add('| `'+$id+'` | '+$route.Replace('|','/')+' | '+$scope+' |')
    }
    foreach ($group in 'constraint','wire') {
        $details.Add('')
        if ($group -eq 'constraint') {
            $types=$flat
            $details.Add('## Зависимости 2D')
        } else {
            $types=$space
            $details.Add('## Зависимости 3D')
        }
        $details.Add('')
        $details.Add('| Тип SolidCraft | После решения |')
        $details.Add('|---|---|')
        foreach ($name in $types) {
            if ($events -notcontains "$group`t$name") { $missed.Add("$group.$name") }
            $details.Add('| `'+$name+'` | Создана |')
        }
    }
    if ($missed.Count) {throw "Missing evidence in $dir — $($missed -join ', ')"}
    $typed = @($events | Where-Object { $_ -like "typed`tsketch.*" }).Count
    if ($typed -ne 21) {throw "Review dimensioned creators ($typed)"}
    $intro = @'
# Сверка скетчера с SolidCraft · Preview 5

Проверены 169 команд `sketch.*`, 39 видов зависимостей плоского эскиза и 21 вид пространственных зависимостей. Для 21 команды отдельно проверен режим `draw.dimensioned`. Идентификаторы и названия сверены с ответами `find_commands` установленного SolidCraft от 18 декабря 2026 года. Снимок хранится в `tests/solidcraft-sketch-commands.json`. Типы зависимостей взяты из исходного кода движка сборки.

Для обновления отчёта запустите `./tools/audit-sketcher.ps1` из PowerShell 7. Скрипт выполняет релизные тесты, сверяет регистрации команд и перечисления типов в исходном коде с данными нового прогона и останавливается при пропуске. Данные остаются в `tmp/sketch-audit-*`. Запись отчёта происходит только после успешной сверки.

## Как читать результаты

- **Журнал** означает успешный вызов в редакторе с принятым решателем результатом. В дополнительных сценариях проверены сохранение и повторное построение.
- **Вызов** означает успешное выполнение запроса, копирования или экспорта. Эти действия не меняют геометрию в журнале.
- **Сеанс** означает проверку команды на изолированном сеансе движка. В приложении управление документом, переход в 3D и автопроекция реализованы собственными действиями. Отдельной кнопки для каждого такого вызова может не быть.
- **+ размеры** означает, что прошёл и вариант с заданием размеров при построении. Строки зависимостей подтверждают наличие соответствующего типа в решённой модели.
- Проверки полей при 100, 150 и 200% подают события в интерфейс egui. Они охватывают ввод с клавиатуры, смену активного поля, исправление ошибки, отмену, повтор и проверку объёма. Проверки проекций используют тестовые STEP и опорный эскиз. Моделирование на XY, XZ и YZ, выбор областей и операции с телами проверяются отдельными тестами.

Таблица отражает успешно выполненные сценарии. Из неё нельзя заключить, что вручную проверено каждое сочетание параметров, моделей и масштабов интерфейса. Расширенные аргументы доступны через панель команд. Ограничения на доступ к файлам в журнале сохраняются.

## Команды

'@
    Set-Content -Encoding utf8 -Path docs/sketcher-solidcraft-parity.md -Value (@($intro)+$details.ToArray())
    Write-Output "169 commands, 39 planar and 21 spatial constraint kinds, 21 dimensioned creators. $dir"
} finally {
    $env:SOLIDARCAD_AUDIT_DIR = $previous
    Pop-Location
}
