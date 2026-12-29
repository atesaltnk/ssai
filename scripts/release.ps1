# Map local paths in compiler diagnostics embedded in the Windows binary.
# Setting CARGO_ENCODED_RUSTFLAGS overrides .cargo/config.toml, so repeat
# the static CRT setting here. Unit separators preserve spaces in paths.
$ErrorActionPreference = 'Stop'
$previous = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location "$PSScriptRoot\.."
try {
    cargo test --locked --quiet panel::centering::native_centering -- --exact
    if ($LASTEXITCODE) { throw 'Native button alignment check failed.' }
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$HOME\.cargo" }
    $env:CARGO_ENCODED_RUSTFLAGS = @(
        '-Ctarget-feature=+crt-static'
        '-Clink-arg=/Brepro'
        "--remap-path-prefix=$HOME=/home"
        "--remap-path-prefix=$cargoHome=/cargo"
        "--remap-path-prefix=$PWD=/ssai"
    ) -join [char]31
    cargo build --release --locked
    if ($LASTEXITCODE) { throw 'Release build failed.' }
    $binary = 'target\x86_64-pc-windows-msvc\release\ssai.exe'
    (Get-FileHash -Algorithm SHA256 $binary).Hash.ToLowerInvariant() + '  ssai.exe'
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previous
    Pop-Location
}
