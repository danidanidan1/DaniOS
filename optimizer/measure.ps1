# Read-only snapshot of how busy Windows is, to compare before and after. Changes nothing.
#   measure.ps1 -Out before.json [-Seconds 30]
#   measure.ps1 -Compare before.json after.json
# Run it the same way both times: after a restart, a few minutes of waiting, nothing open.
# The boot duration needs an administrator; without it that line stays empty.
param(
    [string]$Out = '',
    [int]$Seconds = 30,
    [switch]$Compare,
    [Parameter(Position = 0)][string]$Before = '',
    [Parameter(Position = 1)][string]$After = ''
)
Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

$metrics = @(
    @('ramInUseMB', 'RAM in use (MB)'), @('commitMB', 'Committed memory (MB)'), @('processes', 'Processes'),
    @('threads', 'Threads'), @('handles', 'Handles'), @('servicesRunning', 'Running services'),
    @('diskUsedGB', 'System drive used (GB)'), @('idleCpuPercent', 'CPU while idle (%)'), @('bootSeconds', 'Last boot (s)')
)

if ($Compare) {
    if (-not $Before -or -not $After) { Write-Host 'Usage: measure.ps1 -Compare before.json after.json'; exit 2 }
    $b = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText((Resolve-Path -LiteralPath $Before).ProviderPath))
    $a = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText((Resolve-Path -LiteralPath $After).ProviderPath))
    Write-Host ('{0,-26} {1,10} {2,10} {3,10}' -f 'What', 'Before', 'After', 'Change')
    foreach ($m in $metrics) {
        $x = $b.($m[0]); $y = $a.($m[0]); $d = ''
        if ($null -ne $x -and $null -ne $y) { $d = '{0:+0.##;-0.##;0}' -f ($y - $x) }
        if ($null -eq $x) { $x = '-' }
        if ($null -eq $y) { $y = '-' }
        Write-Host ('{0,-26} {1,10} {2,10} {3,10}' -f $m[1], $x, $y, $d)
    }
    exit 0
}

if ($Seconds -lt 1) { Write-Host '-Seconds must be 1 or more'; exit 2 }

# CPU first, so this script's own queries are not counted
$q = "SELECT PercentProcessorTime, Timestamp_Sys100NS FROM Win32_PerfRawData_PerfOS_Processor WHERE Name='_Total'"
$c1 = Get-CimInstance -Query $q
Start-Sleep -Seconds $Seconds
$c2 = Get-CimInstance -Query $q
# the raw counter counts idle time
$idle = ([double]$c2.PercentProcessorTime - [double]$c1.PercentProcessorTime) / ([double]$c2.Timestamp_Sys100NS - [double]$c1.Timestamp_Sys100NS)
$cpu = [Math]::Round([Math]::Max(0, [Math]::Min(100, 100 * (1 - $idle))), 1)

$os = Get-CimInstance Win32_OperatingSystem
$mem = Get-CimInstance Win32_PerfRawData_PerfOS_Memory
$procs = @(Get-Process)
$threads = 0; $handles = 0
foreach ($p in $procs) { try { $threads += $p.Threads.Count; $handles += $p.HandleCount } catch { } }
$drive = New-Object IO.DriveInfo($env:SystemDrive)

$boot = $null
try {
    $e = Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-Diagnostics-Performance/Operational'; Id = 100 } -MaxEvents 1
    $x = [xml]$e.ToXml()
    $node = @($x.Event.EventData.Data | Where-Object { $_.Name -eq 'BootTime' })
    # only count it if it belongs to the current start of Windows
    if ($node.Count -and $e.TimeCreated -ge $os.LastBootUpTime) { $boot = [Math]::Round([double]$node[0].'#text' / 1000, 1) }
} catch { }

$snap = [pscustomobject][ordered]@{
    taken           = (Get-Date -Format 's')
    build           = [Environment]::OSVersion.Version.Build
    uptimeMinutes   = [int]((Get-Date) - $os.LastBootUpTime).TotalMinutes
    sampleSeconds   = $Seconds
    ramTotalMB      = [int]($os.TotalVisibleMemorySize / 1024)
    ramInUseMB      = [int](($os.TotalVisibleMemorySize - $os.FreePhysicalMemory) / 1024)
    commitMB        = [int]($mem.CommittedBytes / 1MB)
    processes       = $procs.Count
    threads         = $threads
    handles         = $handles
    servicesRunning = @(Get-Service | Where-Object { $_.Status -eq 'Running' }).Count
    diskUsedGB      = [Math]::Round(($drive.TotalSize - $drive.AvailableFreeSpace) / 1GB, 2)
    idleCpuPercent  = $cpu
    bootSeconds     = $boot
}
$json = ConvertTo-Json -InputObject $snap
if ($Out) {
    $path = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
    [IO.File]::WriteAllText($path, $json)
    Write-Host "Saved $path"
}
Write-Output $json
exit 0
