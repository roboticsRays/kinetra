# PowerShell 7. Build a per-user Windows installer from an already tested release.
param([Parameter(Mandatory)][string]$Build)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    $payload = (Resolve-Path -LiteralPath $Build).Path
    $app = Get-Item -LiteralPath "$payload/Kinetra.exe"
    $version = $app.VersionInfo.ProductVersion
    if ($version -notmatch '^(\d+)\.(\d+)\.(\d+)(?:-preview\.(\d+))?$') {
        throw 'Missing or invalid Kinetra version'
    }
    $numeric = '{0}.{1}.{2}.{3}' -f $Matches[1],$Matches[2],$Matches[3],[int]$Matches[4]
    $hash = (Get-FileHash $app.FullName).Hash
    if (!(Select-String -Path "$payload/SHA256SUMS.txt" -Pattern "^$hash  Kinetra\.exe$" -Quiet)) {
        throw 'Kinetra.exe does not match the release manifest'
    }
    $tools = "$PWD/tmp/installer-tools"
    $compiler = "$tools/nsis-3.13/makensis.exe"
    if (!(Test-Path -LiteralPath $compiler)) {
        New-Item -ItemType Directory -Force $tools | Out-Null
        $zip = "$tools/nsis-3.13.zip"
        Invoke-WebRequest 'https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip' -OutFile $zip
        if ((Get-FileHash $zip).Hash -ne 'BA63DFFC4410EE89193E1CB5A41989991BD77C61068DA17E3156D136B7B0B3D8') {
            throw 'Unexpected NSIS download'
        }
        Expand-Archive -LiteralPath $zip -DestinationPath $tools -Force
    }

    # Never recursively remove the installation directory or delete changed examples.
    $cleanup = [IO.Path]::GetFullPath("$tools/uninstall.nsh")
    $commands = @(
        foreach ($item in Get-ChildItem "$payload/licenses" -File) {
            'Delete "$INSTDIR\licenses\{0}"' -f $item.Name.Replace('$','$$')
        }
        'RMDir "$INSTDIR\licenses"'
        foreach ($item in Get-ChildItem "$payload/*" -Include '*.sldrcad','step-stl-block.stl','step-stl.md' -File) {
            $name = $item.Name.Replace('$','$$')
            # NSIS saves DOS timestamps rounded down to an even second.
            $time = $item.LastWriteTimeUtc.ToFileTimeUtc()
            $time -= $time % 20000000L
            'GetFileTime "$INSTDIR\{0}" $2 $3' -f $name
            'IntCmp $2 {0} 0 +3 +3' -f ($time -shr 32)
            'IntCmp $3 0x{0:x8} 0 +2 +2' -f ($time -band 0xffffffffL)
            'Delete "$INSTDIR\{0}"' -f $name
        }
    )
    $commands | Set-Content -LiteralPath $cleanup -Encoding utf8BOM
    New-Item -ItemType Directory -Force output | Out-Null
    & $compiler /V2 /INPUTCHARSET UTF8 "/DVERSION=$version" "/DNUMERIC=$numeric" "/DPAYLOAD=$payload" "/DCLEANUP=$cleanup" packaging/Kinetra.nsi
    if ($LASTEXITCODE) {throw 'NSIS failed'}
    $setup = Get-Item "output/Kinetra-Setup-$version-win64.exe"
    $sha = (Get-FileHash $setup.FullName).Hash.ToLowerInvariant()
    "$sha  $($setup.Name)" | Set-Content "$($setup.FullName).sha256" -Encoding ascii
    Write-Output $setup.FullName
} finally { Pop-Location }
