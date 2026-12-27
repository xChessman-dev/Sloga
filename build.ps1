param([switch]$Test, [switch]$TestWindow)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
$oldPath = $env:PATH
$oldRustup = $env:RUSTUP_HOME
$oldCargo = $env:CARGO_HOME
$oldWindres = $env:WINDRES
try {
    $local = [IO.Path]::GetFullPath("$PSScriptRoot\..\..\..\.rust-local")
    if (Test-Path "$local\cargo\bin\cargo.exe") {
        $env:RUSTUP_HOME = "$local\rustup"
        $env:CARGO_HOME = "$local\cargo"
        $env:PATH = "$local\cargo\bin;$local\bin;$env:PATH"
        $env:WINDRES = "$local\llvm-mingw-20241217-ucrt-x86_64\bin\x86_64-w64-mingw32-windres.exe"
    }
    cargo build --locked --release
    if ($LASTEXITCODE) {throw 'Build failed'}
    New-Item -ItemType Directory -Force bin | Out-Null
    $loader = Get-ChildItem target\release\build -Filter WebView2Loader.dll -Recurse |
        Where-Object { $_.Directory.Name -eq 'x64' } | Select-Object -First 1
    if ($loader) {Copy-Item -LiteralPath $loader.FullName -Destination bin}
    $env:PATH = "$PSScriptRoot\bin;$env:PATH"
    if ($Test -or $TestWindow) {
        cargo test --release --locked
        if ($LASTEXITCODE) {throw 'Tests failed'}
    }
    if ($TestWindow) {
        cargo test --release --locked -- --ignored --test-threads=1
        if ($LASTEXITCODE) {throw 'Window test failed'}
    }
    Copy-Item -LiteralPath target\release\sloga.exe -Destination bin\Sloga.exe
    Get-Item bin\Sloga.exe
} finally {
    $env:PATH = $oldPath
    $env:RUSTUP_HOME = $oldRustup
    $env:CARGO_HOME = $oldCargo
    $env:WINDRES = $oldWindres
    Pop-Location
}
