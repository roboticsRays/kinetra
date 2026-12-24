# PowerShell 7. Check the packed files without extracting or executing them.
param([Parameter(Mandatory)][string]$Archive)
$ErrorActionPreference = 'Stop'
$zipPath = Get-Item -LiteralPath $Archive
$zip = [IO.Compression.ZipFile]::OpenRead($zipPath.FullName)
try {
    $members = [Collections.Generic.Dictionary[string,object]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($entry in $zip.Entries) {
        $key = $entry.FullName.Replace('\', '/')
        if ($key.EndsWith('/')) { continue }
        if ($key -match '(^/|(^|/)\.\.?(/|$)|:|//)' -or !$members.TryAdd($key,$entry)) {
            throw "Unexpected or duplicate entry $key"
        }
    }
    $manifests = @($members.Keys | Where-Object { $_ -match '^[^/]+/SHA256SUMS\.txt$' })
    if ($manifests.Count -ne 1) { throw 'Expected a single release manifest' }
    $index = $manifests[0]
    $prefix = $index.Substring(0,$index.IndexOf('/')+1)
    foreach ($name in 'Kinetra.exe','3D.cmd','README.md','Манипулятор.sldrcad','Робот/project.sldrproj') {
        if (!$members.ContainsKey($prefix+$name)) { throw "Required file missing $name" }
    }
    $reader = [IO.StreamReader]::new($members[$index].Open())
    try { $lines = $reader.ReadToEnd() -split '\r?\n' } finally { $reader.Dispose() }
    [void]$members.Remove($index)
    $count = 0
    foreach ($line in $lines) {
        if (!$line) { continue }
        if ($line -notmatch '^([a-fA-F0-9]{64})  (.+)$') { throw 'Malformed checksum record' }
        $hash = $Matches[1]
        $path = $prefix + $Matches[2].Replace('\','/')
        if (!$members.ContainsKey($path)) { throw "Missing or duplicate path $path" }
        $stream = $members[$path].Open()
        $sha = [Security.Cryptography.SHA256]::Create()
        try {
            $actual = [Convert]::ToHexString($sha.ComputeHash($stream))
        } finally {
            $stream.Dispose()
            $sha.Dispose()
        }
        if ($actual -ne $hash) { throw "File checksum mismatch $path" }
        [void]$members.Remove($path)
        $count++
    }
    if ($members.Count) { throw "Unlisted file $(($members.Keys | Select-Object -First 1))" }
    [pscustomobject]@{Archive=$zipPath.Name; VerifiedFiles=$count; SHA256=(Get-FileHash -LiteralPath $zipPath.FullName).Hash}
} finally {
    $zip.Dispose()
}
