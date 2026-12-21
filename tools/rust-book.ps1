# PowerShell 7
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    $files = @(Get-Item docs/rust-plan.md) + @(Get-ChildItem docs/[0-9][0-9]-*.md | Sort-Object Name)
    if ($files.Count -ne 13) { throw 'Expected 13 chapters' }
    $links = @()
    $chapters = @()
    foreach ($file in $files) {
        $id = $file.BaseName
        $title = (Get-Content $file.FullName -TotalCount 1).Substring(2)
        $links += "<a href='#$id'>$title</a>"
        $body = (ConvertFrom-Markdown -Path $file.FullName).Html -replace ' id="[^"]+"',''
        $body = $body -replace 'href="(\d\d-[a-z-]+)\.md"', 'href="#$1"'
        $body = $body -replace 'href="(?!https://|#|\.\./)', 'href="../docs/'
        $chapters += "<article id='$id'>$body</article>"
    }
    @"
<!doctype html><html lang="ru"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Кинетра · План разработки на Rust</title>
<style>
*{box-sizing:border-box}body{margin:0;color:#172e42;background:#f2f5f7;font:17px/1.58 system-ui}
nav{position:fixed;inset:0 auto 0 0;width:295px;background:#102d40;padding:24px;overflow:auto;color:white}
nav a{display:block;font-size:14px;color:#c9e6ef;text-decoration:none;padding:9px 0;border-bottom:1px solid #335062}
nav a:hover,nav a.active{color:#69edd3}nav strong{font-size:25px}main{margin-left:295px;padding:3vw}
article{max-width:1070px;background:white;margin:0 auto 32px;padding:4vw;border-top:5px solid #08786d;overflow-wrap:anywhere}
h1,h2,h3{line-height:1.18}h1{font-size:2em}h2{margin-top:2em;color:#075e61}a{color:#006977}
table{width:100%;border-collapse:collapse;font-size:.88em}td,th{padding:9px;text-align:left;border:1px solid #d6e0e6;vertical-align:top}
th{background:#193e52;color:white}tr:nth-child(even){background:#f1f7f7}code{font-size:.9em}pre{padding:16px;overflow:auto;background:#edf4f6}
blockquote{border-left:4px solid #099687;margin:1em 0;padding:1px 18px;background:#effaf8}hr{border:0;border-top:1px solid #cfdee3;margin:40px 0}
@media(max-width:900px){nav{position:static;width:auto}main{margin:0}article{overflow:auto}table{min-width:560px}}
@media print{nav{display:none}main,article{margin:0;padding:0}article{break-before:page}body{font-size:10pt}pre{white-space:pre-wrap}tr{break-inside:avoid}h2,h3{break-after:avoid}}
</style>
<nav><strong>Кинетра</strong><p>Rust · 15.12.2026</p>$($links -join [Environment]::NewLine)</nav>
<main>$($chapters -join [Environment]::NewLine)</main>
<script>const nav=[...document.querySelectorAll('nav a')];function mark(){let i=0;nav.forEach((a,j)=>{if(document.querySelector(a.hash).getBoundingClientRect().top<innerHeight*.35)i=j});nav.forEach((a,j)=>a.classList.toggle('active',i===j))}addEventListener('scroll',mark);mark()</script></html>
"@ | Set-Content output/Kinetra-Rust.html -Encoding utf8
} finally { Pop-Location }
