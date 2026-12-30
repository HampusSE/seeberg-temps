# Builds and verifies the offline setup EXE without installing anything.
[CmdletBinding()]
param([string]$Destination, [string]$PawnSetup, [string]$WixArchive)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$prior = @{}
foreach ($key in @('SEEBERG_MSI','SEEBERG_MSI_SHA256','SEEBERG_PAWNIO','CARGO_ENCODED_RUSTFLAGS')) {
    $prior[$key] = [Environment]::GetEnvironmentVariable($key, 'Process')
}
function Get-SeebergInput([string]$Local, [string]$Url, [string]$Sha256) {
    if (!$Local) {
        $Local = Join-Path $cache ($Url.Split('/')[-1])
        if (!(Test-Path -LiteralPath $Local -PathType Leaf)) {
            $tmp = Join-Path $cache ([Guid]::NewGuid().ToString('N') + '.download')
            Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $tmp
            if ((Get-FileHash -LiteralPath $tmp -Algorithm SHA256).Hash -ne $Sha256) {
                throw "Download did not match pinned SHA-256 for $Url."
            }
            Move-Item -LiteralPath $tmp -Destination $Local
        }
    }
    $path = (Get-Item -LiteralPath $Local).FullName
    if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $Sha256) {
        throw "Unexpected file for $Url. Check the pinned version and SHA-256."
    }
    return $path
}
if ($PawnSetup) { $PawnSetup = (Get-Item -LiteralPath $PawnSetup).FullName }
if ($WixArchive) { $WixArchive = (Get-Item -LiteralPath $WixArchive).FullName }
if (!$Destination) { $Destination = Join-Path $root 'dist' }
$Destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)
Push-Location -LiteralPath $root
try {
    $info = cargo metadata --no-deps --format-version 1 --locked | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cargo metadata failed.' }
    $version = ($info.packages | Where-Object name -eq 'seeberg-temps').version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'MSI requires a three-part numeric version.' }
    $base = Join-Path $info.target_directory 'setup'
    $cache = Join-Path $base 'cache'
    $bin = Join-Path $base 'bin'
    # Cargo must create a fresh target directory itself for its CACHEDIR.TAG.
    # A packaging cache created first would prevent a future cargo clean.
    & (Join-Path $PSScriptRoot 'build.ps1') -WithCpuHelper -Destination $bin
    $null = New-Item -ItemType Directory -Force -Path $cache

    $vendor = Get-SeebergInput $PawnSetup 'https://github.com/namazso/PawnIO.Setup/releases/download/2.2.0/PawnIO_setup.exe' '1f519a22e47187f70a1379a48ca604981c4fcf694f4e65b734aaa74a9fba3032'
    $signature = Get-AuthenticodeSignature -LiteralPath $vendor
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne 'F380DCC9F706E2756A5047B832FFE719E1BC35F5') {
        throw 'PawnIO signature or signer did not match.'
    }
    $archive = Get-SeebergInput $WixArchive 'https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip' '6ac824e1642d6f7277d0ed7ea09411a508f6116ba6fae0aa5f2c7daa2ff43d31'
    # Never execute tool files left over from an older extraction.
    $wix = Join-Path $base ('wix-' + [Guid]::NewGuid().ToString('N'))
    $null = New-Item -ItemType Directory -Path $wix
    Expand-Archive -LiteralPath $archive -DestinationPath $wix
    $licenses = @('LICENSE', 'third-party/pawnio', 'assets/newsreader-OFL.txt', 'assets/dm-sans-OFL.txt')
    Compress-Archive -LiteralPath $licenses -DestinationPath (Join-Path $bin 'Licenser.zip') -Force

    $product = (Get-Content -Raw -LiteralPath 'installer/product-code.txt').Trim().Trim('{}')
    $obj = Join-Path $bin 'Temps.wixobj'
    $msi = Join-Path $bin 'Temps.msi'
    & (Join-Path $wix 'candle.exe') -nologo -arch x64 -wx "-dProductCode=$product" "-dBin=$bin" "-dVersion=$version" -out $obj 'installer/Temps.wxs'
    if ($LASTEXITCODE) { throw 'WiX compile failed.' }
    & (Join-Path $wix 'light.exe') -nologo -wx -out $msi $obj
    if ($LASTEXITCODE) { throw 'MSI link or validation failed.' }
    & (Join-Path $PSScriptRoot 'verify-msi.ps1') -Bin $bin -Wix $wix -Version $version

    $env:SEEBERG_MSI = $msi
    $env:SEEBERG_MSI_SHA256 = (Get-FileHash -LiteralPath $msi -Algorithm SHA256).Hash.ToLowerInvariant()
    $env:SEEBERG_PAWNIO = $vendor
    cargo test --locked --features setup --bin seeberg-temps-setup -- --test-threads=1 --include-ignored
    if ($LASTEXITCODE) { throw 'Embedded setup tests failed.' }
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $flags = @('-C','target-feature=+crt-static','-C','link-arg=/Brepro',
        "--remap-path-prefix=$root=.", "--remap-path-prefix=$cargoHome=/cargo",
        "--remap-path-prefix=$HOME=/home")
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    cargo build --release --locked --target x86_64-pc-windows-msvc --features setup --bin seeberg-temps-setup
    if ($LASTEXITCODE) { throw 'Setup build failed.' }
    $setup = Join-Path $info.target_directory 'x86_64-pc-windows-msvc\release\seeberg-temps-setup.exe'
    $null = New-Item -ItemType Directory -Path $Destination -Force
    $result = Join-Path $Destination 'Seeberg Temps Setup.exe'
    $portable = Join-Path $Destination 'Seeberg Temps.exe'
    Copy-Item -LiteralPath $setup -Destination $result -Force
    Copy-Item -LiteralPath (Join-Path $bin 'Seeberg Temps.exe') -Destination $portable -Force
    Get-FileHash -LiteralPath $result,$portable -Algorithm SHA256
} finally {
    # Restore a missing variable as absent, not as an empty include_bytes! path.
    foreach ($key in $prior.Keys) { Set-Item -LiteralPath "Env:$key" -Value $prior[$key] }
    Pop-Location
}
