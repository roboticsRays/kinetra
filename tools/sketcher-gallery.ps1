# Pack the full-resolution egui captures and test descriptions into one offline HTML file.
param(
    [Parameter(Mandatory)][string]$Frames,
    [string]$Destination = 'output/sketcher-qa-preview5.html'
)
$ErrorActionPreference = 'Stop'
$source = Resolve-Path -LiteralPath $Frames
$report = Join-Path $PSScriptRoot '../docs/sketcher-manual-preview5.md'
$cases = @(Get-Content -LiteralPath $report -Encoding UTF8 | Where-Object { $_ -match '^\| SK-\d\d · [^|]+\|[^|]+\|[^|]+\|[^|]+\|$' })
if ($cases.Count -ne 22) { throw 'Expected 22 audit cases' }
$path = [IO.Path]::GetFullPath($Destination)
$stream = [IO.File]::Open($path, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
$writer = [IO.StreamWriter]::new($stream, [Text.UTF8Encoding]::new($false))
try {
    $writer.WriteLine(@'
<!doctype html>
<html lang="ru"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Кинетра · 22 сценария скетчера</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#f2f5fa;color:#172c48;font:16px/1.5 system-ui,sans-serif}
main{max-width:1700px;margin:auto;padding:2vw}header{max-width:930px}h1{font-size:clamp(24px,3vw,40px);margin:0}
small{color:#435978}nav{display:flex;flex-wrap:wrap;gap:6px;position:sticky;top:0;padding:12px 0;background:#f2f5fa;z-index:1}
a{padding:4px 10px;color:#114ea5;background:white;border-radius:6px;text-decoration:none}
article{background:white;border-radius:14px;padding:20px;margin:12px 0 24px;scroll-margin-top:135px}h2{font-size:18px;font-weight:500;margin:0 0 16px}
strong{color:#124eb2;margin-right:10px}.grid{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:16px}
figure{margin:0}figcaption{font-size:13px;font-weight:600;margin-bottom:6px}
button{background:white;cursor:zoom-in;border:1px solid #d5deed;padding:0;width:100%;display:block}
img{width:100%;display:block}figure p{font-size:15px;margin:12px 0 0}
dialog{border:none;border-radius:12px;width:97vw;max-width:97vw;max-height:97vh;padding:0}
dialog::backdrop{background:#102340d9}dialog img{cursor:zoom-in}dialog img.native{width:auto;cursor:zoom-out}
dialog button{position:sticky;top:0;cursor:pointer;background:#153769;color:white;padding:10px;font-size:15px;left:0}
@media(max-width:850px){.grid{grid-template-columns:1fr}nav{position:static}article{padding:12px}}
</style>
<main><header><small>Кинетра 0.8.0 Preview 5 · 17 декабря 2026</small>
<h1>22 сценария скетчера</h1>
<p>Под кадрами приведены результаты интерактивной проверки в окне приложения через Computer Use при 96, 144 и 192 dpi. Проверки проводились по мере исправлений. Отдельный повтор с Esc выполнен при 150 %.</p>
<p>Иллюстрации показывают начальные состояния 66 автоматических тестовых кадров egui. Размер окна и момент действия могут отличаться от проверки в Windows. Нажмите на кадр, чтобы увеличить его, и ещё раз для исходного размера.</p></header>
<nav aria-label="Пункты аудита">
'@)
    foreach ($case in $cases) {
        $id = $case.Split('|')[1].Trim().Substring(0,5)
        $writer.WriteLine("<a href='#$id'>$id</a>")
    }
    $writer.WriteLine('</nav>')
    foreach ($case in $cases) {
        $values = $case.Split('|')
        $title = $values[1].Trim() -split ' · ',2
        $id = $title[0]
        $body = [Net.WebUtility]::HtmlEncode($title[1])
        $column = 2
        $writer.WriteLine("<article id='$id'><h2><strong>$id</strong> $body</h2><div class='grid'>")
        foreach ($scale in 100,150,200) {
            $png = Join-Path $source "$($id.ToLowerInvariant())-$scale.png"
            $bytes = [IO.File]::ReadAllBytes($png)
            $width = [Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($bytes,16))
            $height = [Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($bytes,20))
            $label = "$id · $scale % · $width × $height"
            $writer.Write("<figure><figcaption>$label</figcaption><button><img loading='lazy' alt='$label' src='data:image/png;base64,")
            $writer.Write([Convert]::ToBase64String($bytes))
            $result = [Net.WebUtility]::HtmlEncode($values[$column].Trim())
            $column++
            $writer.WriteLine("'></button><p><strong>Windows $scale %</strong> $result</p></figure>")
        }
        $writer.WriteLine("</div></article>")
    }
    $writer.WriteLine(@'
</main>
<dialog><button type="button">Закрыть · Esc</button><img alt=""></dialog>
<script>
const box=document.querySelector('dialog'), full=box.querySelector('img')
for (const b of document.querySelectorAll('figure button')) b.onclick=()=>{
 const img=b.firstElementChild
 full.src=img.src
 full.alt=img.alt
 full.className=''
 box.querySelector('button').textContent=img.alt+'   ·   Закрыть (Esc)'
 box.showModal()
 box.scrollTo(0,0)
}
box.querySelector('button').onclick=()=>box.close()
full.onclick=()=>full.classList.toggle('native')
</script></html>
'@)
} finally {
    $writer.Dispose()
}
Get-Item -LiteralPath $path | Select-Object Name,Length
