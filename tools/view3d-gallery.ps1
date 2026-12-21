# Create an offline gallery from the actual egui capture test.
param([string]$Source='tmp/view56', [string]$Destination='output/ui-r56')
$ErrorActionPreference='Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    New-Item -ItemType Directory -Force $Destination | Out-Null
    $names=@('Общий вид','Создание','Изменение','Сборка','Построения','Анализ','Вставка',
        'Смещение грани на 20 мм','Проверка толщины','Выбор опорного ребра','Оболочка 8 мм','Плоскость под углом 35°',
        '1440 × 900 · 100%','1440 × 930 · 150%','1920 × 1240 · 200%')
    $shots=@(Get-ChildItem -LiteralPath $Source -File | Where-Object Name -Match '^(0[0-9]|1[01])-.+-100\.png$|^12-compact-(100|150|200)\.png$' | Sort-Object Name)
    if ($shots.Count -ne $names.Count){throw "Missing screens in $Source"}
    $revision = 'R56'
    if (Test-Path -LiteralPath (Join-Path $Source '12-revolute-100.png')) {
        $revision = 'R57'
        $pairs = @('12-revolute-100.png','13-prismatic-100.png') | ForEach-Object {
            Get-Item -LiteralPath (Join-Path $Source $_)
        }
        $shots = $shots[0..3] + $pairs + $shots[4..14]
        $names = $names[0..3] + @('Вращательная пара','Поступательная пара') + $names[4..14]
    }
    if (Test-Path -LiteralPath (Join-Path $Source '14-members-100.png')) {
        $revision = 'R58'
        $placed = @('14-members','15-origin','16-flag','17-drag','18-tree') | ForEach-Object {
            Get-Item -LiteralPath (Join-Path $Source "$_-100.png")
        }
        $shots = $placed + $shots
        $names = @('Выбор компонентов','Точки привязки','Ось и флажок','Поворот пластины','Меню соединения') + $names
    }
    if (Test-Path -LiteralPath (Join-Path $Source '19-slide-snap-100.png')) {
        $revision = 'R59'
        $slide = @('19-slide-snap','20-slide-arrow','21-slide-travel','22-slide-reverse') | ForEach-Object {
            Get-Item -LiteralPath (Join-Path $Source "$_-100.png")
        }
        $shots = $slide + $shots
        $names = @('Привязка на каретке','Стрелка вдоль оси X','Ход 45 мм','Обратный ход') + $names
    }
    if (Test-Path -LiteralPath (Join-Path $Source '23-slide-limits-100.png')) {
        $revision = 'R60'
        $limits = @('23-slide-limits','24-slide-stop','25-slide-edit','26-angle-limits','27-angle-stop','28-angle-edit') | ForEach-Object {
            Get-Item -LiteralPath (Join-Path $Source "$_-100.png")
        }
        $shots = $limits + $shots
        $names = @('Ограничения хода','Каретка у упора','Правка хода','Ограничения угла','Предельный угол','Правка угла') + $names
    }
    if (Test-Path -LiteralPath (Join-Path $Source '29-cylinder-axis-100.png')) {
        $revision = 'R61'
        $cylinder = @('34-cylinder','29-cylinder-axis','30-cylinder-create','31-cylinder-slide','32-cylinder-turn','33-cylinder-edit') | ForEach-Object {
            Get-Item -LiteralPath (Join-Path $Source "$_-100.png")
        }
        $shots = $cylinder + $shots
        $names = @('Вал во втулке','Общая ось','Цилиндрическая пара','Осевой ход','Поворот вала','Правка двух координат') + $names
    }
    if (Test-Path -LiteralPath (Join-Path $Source '35-drive-start-100.png')) {
        $revision = 'R62'
        $motion = @('36-drive-both','37-drive-play','38-drive-stroke','39-drive-turn','40-drive-stops','35-drive-start') | ForEach-Object {
            Get-Item -LiteralPath (Join-Path $Source "$_-100.png")
        }
        $shots = $motion + $shots
        $names = @('Привод соединений','Совместное движение','Только ход','Только поворот','Пределы привода','Выбор соединения') + $names
    }
    if (Test-Path -LiteralPath (Join-Path $Source '41-drive-linear-100.png')) {
        $single = @('41-drive-linear','42-drive-rotary') | ForEach-Object {
            Get-Item -LiteralPath (Join-Path $Source "$_-100.png")
        }
        $shots = $shots[0..5] + $single + $shots[6..($shots.Count-1)]
        $names = $names[0..5] + @('Привод каретки','Привод пластины') + $names[6..($names.Count-1)]
    }
    if (Test-Path -LiteralPath (Join-Path $Source '43-screw-create-100.png')) {
        $revision = 'R63'
        $screw = @('43-screw-create','44-screw-turn','45-screw-slide','46-screw-edit','47-screw-drive','48-screw') | ForEach-Object {
            Get-Item -LiteralPath (Join-Path $Source "$_-100.png")
        }
        $shots = $screw + $shots
        $names = @('Винтовая пара','Поворот флажком','Ход стрелкой','Левая резьба','Винтовой привод','Винт с рычагом') + $names
    }
    if (Test-Path -LiteralPath (Join-Path $Source '50-ball-create-100.png')) {
        $revision = 'R64'
        $spherical = @('50-ball-create','49-ball-center','51-ball-x','52-ball-y','53-ball-z','54-ball-edit','55-ball-drive','56-ball') | ForEach-Object {
            Get-Item -LiteralPath (Join-Path $Source "$_-100.png")
        }
        $shots = $spherical + $shots
        $names = @('Сферическая пара','Центр сферы','Поворот вокруг X','Поворот вокруг Y','Поворот вокруг Z','Пределы трёх осей','Привод по X и Z','Шаровая опора') + $names
    }
    if (Test-Path -LiteralPath (Join-Path $Source '58-plane-create-100.png')) {
        $revision = 'R66'
        $planar = @('58-plane-create','57-plane-point','59-plane-u','60-plane-v','61-plane-turn','62-plane-edit','63-plane-drive','64-plane') | ForEach-Object {
            Get-Item -LiteralPath (Join-Path $Source "$_-100.png")
        }
        $shots = $planar + $shots
        $names = @('Плоская пара','Выбор грани и центра','Перемещение по U','Перемещение по V','Поворот вокруг нормали','Ограничения хода и угла','Привод по U, V и N','Поворотный стол') + $names
    }
    if (Test-Path -LiteralPath (Join-Path $Source '65-pull-join-100.png')) {
        $revision = 'R67'
        $pullViews = @('65-pull-join','66-pull-cut','67-pull-body') | ForEach-Object {
            Get-Item -LiteralPath (Join-Path $Source "$_-100.png")
        }
        $shots = $pullViews + $shots
        $names = @('Выдавливание · выступ','Вырез через плоскость эскиза','Новое тело с зазором') + $names
    }
    if (Test-Path -LiteralPath (Join-Path $Source '68-cut-all-100.png')) {
        $revision = 'R68'
        $cutViews = @('68-cut-all','69-cut-skip','70-cut-done') | ForEach-Object {
            Get-Item -LiteralPath (Join-Path $Source "$_-100.png")
        }
        $shots = $cutViews + $shots
        $names = @('Вырез во всех плитах','Исключение средней плиты','Отверстия в двух плитах') + $names
    }
    if (Test-Path -LiteralPath (Join-Path $Source '71-join-all-100.png')) {
        $revision = 'R69'
        $joinViews = @('71-join-all','72-join-skip','73-join-done') | ForEach-Object {
            Get-Item -LiteralPath (Join-Path $Source "$_-100.png")
        }
        $shots = $joinViews + $shots
        $names = @('Объединение трёх плит','Средняя плита исключена','Общее ребро крайних плит') + $names
    }
    if (Test-Path -LiteralPath (Join-Path $Source '74-revolve-axis-100.png')) {
        $revision = 'R70'
        $turnViews = @('74-revolve-axis','75-revolve-angle','76-revolve-body') | ForEach-Object {
            Get-Item -LiteralPath (Join-Path $Source "$_-100.png")
        }
        $shots = $turnViews + $shots
        $names = @('Выбор оси вращения','Поворот профиля на 270°','Ступенчатая втулка') + $names
    }
    if ((Split-Path -Leaf $Destination) -eq 'ui-r71') {
        $revision = 'R71'
        $first = [array]::IndexOf($shots.Name, '01-create-100.png')
        if ($first -lt 0) {throw 'Missing Create menu'}
        $order = @($first) + @(0..($shots.Count-1) | Where-Object {$_ -ne $first})
        $shots = $shots[$order]
        $names = $names[$order]
    }
    $links=for($i=0;$i -lt $shots.Count;$i++){
        Copy-Item -LiteralPath $shots[$i].FullName -Destination $Destination
        '<a href="{0}"><span>{1:00}</span>{2}</a>' -f $shots[$i].Name,$i,$names[$i]
    }
    $page = @'
<!DOCTYPE html>
<html lang="ru"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Кинетра · 3D-вид</title>
<style>
*{box-sizing:border-box}body{margin:0;display:grid;grid-template-columns:252px auto;height:100dvh;font:14px "Segoe UI",sans-serif;color:#142d57;background:#eef4fc}
nav{background:white;border-right:1px solid #d5e0f2;padding:22px 12px;overflow:auto}h1{font-size:23px;margin:0 12px 4px;color:#0762ff;letter-spacing:-.7px}p{margin:0 12px 21px;color:#557094}a{color:inherit;text-decoration:none}
nav a{display:flex;align-items:center;padding:11px 9px;border-radius:6px;gap:12px}a span{color:#647fa7;font:12px Consolas,monospace}nav a:hover,nav a.active{background:#e8f2ff;color:#035ff6}nav a.active{font-weight:600}nav a:nth-of-type(13){border-top:1px solid #dbe5f4;margin-top:8px}
main{min-width:0;padding:16px;display:grid;grid-template-rows:auto minmax(0,1fr);gap:14px;min-height:0}header{display:flex;align-items:center;gap:8px}strong{flex:1;font-size:16px}button,header a{padding:7px 12px;border:1px solid #c9d8ec;background:white;color:#1b437a;border-radius:6px;cursor:pointer;font:inherit}button:hover,header a:hover{color:#06f}#frame{display:grid;place-items:center;min-height:0;min-width:0}img{width:100%;height:100%;object-fit:contain;min-height:0;min-width:0}
@media(max-width:850px){body{display:flex;flex-direction:column}nav{display:flex;align-items:center;gap:6px;white-space:nowrap;padding:10px}p,span{display:none}main{flex:1;padding:10px}strong{font-size:14px}nav a:nth-of-type(13){margin:0;border:0}}
</style>
<nav><h1>Кинетра</h1><p>3D-вид · REVISION</p>
'@ + ($links -join "`n") + @'
</nav>
<main><header><strong></strong><button aria-label="Предыдущий кадр">←</button><button aria-label="Следующий кадр">→</button><a id="open">Открыть PNG</a></header><a id="frame"><img alt=""></a></main>
<script>
const links=[...document.querySelectorAll('nav a')],img=document.querySelector('img')
let index=0
function show(n){
 index=(n+links.length)%links.length
 links.forEach((a,i)=>a.classList.toggle('active',i===index))
 const item=links[index]
 img.src=item.href
 document.querySelector('#frame').href=document.querySelector('#open').href=item.href
 document.querySelector('strong').textContent=img.alt=item.lastChild.textContent
 item.scrollIntoView({block:'nearest',inline:'nearest'})
}
links.forEach((a,i)=>a.onclick=e=>{e.preventDefault();show(i)})
document.querySelectorAll('button').forEach((b,i)=>b.onclick=()=>show(index+2*i-1))
onkeydown=e=>{if(e.key==='ArrowRight')show(index+1);if(e.key==='ArrowLeft')show(index-1)}
show(Math.max(0,links.findIndex(a=>a.getAttribute('href')===location.hash.slice(1))))
</script></html>
'@
    $page.Replace('REVISION',$revision) | Set-Content -Encoding utf8 -LiteralPath (Join-Path $Destination 'index.html')
} finally { Pop-Location }
