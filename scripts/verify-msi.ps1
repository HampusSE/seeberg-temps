# Inspect only. Neither Windows Installer nor the vendor is asked to install anything.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Bin,
    [Parameter(Mandatory)][string]$Wix,
    [Parameter(Mandatory)][string]$Version
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$msi = Join-Path $Bin 'Temps.msi'
$property = [Reflection.BindingFlags]::GetProperty
$engine = New-Object -ComObject WindowsInstaller.Installer
$db = $engine.OpenDatabase($msi, 0)
function Get-SeebergTable([string]$Table) {
    $q = [char]96
    $view = $db.OpenView(("SELECT * FROM {0}{1}{0}" -f $q,$Table))
    try {
        $null = $view.Execute()
        while ($record = $view.Fetch()) {
            $count = $record.GetType().InvokeMember('FieldCount',$property,$null,$record,$null)
            $fields = for ($i=1; $i -le $count; $i++) {
                $record.GetType().InvokeMember('StringData',$property,$null,$record,@($i))
            }
            $fields -join '|'
        }
    } finally { $null = $view.Close() }
}
function Assert-SeebergRows([string]$Name,[string[]]$Expected) {
    $actual = @(Get-SeebergTable $Name)
    if ($actual.Count -ne $Expected.Count -or (Compare-Object $actual $Expected -CaseSensitive)) {
        throw "Unexpected Windows Installer table $Name. Actual rows = $actual"
    }
}
try {
    $code = (Get-Content -Raw -LiteralPath (Join-Path $root 'installer/product-code.txt')).Trim()
    $props = @(Get-SeebergTable 'Property')
    foreach ($row in @("ProductCode|$code", "ProductVersion|$Version", 'ProductName|Seeberg Temps', 'ALLUSERS|1')) {
        if ($row -cnotin $props) { throw "Missing MSI property $row." }
    }
    $service = @(Get-SeebergTable 'ServiceInstall')
    # Own process, demand start, vital, LocalSystem, no command-line arguments.
    if ($service.Count -ne 1 -or !$service[0].StartsWith('SensorService|SeebergTempsCpu|Seeberg Temps CPU|16|3|32769||||||CpuFiles|')) {
        throw "Unexpected service definition $service."
    }
    # Stop on install/removal and delete on removal. No start-at-install event.
    Assert-SeebergRows 'ServiceControl' @('StopSensor|SeebergTempsCpu|162||1|CpuFiles')
    Assert-SeebergRows 'MsiLockPermissionsEx' @('SensorAccess|SensorService|ServiceInstall|D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x14;;;IU)|')
    Assert-SeebergRows 'FeatureComponents' @('Temps|AppFiles','Cpu|CpuFiles')
    $features = @(Get-SeebergTable 'Feature')
    if ($features.Count -ne 2 -or !($features -match '^Cpu\|\|[^|]*\|\|4\|2\|\|0$') -or !($features -match '^Temps\|\|[^|]*\|\|2\|1\|\|16$')) {
        throw "Unexpected optional feature defaults $features."
    }
    $files = @(Get-SeebergTable 'File')
    if ($files.Count -ne 4 -or !($files -match '^CpuExe\|CpuFiles\|') -or !($files -match '^TempsExe\|AppFiles\|')) {
        throw "Unexpected Windows Installer file layout $files."
    }
    $tables = @(Get-SeebergTable '_Tables')
    if ('CustomAction' -in $tables) { throw 'MSI must not contain custom actions.' }
} finally {
    $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($db)
    $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($engine)
}

$inspect = Join-Path $Bin ('inspect-' + [Guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $inspect
& (Join-Path $Wix 'dark.exe') -nologo -wx -x $inspect -o (Join-Path $inspect 'Temps.wxs') $msi
if ($LASTEXITCODE) { throw 'Unable to unpack MSI for verification.' }
$expected = @{
    TempsExe = Join-Path $Bin 'Seeberg Temps.exe'
    CpuExe = Join-Path $Bin 'Seeberg CPU.exe'
    Notices = Join-Path $root 'THIRD-PARTY.txt'
    ModuleSources = Join-Path $Bin 'Licenser.zip'
}
foreach ($id in $expected.Keys) {
    $actual = Get-FileHash -LiteralPath (Join-Path $inspect "File/$id") -Algorithm SHA256
    $original = Get-FileHash -LiteralPath $expected[$id] -Algorithm SHA256
    if ($actual.Hash -ne $original.Hash) { throw "File $id changed in the MSI package." }
}
Write-Host "Verified MSI v$Version, service, permissions, optional feature and all 4 files."
