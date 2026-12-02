[CmdletBinding()]
param([string]$MacArchive)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$executable = Get-Item -LiteralPath (Join-Path $root 'target/release/sect-forge.exe')
$cli = Join-Path $root 'target/release/sect-forge-cli.exe'
$version = [regex]::Match((& $cli --version), '^sect-forge (\d+\.\d+\.\d+)$')
if ($LASTEXITCODE -ne 0 -or !$version.Success) {
    throw 'Build the release binaries before generating the update manifest.'
}
$tag = "v$($version.Groups[1].Value)"
$files = @($executable)
if ($MacArchive) {
    $archive = Get-Item -LiteralPath $MacArchive
    if ($archive.Name -ne 'Sect-Forge-macOS-arm64.zip') {
        throw 'Pass the published Apple Silicon archive, Sect-Forge-macOS-arm64.zip.'
    }
    $files += $archive
}
$assets = foreach ($file in $files) {
    $checksum = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    @{ name = $file.Name; size = $file.Length; digest = "sha256:$checksum" }
}
$manifest = @{
    tag_name = $tag
    assets = @($assets)
} | ConvertTo-Json -Depth 4
$path = Join-Path $executable.DirectoryName 'sect-forge-update.json'
[IO.File]::WriteAllText($path, $manifest)
Write-Output $path
