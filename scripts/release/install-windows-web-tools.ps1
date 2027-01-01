param([Parameter(Mandatory)][string]$ToolsRoot)

$ErrorActionPreference = 'Stop'
if (-not [IO.Path]::IsPathFullyQualified($ToolsRoot) -or $ToolsRoot -match '[;\r\n]') {
    throw 'Specify an absolute, dedicated Windows release tool directory.'
}
$ToolsRoot = [IO.Path]::GetFullPath($ToolsRoot)
$bin = Join-Path $ToolsRoot 'bin'

function Test-ToolVersion([string]$Executable, [string]$Expected) {
    try {
        $actual = & $Executable --version
        return $LASTEXITCODE -eq 0 -and ($actual -join "`n") -ceq $Expected
    } catch {
        return $false
    }
}

function Install-PinnedTool([string]$Package, [string]$Version, [string]$Binary) {
    $exe = Join-Path $bin "$Binary.exe"
    $stamp = Join-Path $ToolsRoot "$Binary.sha256"
    $expected = "$Package $Version"
    # Only use a trusted runner-local root. The stamp detects corruption before
    # invoking the cached executable, not an attacker controlling both files.
    if ((Test-Path -LiteralPath $exe -PathType Leaf) -and
        (Test-Path -LiteralPath $stamp -PathType Leaf) -and
        ((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -ceq
            [IO.File]::ReadAllText($stamp)) -and
        (Test-ToolVersion $exe $expected)) {
        Write-Host "Verified cached $expected"
        return
    }

    Write-Host "Installing $expected"
    cargo install $Package --version "=$Version" --locked --root $ToolsRoot --force
    if ($LASTEXITCODE -ne 0 -or -not (Test-ToolVersion $exe $expected)) {
        throw "Failed to install and verify $expected"
    }
    [IO.File]::WriteAllText($stamp, (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash)
}

Install-PinnedTool 'stylance-cli' '0.8.2' 'stylance'
Install-PinnedTool 'cargo-leptos' '0.3.6' 'cargo-leptos'

$env:PATH = "$bin;$env:PATH"
$env:ERSATZRS_WEB_TOOLS_BIN = $bin
if ($env:GITHUB_PATH) { Add-Content -LiteralPath $env:GITHUB_PATH -Value $bin -Encoding utf8 }
if ($env:GITHUB_ENV) { Add-Content -LiteralPath $env:GITHUB_ENV -Value "ERSATZRS_WEB_TOOLS_BIN=$bin" -Encoding utf8 }
