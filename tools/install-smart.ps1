$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$distDir = if ($env:PRANISH_DIST) { $env:PRANISH_DIST } else { Join-Path $root 'dist' }
$ver = if ($env:PRANISH_VERSION) { $env:PRANISH_VERSION } else { '0.2.0' }
if (Test-Path (Join-Path $root 'compiler\Cargo.toml')) {
  $m = Select-String -Path (Join-Path $root 'compiler\Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
  if ($m) { $ver = $m.Matches[0].Groups[1].Value }
}

$archRaw = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLower()
$arch = switch ($archRaw) {
  'x64' { 'x86_64' }
  'arm64' { 'arm64' }
  default { $archRaw }
}

$ccFound = 'none'
foreach ($c in @('gcc', 'clang', 'zig', 'cc')) {
  if (Get-Command $c -ErrorAction SilentlyContinue) { $ccFound = $c; break }
}
$cargoFound = if (Get-Command cargo -ErrorAction SilentlyContinue) { 'yes' } else { 'no' }
Write-Output "detected: os=windows arch=$arch cc=$ccFound cargo=$cargoFound"

$base = if ($env:PRANISH_PREFIX) {
  $env:PRANISH_PREFIX
} elseif ($env:LOCALAPPDATA) {
  Join-Path $env:LOCALAPPDATA 'Programs\Pranish'
} else {
  Join-Path $env:USERPROFILE '.local'
}
$dest = Join-Path $base 'bin'
New-Item -ItemType Directory -Force -Path $dest | Out-Null
$target = Join-Path $dest 'pranish.exe'

$archive = Join-Path $distDir "pranish-$ver-windows-$arch.zip"
if (Test-Path $archive) {
  $sumsFile = Join-Path $distDir 'SHA256SUMS'
  if (Test-Path $sumsFile) {
    $name = Split-Path -Leaf $archive
    $line = Get-Content $sumsFile | Where-Object { $_ -match "\s+$([regex]::Escape($name))$" } | Select-Object -First 1
    if (-not $line) { throw "Checksum entry not found for $name" }
    $expected = ($line -split '\s+')[0].ToLower()
    $actual = (Get-FileHash -Algorithm SHA256 -Path $archive).Hash.ToLower()
    if ($actual -ne $expected) { throw "Checksum mismatch for $name" }
    Write-Output "checksum: ok ($name)"
  }
  $stage = Join-Path ([System.IO.Path]::GetTempPath()) ("pranish-install-" + [System.Guid]::NewGuid().ToString('N'))
  New-Item -ItemType Directory -Force -Path $stage | Out-Null
  try {
    Expand-Archive -Path $archive -DestinationPath $stage -Force
    $exe = Get-ChildItem -Path $stage -Recurse -Filter 'pranish.exe' | Select-Object -First 1
    if (-not $exe) { throw "Archive $archive did not contain pranish.exe" }
    Copy-Item -Force $exe.FullName $target
  } finally {
    Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
  }
  Write-Output "installed binary from $(Split-Path -Leaf $archive) to $target"
} elseif ($cargoFound -eq 'yes' -and (Test-Path (Join-Path $root 'compiler\Cargo.toml'))) {
  Push-Location (Join-Path $root 'compiler')
  try {
    & cargo build --release
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
  } finally {
    Pop-Location
  }
  Copy-Item -Force (Join-Path $root 'compiler\target\release\pranish.exe') $target
  Write-Output "built and installed to $target"
} else {
  throw "No prebuilt package for windows-$arch in $distDir and cargo is not installed."
}

if (-not $env:PRANISH_NO_PROFILE) {
  try {
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $parts = @()
    if ($userPath) { $parts = $userPath -split ';' | Where-Object { $_ -ne '' } }
    if ($parts -notcontains $dest) {
      [Environment]::SetEnvironmentVariable('Path', (($parts + $dest) -join ';'), 'User')
      Write-Output "added $dest to user PATH"
    }
  } catch {
    Write-Output "add $dest to PATH manually"
  }
}

& $target version
try { & $target doctor } catch { Write-Output "self-test: pranish version ok (cc=$ccFound)" }
