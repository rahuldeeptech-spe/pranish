$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
if (-not (Test-Path (Join-Path $root 'compiler\Cargo.toml'))) {
  Write-Error 'Run this script from inside the Pranish repository.'
  exit 1
}

$missing = @()
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
  $missing += 'Missing: Rust (cargo). Install from https://rustup.rs or run: winget install Rustlang.Rustup'
}

$hasCc = $false
if ($env:CC -and $env:CC.Trim() -ne '') {
  $ccTrim = $env:CC.Trim()
  $ccProg = ($ccTrim -split '\s+')[0]
  if ((Test-Path $ccTrim -PathType Leaf) -or (Get-Command $ccProg -ErrorAction SilentlyContinue)) {
    $hasCc = $true
  } else {
    $missing += "Missing: CC is set to '$ccTrim', but it was not found."
  }
} else {
  foreach ($c in @('gcc', 'clang', 'zig', 'cc')) {
    if (Get-Command $c -ErrorAction SilentlyContinue) {
      $hasCc = $true
      break
    }
  }
  if (-not $hasCc) {
    $missing += 'Missing: C compiler (gcc, clang, or zig). Install MinGW-w64 (winget install BrechtSanders.WinLibs.POSIX.UCRT) or Zig (winget install zig.zig)'
  }
}

if ($missing.Count -gt 0) {
  foreach ($m in $missing) { Write-Host $m -ForegroundColor Red }
  exit 1
}

Push-Location (Join-Path $root 'compiler')
try {
  & cargo build --release
  if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
  Pop-Location
}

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
Copy-Item -Force (Join-Path $root 'compiler\target\release\pranish.exe') $target

try {
  $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
  $parts = @()
  if ($userPath) { $parts = $userPath -split ';' | Where-Object { $_ -ne '' } }
  if ($parts -notcontains $dest) {
    [Environment]::SetEnvironmentVariable('Path', (($parts + $dest) -join ';'), 'User')
    Write-Output "Added $dest to your user PATH. Open a new terminal to use pranish."
  }
} catch {
  Write-Output "Add $dest to your PATH to run pranish from anywhere."
}

& $target --version
Write-Output "Installed to $target"
