# Offline test of the actual installer. Shadow Cargo and both executable paths.
$ErrorActionPreference = 'Stop'
$installer = Join-Path $PSScriptRoot 'install-windows-web-tools.ps1'
$root = [IO.Directory]::CreateTempSubdirectory('release tools ').FullName
$bin = Join-Path $root 'bin'
$stylance = Join-Path $bin 'stylance.exe'
$leptos = Join-Path $bin 'cargo-leptos.exe'
$original = $env:PATH, $env:GITHUB_PATH, $env:GITHUB_ENV, $env:ERSATZRS_WEB_TOOLS_BIN
$installs = [Collections.Generic.List[string]]::new()
$state = @{ Fail = $false; Versions = 0; WrongVersion = $false }

function cargo {
    $package = $args[1]
    $version = @{ 'stylance-cli' = '=0.8.2'; 'cargo-leptos' = '=0.3.6' }[$package]
    if (-not $version -or ($args -join '|') -cne "install|$package|--version|$version|--locked|--root|$root|--force") {
        throw 'Unexpected installation command'
    }
    $installs.Add($package)
    if ($state.Fail) { $global:LASTEXITCODE = 1; return }
    $file = if ($package -eq 'stylance-cli') { $stylance } else { $leptos }
    Set-Content -LiteralPath $file -Value $version
    $global:LASTEXITCODE = 0
}

try {
    $env:GITHUB_PATH = Join-Path $root 'path.txt'
    $env:GITHUB_ENV = Join-Path $root 'env.txt'
    [void][IO.Directory]::CreateDirectory($bin)
    Set-Item -Path "function:$stylance" -Value {
        $state.Versions++
        $global:LASTEXITCODE = 0
        if ($state.WrongVersion) { return 'stylance-cli 0.8.1' }
        return 'stylance-cli 0.8.2'
    }
    Set-Item -Path "function:$leptos" -Value {
        $state.Versions++
        $global:LASTEXITCODE = 0
        return 'cargo-leptos 0.3.6'
    }
    & $installer -ToolsRoot $root
    if (($installs -join ',') -ne 'stylance-cli,cargo-leptos' -or
        $env:PATH.Split(';')[0] -ne $bin -or $env:ERSATZRS_WEB_TOOLS_BIN -ne $bin -or
        (Get-Content -LiteralPath $env:GITHUB_PATH) -ne $bin -or
        (Get-Content -LiteralPath $env:GITHUB_ENV) -ne "ERSATZRS_WEB_TOOLS_BIN=$bin") {
        throw 'Cold installation or PATH export failed'
    }
    & $installer -ToolsRoot $root
    if ($installs.Count -ne 2 -or $state.Versions -ne 4) { throw 'Warm verification failed' }

    Set-Content -LiteralPath $leptos -Value 'corrupt'
    & $installer -ToolsRoot $root
    if ($installs.Count -ne 3 -or $installs[2] -ne 'cargo-leptos' -or $state.Versions -ne 6) {
        throw 'The corrupted executable must be replaced before its first invocation'
    }
    $state.WrongVersion = $true
    foreach ($failure in @($false, $true)) {
        $state.Fail = $failure
        try {
            & $installer -ToolsRoot $root
            throw 'Unexpected success'
        } catch {
            if ($_.Exception.Message -ne 'Failed to install and verify stylance-cli 0.8.2') { throw }
        }
    }
    if ($installs.Count -ne 5) { throw 'A version mismatch must force a reinstall' }
    Write-Host 'Windows web tool installation and verification passed'
} finally {
    $env:PATH, $env:GITHUB_PATH, $env:GITHUB_ENV, $env:ERSATZRS_WEB_TOOLS_BIN = $original
    if ((Resolve-Path -LiteralPath $root).ProviderPath -eq $root -and
        [IO.Path]::GetDirectoryName($root) -eq [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetTempPath())) {
        Remove-Item -LiteralPath $root -Recurse -Force
    }
}
exit 0
