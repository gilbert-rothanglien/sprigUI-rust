param([Parameter(Mandatory)][ValidatePattern('^\w+$')][string]$Name)
$ErrorActionPreference='Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $base="target/compare/$Name"
    New-Item -ItemType Directory -Force target/compare | Out-Null
    if ($env:SPRIG_HTML) {throw "Unset SPRIG_HTML to use the default benchmark document"}
    cargo rustc --target-dir target --release --locked --no-default-features --bin viewer -- "-Clink-arg=/MAP:${base}embed.map"
    if ($LASTEXITCODE) {throw "Embedded viewer build failed"}
    Copy-Item target/release/viewer.exe "${base}embed.exe"
    node bench/map.mjs "${base}embed.map" | Set-Content "${base}embed.csv"
    if ($LASTEXITCODE) {throw "Embedded map analysis failed"}
    cargo build --target-dir target --release --locked --no-default-features --features probe --bin probe
    if ($LASTEXITCODE) {throw "Embedded probe build failed"}
    Copy-Item target/release/probe.exe "$base-embedded-probe.exe"
    cargo rustc --target-dir target --release --locked --bin viewer -- "-Clink-arg=/MAP:$base.map"
    if ($LASTEXITCODE) {throw 'Viewer build failed'}
    Copy-Item target/release/viewer.exe "$base.exe"
    cargo build --target-dir target --release --locked --features probe --bin probe
    if ($LASTEXITCODE) {throw 'Probe build failed'}
    Copy-Item target/release/probe.exe "$base-probe.exe"
    cargo build --target-dir target --release --locked -p sprig-compiler --example codegen
    if ($LASTEXITCODE) {throw 'Generator build failed'}
    Copy-Item target/release/examples/codegen.exe "$base-gen.exe"
    node bench/map.mjs "$base.map" | Set-Content "$base.csv"
    if ($LASTEXITCODE) {throw 'Map analysis failed'}
} finally {Pop-Location}
