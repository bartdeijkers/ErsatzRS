param([Parameter(Mandatory)][string]$Tag)

$ErrorActionPreference = 'Stop'
if ($Tag -notmatch '^v[0-9]+\.[0-9]+\.[0-9]+-beta(?:\.[A-Za-z0-9.+-]+)?$') {
    throw 'Expected a Windows beta archive name'
}
$stage = "ersatzrs-$tag-win-x64"
$archive = "$stage.zip"
if ((Test-Path -LiteralPath $stage) -or (Test-Path -LiteralPath $archive)) {
    throw 'Expected a clean Windows archive staging directory'
}
New-Item -ItemType Directory $stage | Out-Null
$bin = Join-Path $env:CARGO_TARGET_DIR 'x86_64-pc-windows-msvc/release'
Copy-Item "$bin/ersatzrs-web.exe" $stage
Copy-Item "$bin/ersatzrs-scanner.exe" $stage
Copy-Item "$bin/ersatzrs-healthcheck.exe" $stage
Copy-Item "$bin/ersatzrs-launcher.exe" "$stage/ErsatzRS.exe"
Copy-Item -Recurse "$env:CARGO_TARGET_DIR/site" "$stage/site"
Copy-Item -Recurse assets "$stage/assets"
python scripts/release/verify-official-addons.py --package-root "$stage"
if ($LASTEXITCODE -ne 0) { throw 'Official add-on bundle verification failed' }
Copy-Item LICENSE, README.md $stage
$css = Get-Item "$stage/site/bundle.css" -ErrorAction Stop
if ($css.Length -eq 0) {
  throw 'release archive must contain a non-empty site/bundle.css'
}
if (-not (Test-Path "$stage/site/pkg/ersatzrs-web.js") -or -not (Test-Path "$stage/site/pkg/ersatzrs-web.wasm")) {
  throw 'release archive must contain Leptos JavaScript and WASM assets under site/pkg'
}
if (-not (Test-Path "$stage/site/fonts")) {
  throw 'release archive must stage merged public assets (fonts, images, css) under site/'
}
if (Test-Path "$stage/public") {
  throw 'release archive must not ship a separate public/ folder; admin-UI assets belong under site/'
}
if (Get-ChildItem -Path $stage -Recurse -File -Include 'ffmpeg*', 'ffprobe*' | Select-Object -First 1) {
  throw 'release archives must not bundle ffmpeg or ffprobe'
}
$launcher = Get-Item "$stage/ErsatzRS.exe" -ErrorAction Stop
if ($launcher.Length -eq 0) {
  throw 'Windows release archive must contain a non-empty ErsatzRS.exe startup launcher'
}
python scripts/release/stage-next.py --rid win-x64 --output "$stage/next"
if ($LASTEXITCODE -ne 0) { throw 'Next runtime staging failed' }
Get-ChildItem -LiteralPath "$stage/next" -File -Force |
  Where-Object { $_.Name -cnotin @('LICENSE', 'origin.json') } |
  Move-Item -Destination $stage -ErrorAction Stop
Compress-Archive -Path $stage -DestinationPath $archive
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::OpenRead((Resolve-Path $archive))
try {
  $launcherEntry = $zip.Entries | Where-Object { $_.FullName.Replace('\', '/') -eq "$stage/ErsatzRS.exe" } | Select-Object -First 1
  if ($null -eq $launcherEntry -or $launcherEntry.Length -eq 0) {
    throw 'Windows zip must contain the non-empty ErsatzRS.exe startup launcher at its package root'
  }
} finally {
  $zip.Dispose()
}
"ARCHIVE_PATH=$archive" | Out-File -FilePath $env:GITHUB_ENV -Encoding utf8 -Append
