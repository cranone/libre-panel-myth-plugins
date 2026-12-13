$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
$previousCargoHome = $env:CARGO_HOME
try {
    $env:CARGO_HOME = Join-Path $PSScriptRoot 'native/target/cargo-home'
    cargo build --manifest-path native/Cargo.toml --offline --locked --release --target x86_64-pc-windows-msvc
    if ($LASTEXITCODE) { throw 'Cargo build failed' }
    $stage = Join-Path $env:TEMP ("myth-stage-" + [guid]::NewGuid())
    $root = Join-Path $stage 'myth-libusb0'
    $pkg = Join-Path $root 'myth_libusb0'
    New-Item -ItemType Directory -Path $pkg -Force | Out-Null
    Copy-Item plugins/myth-libusb0/settings.toml $root
    Copy-Item plugins/myth-libusb0/plugin.toml $root
    Copy-Item plugins/myth-libusb0/myth_libusb0/*.py $pkg
    Copy-Item native/target/x86_64-pc-windows-msvc/release/myth_usb.dll $pkg
    New-Item -ItemType Directory -Path dist -Force | Out-Null
    Compress-Archive -Path $root -DestinationPath dist/myth-libusb0.zip -Force
    $touchRoot = Join-Path $stage 'myth-touch'
    $touchPkg = Join-Path $touchRoot 'myth_touch'
    New-Item -ItemType Directory -Path $touchPkg -Force | Out-Null
    Copy-Item plugins/myth-touch/*.toml $touchRoot
    Copy-Item plugins/myth-touch/myth_touch/*.py $touchPkg
    Compress-Archive -Path $touchRoot -DestinationPath dist/myth-touch.zip -Force
    Compress-Archive -Path $root,$touchRoot -DestinationPath dist/myth-bundle.zip -Force
    foreach ($name in 'myth-libusb0','myth-touch','myth-bundle') {
        $zip = "dist/$name.zip"
        $hash = (Get-FileHash $zip).Hash.ToLowerInvariant()
        [IO.File]::WriteAllText((Join-Path $PSScriptRoot "$zip.sha256"), "$hash  $name.zip`n")
    }
} finally {
    $env:CARGO_HOME = $previousCargoHome
    Pop-Location
}
