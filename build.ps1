# Builds all parts and collects them in dist\.
#   .\build.ps1                      build into .\target
#   .\build.ps1 -TargetDir X -Jobs 4
param(
    [string]$TargetDir,
    [int]$Jobs = 0
)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
if (-not $TargetDir) { $TargetDir = Join-Path $root 'target' }
$dist = Join-Path $root 'dist'

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw 'cargo was not found. Install Rust from https://rustup.rs first.' }

# Use the linker that comes with the GNU toolchain: another gcc on the PATH can get in the way.
$sysroot = & rustc +stable-x86_64-pc-windows-gnu --print sysroot
if ($LASTEXITCODE -ne 0) { throw 'Missing toolchain. Run: rustup toolchain install stable-x86_64-pc-windows-gnu' }
$gcc = Join-Path $sysroot 'lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained\x86_64-w64-mingw32-gcc.exe'
if (Test-Path -LiteralPath $gcc) { $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $gcc }

# Programs carry source file paths in their error messages: keep the folders of this PC out of them.
# (The last matching rule wins, so the general one comes first.)
$prefixes = [ordered]@{}
$prefixes[$env:USERPROFILE] = 'home'
if ($env:CARGO_HOME) { $prefixes[$env:CARGO_HOME] = 'cargo' }
if ($env:RUSTUP_HOME) { $prefixes[$env:RUSTUP_HOME] = 'rustup' }
$prefixes[$root] = 'danios'
# (a folder with an apostrophe cannot be written this way and is left as it is)
$remap = ($prefixes.Keys | Where-Object { $_ -and -not $_.Contains("'") } | ForEach-Object { "'--remap-path-prefix=$($_)=$($prefixes[$_])'" }) -join ','
$flags = "target.x86_64-pc-windows-gnu.rustflags=[$remap]"   # added to the flags in .cargo\config.toml

$parts = @(
    @{ Dir = 'desktop';     Out = 'dani-mixer.exe'; As = 'DaniMixer.exe' },
    @{ Dir = 'desktop\bar'; Out = 'danibar.dll';    As = 'danibar.dll' },
    @{ Dir = 'tasks';       Out = 'dani-tasks.exe'; As = 'DaniTasks.exe' },
    # last: it takes the SHA-256 of everything that is in dist\ by then
    @{ Dir = 'launcher';    Out = 'danios.exe';     As = 'DaniOS.exe' }
)

New-Item -ItemType Directory -Force $dist | Out-Null
foreach ($folder in 'back-to-normal', 'browser-boost') {
    $to = Join-Path $dist $folder
    New-Item -ItemType Directory -Force $to | Out-Null
    Copy-Item -Path (Join-Path $root "$folder\*") -Destination $to -Force
}
foreach ($p in $parts) {
    $target = Join-Path $TargetDir (Split-Path $p.Dir -Leaf)
    $cargo = @('build', '--release', '--target-dir', $target, '--config', $flags)
    if ($Jobs -gt 0) { $cargo += @('-j', "$Jobs") }
    Write-Host "== building $($p.Dir)"
    # from inside the folder, so that its .cargo\config.toml and toolchain file are used
    Push-Location (Join-Path $root $p.Dir)
    try { & cargo @cargo; $code = $LASTEXITCODE } finally { Pop-Location }
    if ($code -ne 0) { throw "Build failed in $($p.Dir)" }
    Copy-Item -LiteralPath (Join-Path $target "release\$($p.Out)") -Destination (Join-Path $dist $p.As) -Force
}

Write-Host "Done. Files are in $dist"
