# ErsatzRS dev entry point (Windows / PowerShell 7+). See BUILD.md.
#
# Usage:
#   .\run.ps1           # alias for `dev`
#   .\run.ps1 dev       # build scanner companion + cargo leptos watch
#   .\run.ps1 check     # fast inner-loop type-check
#   .\run.ps1 test      # focused/local Rust tests through cargo-nextest
#   .\run.ps1 test-closeout # workspace nextest run plus Cargo doctests
#   .\run.ps1 build     # one-shot build + run (CI parity)
#   .\run.ps1 serve     # rebuild once and serve (no watch loop)
#   .\run.ps1 seed      # apply migrations + seed admin fixture data
#   .\run.ps1 log       # tail ersatzrs.log

# Leave Cargo's options in $args. Advanced parameter binding consumes -p.
param(
    [ValidateSet('dev', 'check', 'test', 'test-closeout', 'build', 'serve', 'seed', 'log')]
    [string]$Command = 'dev'
)

$ErrorActionPreference = 'Stop'
$CommandArgs = [string[]]$args

function Resolve-FfmpegTool([string]$Name) {
    if ((Split-Path $Name) -and (Test-Path -LiteralPath $Name -PathType Leaf)) {
        return (Resolve-Path -LiteralPath $Name).ProviderPath
    }
    # Accept both bare executable names and paths that omit the .exe suffix.
    return (Get-Command -CommandType Application -Name $Name | Select-Object -First 1).Source
}

# Match scripts/test-ffmpeg.sh before starting the server or Rust tests.
function Set-TestFfmpeg {
    $ffmpeg = $env:ErsatzRS_FFMPEG__PATH ?? $env:FFMPEG_PATH
    $ffprobe = $env:ErsatzRS_FFPROBE__PATH ?? $env:FFPROBE_PATH ?? $env:ERSATZRS_FFPROBE
    $testing = $Command -in 'test', 'test-closeout'
    $managed = -not ($ffmpeg -or $ffprobe -or $env:ERSATZRS_FFMPEG_DIR)
    # Ordinary server launches must retain managed updates and release pins.
    if (-not $testing -and $managed) { return }

    $ignoredOnly = ($CommandArgs -join ' ') -match '(^| )--run-ignored[ =]ignored-only( |$)'
    $mediaSelector = 'ersatzrs-scanner|ffmpeg|ffprobe|hardware_graph|local_music_video|local_scan|local_television|playback|teletext|drawvg'
    $requireMedia = $Command -eq 'test' -and $ignoredOnly -and ($CommandArgs -match $mediaSelector)

    if ($ffmpeg -or $ffprobe) {
        if ($ffmpeg) { $ffmpeg = Resolve-FfmpegTool $ffmpeg }
        if ($ffprobe) { $ffprobe = Resolve-FfmpegTool $ffprobe }
        if (-not $ffmpeg) { $ffmpeg = Join-Path (Split-Path $ffprobe) 'ffmpeg.exe' }
        if (-not $ffprobe) { $ffprobe = Join-Path (Split-Path $ffmpeg) 'ffprobe.exe' }
    } else {
        $state = $env:ERSATZRS_APP_STATE_DIR ?? (Join-Path $HOME '.ersatzrs')
        $root = $env:ERSATZRS_FFMPEG_DIR ?? (Join-Path $state 'ffmpeg\current')
        $bin = Join-Path $root 'bin'
        $ffmpeg = Join-Path $bin 'ffmpeg.exe'
        $ffprobe = Join-Path $bin 'ffprobe.exe'
    }

    $build = $null
    foreach ($tool in $ffmpeg, $ffprobe) {
        if (-not $managed) {
            if (-not (Test-Path -LiteralPath $tool -PathType Leaf)) { throw "Missing tool at $tool" }
            continue
        }
        $name = [IO.Path]::GetFileNameWithoutExtension($tool)
        if (-not (Test-Path -LiteralPath $tool -PathType Leaf) -or
            @(& $tool -version)[0] -notmatch "^$name version (n?9\.1([.-]\S+)?)(\s|$)" -or
            $LASTEXITCODE -ne 0 -or ($build -and $build -ne $Matches[1])) {
            if ($requireMedia) {
                throw "Managed ErsatzRS-FFmpeg 9.1 unavailable at $bin. Provision it or set ERSATZRS_FFMPEG_DIR."
            }
            return
        }
        $build = $Matches[1]
    }
    $ffmpeg = (Resolve-Path -LiteralPath $ffmpeg).ProviderPath
    $ffprobe = (Resolve-Path -LiteralPath $ffprobe).ProviderPath
    $env:PATH = "$(Split-Path $ffmpeg);$env:PATH"
    # Runtime acquisition tests must not inherit synthetic application overrides.
    if (-not $testing -or $requireMedia) {
        $env:ErsatzRS_FFMPEG__PATH = $env:FFMPEG_PATH = $ffmpeg
        $env:ErsatzRS_FFPROBE__PATH = $env:FFPROBE_PATH = $ffprobe
    }
    if ($requireMedia) { $env:ERSATZRS_FFPROBE = $ffprobe }
    $env:ERSATZRS_FFMPEG ??= $ffmpeg
    $env:ERSATZRS_NEXT_TEST_FFMPEG ??= $ffmpeg
    $env:ERSATZRS_NEXT_TEST_FFPROBE ??= $ffprobe
}

function Resolve-TargetDir {
    if ($env:CARGO_TARGET_DIR) { return $env:CARGO_TARGET_DIR }

    $configPath = '.cargo/config.toml'
    if (Test-Path $configPath) {
        $inBuild = $false
        foreach ($line in Get-Content $configPath) {
            if ($line -match '^\s*\[') {
                $inBuild = $line -match '^\s*\[build\]'
                continue
            }
            if ($inBuild -and $line -match '^\s*target-dir\s*=\s*[''"]?([^''"]+)[''"]?\s*$') {
                return $Matches[1].Trim()
            }
        }
    }

    return 'target'
}

function Test-TargetSize {
    $targetDir = Resolve-TargetDir
    if (-not (Test-Path $targetDir)) { return }

    $thresholdGiB = if ($env:ERSATZRS_TARGET_CLEAN_THRESHOLD_GIB) {
        [double]$env:ERSATZRS_TARGET_CLEAN_THRESHOLD_GIB
    } else {
        40
    }
    $thresholdBytes = $thresholdGiB * 1GB
    $sizeBytes = (Get-ChildItem -LiteralPath $targetDir -Recurse -Force -ErrorAction SilentlyContinue |
        Measure-Object -Property Length -Sum).Sum
    if ($null -eq $sizeBytes) { return }

    if ($sizeBytes -ge $thresholdBytes) {
        $sizeGiB = [math]::Round($sizeBytes / 1GB, 1)
        Write-Warning "$targetDir is $sizeGiB GiB; run 'cargo clean' before continuing large builds (threshold: $thresholdGiB GiB)"
    }
}

# A directly invoked .ps1 shares its caller's process environment.
$originalLocation = Get-Location
$original = @{}
foreach ($name in 'PATH', 'ErsatzRS_FFMPEG__PATH', 'ErsatzRS_FFPROBE__PATH',
         'FFMPEG_PATH', 'FFPROBE_PATH', 'ERSATZRS_FFMPEG', 'ERSATZRS_FFPROBE',
         'ERSATZRS_NEXT_TEST_FFMPEG', 'ERSATZRS_NEXT_TEST_FFPROBE') {
    $original[$name] = [Environment]::GetEnvironmentVariable($name)
}
try {
    if ($Command -in 'dev', 'build', 'serve', 'test', 'test-closeout') {
        Set-TestFfmpeg
    }
    Set-Location -LiteralPath $PSScriptRoot
    switch ($Command) {
        'dev' {
            Test-TargetSize
            Set-Location -Path 'crates/ersatzrs-web'
            cargo build --package ersatzrs-scanner --bin ersatzrs-scanner
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
            cargo leptos watch
            exit $LASTEXITCODE
        }
        'check' {
            Test-TargetSize
            if ($CommandArgs.Count -eq 0) {
                $CommandArgs = @('--workspace')
            }
            cargo check @CommandArgs
            exit $LASTEXITCODE
        }
        'test' {
            Test-TargetSize
            if ($CommandArgs.Count -eq 0) {
                Write-Error 'usage: .\run.ps1 test -p <crate> [nextest args or test filter]'
                exit 2
            }
            if (-not (Get-Command cargo-nextest -ErrorAction SilentlyContinue)) {
                Write-Error 'cargo-nextest is required; see BUILD.md installation instructions'
                exit 1
            }
            cargo nextest run @CommandArgs
            exit $LASTEXITCODE
        }
        'test-closeout' {
            Test-TargetSize
            if ($CommandArgs.Count -eq 1 -and $CommandArgs[0] -eq '--doctests-only') {
                Write-Host 'Running only the workspace doctest component; unit/integration evidence is separate.'
                cargo test --workspace --doc
                exit $LASTEXITCODE
            }
            if ($CommandArgs.Count -ne 0) {
                Write-Error 'usage: .\run.ps1 test-closeout [--doctests-only]'
                exit 2
            }
            if (-not (Get-Command cargo-nextest -ErrorAction SilentlyContinue)) {
                Write-Error 'cargo-nextest is required; see BUILD.md installation instructions'
                exit 1
            }
            cargo nextest run --workspace
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
            cargo test --workspace --doc
            exit $LASTEXITCODE
        }
        'build' {
            Test-TargetSize
            Push-Location 'crates/ersatzrs-web'
            try {
                cargo build --package ersatzrs-scanner --bin ersatzrs-scanner
                if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
                cargo leptos build
                if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
            } finally {
                Pop-Location
            }
            cargo run --bin ersatzrs-web 2>&1 | Tee-Object -FilePath 'ersatzrs.log'
            exit $LASTEXITCODE
        }
        'serve' {
            Test-TargetSize
            Set-Location -Path 'crates/ersatzrs-web'
            cargo build --package ersatzrs-scanner --bin ersatzrs-scanner
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
            cargo leptos serve
            exit $LASTEXITCODE
        }
        'seed' {
            $dbPath = if ($env:ERSATZRS_DB_PATH) {
                $env:ERSATZRS_DB_PATH
            } else {
                Join-Path $HOME '.ersatzrs\ErsatzRS.db'
            }
            $fixture = if ($env:ERSATZRS_SEED_FIXTURE) {
                $env:ERSATZRS_SEED_FIXTURE
            } else {
                'tests/fixtures/seed_admin.sql'
            }
            if (-not (Test-Path $fixture)) {
                Write-Error "seed fixture not found: $fixture"
                exit 1
            }
            $dbDir = Split-Path -Parent $dbPath
            if ($dbDir -and -not (Test-Path $dbDir)) {
                New-Item -ItemType Directory -Path $dbDir -Force | Out-Null
            }
            Get-Content -Path $fixture -Raw | sqlite3 $dbPath
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
            Write-Host "seeded $dbPath from $fixture"
        }
        'log' {
            Get-Content -Path 'ersatzrs.log' -Wait -Tail 200
        }
    }
} finally {
    foreach ($name in $original.Keys) {
        Set-Item -LiteralPath "Env:$name" -Value $original[$name]
    }
    Set-Location -LiteralPath $originalLocation.Path
}
