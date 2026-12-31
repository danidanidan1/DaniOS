# DaniOS optimizer: reversible tweaks for Windows 11.
# Windows PowerShell 5.1, ASCII only, no external modules.
#
#   DaniOS.ps1 -List [-Json] [-Profile <Safe|Gaming|Lean|Lite>]
#   DaniOS.ps1 -Apply -Profile <Safe|Gaming|Lean|Lite> [-Include id,..] [-Exclude id,..] [-WhatIf] [-Yes]
#   DaniOS.ps1 -Undo [last|all|<run id>] [-WhatIf] [-Yes]
#   DaniOS.ps1 -Status
#
# Exit codes: 0 ok, 1 some tweaks failed, 2 bad arguments, 3 not administrator.
# -TweakDir and -StateDir point the script at other folders (used by the tests).
# Arguments are read by hand so that every bad argument gives exit code 2.

# only modules that need an administrator to change: a normal program can write in the user's own module folder
$env:PSModulePath = "$PSHOME\Modules;" + [Environment]::GetFolderPath('ProgramFiles') + '\WindowsPowerShell\Modules'
Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
Remove-TypeData -TypeName System.Array -ErrorAction SilentlyContinue

$script:Here = Split-Path -Parent $MyInvocation.MyCommand.Path
$script:DefaultStateDir = Join-Path $env:ProgramData 'DaniOS'
$script:Sandbox = 'HKCU\Software\DaniOS-test'
$script:UserSid = ''       # set when the desktop user is not the account running the script
$script:LogFile = ''
$script:Profiles = @('Safe', 'Gaming', 'Lean', 'Lite')
$script:Types = @('registry', 'service', 'task', 'appx', 'power', 'feature')

# ---------------------------------------------------------------- small helpers

function Get-Prop($Object, [string]$Name, $Default = $null) {
    if ($null -eq $Object) { return $Default }
    $p = $Object.PSObject.Properties[$Name]
    if ($null -eq $p) { return $Default }
    return $p.Value
}

function Write-Log([string]$Text, [string]$Color = '') {
    if ($Color) { Write-Host $Text -ForegroundColor $Color } else { Write-Host $Text }
    if ($script:LogFile) {
        try { [IO.File]::AppendAllText($script:LogFile, ((Get-Date -Format 'HH:mm:ss') + ' ' + $Text + "`r`n")) } catch { }
    }
}

function Test-Admin {
    $p = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
    return $p.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Get-OsBuild { return [Environment]::OSVersion.Version.Build }

# Elevated with another account? Then HKCU would be the wrong person.
function Get-OtherUserSid {
    try {
        $session = (Get-Process -Id $PID).SessionId
        $shells = @(Get-CimInstance Win32_Process -Filter "Name='explorer.exe' AND SessionId=$session")
        if ($shells.Count -eq 0) { return '' }
        $sid = (Invoke-CimMethod -InputObject $shells[0] -MethodName GetOwnerSid).Sid
        if ($sid -and $sid -ne [Security.Principal.WindowsIdentity]::GetCurrent().User.Value) { return $sid }
    } catch { }
    return ''
}

# Write next to the file, flush to disk, then swap. A crash leaves the old or the new file.
function Save-Json($Object, [string]$Path) {
    $bytes = (New-Object Text.UTF8Encoding($false)).GetBytes((ConvertTo-Json -InputObject $Object -Depth 12))
    $tmp = $Path + '.tmp'
    $fs = New-Object IO.FileStream($tmp, [IO.FileMode]::Create, [IO.FileAccess]::Write, [IO.FileShare]::None)
    try { $fs.Write($bytes, 0, $bytes.Length); $fs.Flush($true) } finally { $fs.Dispose() }
    if ([IO.File]::Exists($Path)) { [IO.File]::Replace($tmp, $Path, ($Path + '.bak')) }
    else { [IO.File]::Move($tmp, $Path) }
}

function Read-JsonFile([string]$Path) {
    return (ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($Path)))
}

# ---------------------------------------------------------------- tweak files

function Get-Forbidden {
    return (Read-JsonFile (Join-Path $script:Here 'forbidden.json'))
}

function Test-ActionAllowed($Action, $Forbidden) {
    $type = [string](Get-Prop $Action 'type')
    switch ($type) {
        'registry' {
            $full = ([string]$Action.path) + '\' + [string](Get-Prop $Action 'name' '')
            foreach ($rx in $Forbidden.registry) { if ($full -match $rx) { return "registry target matches forbidden '$rx'" } }
        }
        'service' { if (@($Forbidden.services) -contains [string]$Action.name) { return 'forbidden service' } }
        'task' {
            $full = ([string]$Action.path) + [string]$Action.name
            foreach ($w in $Forbidden.tasks) { if ($full -like $w) { return 'forbidden task' } }
        }
        'appx' { foreach ($w in $Forbidden.appx) { if ([string]$Action.name -like $w) { return 'forbidden app' } } }
        'feature' { foreach ($w in $Forbidden.features) { if ([string]$Action.name -like $w) { return 'forbidden feature' } } }
    }
    return ''
}

function Test-ActionShape($Action) {
    $type = [string](Get-Prop $Action 'type')
    if ($script:Types -cnotcontains $type) { return "unknown action type '$type'" }
    switch ($type) {
        'registry' {
            if ([string](Get-Prop $Action 'path') -notmatch '^HK(LM|CU)\\[^\\].*[^\\]$') { return 'registry path must start with HKLM\ or HKCU\' }
            if ($null -eq $Action.PSObject.Properties['name']) { return 'registry action needs name' }
            if (@('DWord', 'QWord', 'String', 'ExpandString', 'MultiString', 'Binary') -cnotcontains [string](Get-Prop $Action 'kind')) { return 'bad registry kind' }
            if ($null -eq $Action.PSObject.Properties['value']) { return 'registry action needs value' }
        }
        'service' {
            if (-not (Get-Prop $Action 'name')) { return 'service needs name' }
            if (@('Disabled', 'Manual', 'Automatic', 'AutomaticDelayed') -cnotcontains [string](Get-Prop $Action 'startup')) { return 'bad service startup' }
        }
        'task' {
            if ([string](Get-Prop $Action 'path') -notmatch '^\\(.*\\)?$') { return 'task path must start and end with \' }
            if (-not (Get-Prop $Action 'name')) { return 'task needs name' }
            if ($null -eq $Action.PSObject.Properties['enabled']) { return 'task needs enabled' }
        }
        'appx' { if ([string](Get-Prop $Action 'name') -notmatch '^[A-Za-z0-9\.\-]+$') { return 'appx needs an exact package name' } }
        'power' {
            $s = Get-Prop $Action 'scheme'
            $h = $Action.PSObject.Properties['hibernate']
            if (($null -eq $s) -eq ($null -eq $h)) { return 'power needs either scheme or hibernate' }
            if ($s -and [string]$s -notmatch '^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$') { return 'bad power scheme GUID' }
        }
        'feature' {
            if (-not (Get-Prop $Action 'name')) { return 'feature needs name' }
            if (@('Disabled', 'Enabled') -cnotcontains [string](Get-Prop $Action 'state')) { return 'feature state must be Disabled or Enabled' }
        }
    }
    return ''
}

function Test-TweakShape($Tweak) {
    $errors = @()
    foreach ($n in 'id', 'title', 'why', 'risk', 'breaks', 'profiles', 'minBuild', 'restart', 'actions') {
        if ($null -eq $Tweak.PSObject.Properties[$n]) { $errors += "missing field '$n'" }
    }
    if ($errors.Count) { return $errors }
    if ([string]$Tweak.id -cnotmatch '^[a-z0-9][a-z0-9\-]*$') { $errors += 'bad id' }
    foreach ($n in 'title', 'why', 'breaks') { if (-not [string]$Tweak.$n) { $errors += "empty '$n'" } }
    if (@('none', 'low', 'medium') -cnotcontains [string]$Tweak.risk) { $errors += 'bad risk' }
    foreach ($p in @($Tweak.profiles)) { if ($script:Profiles -cnotcontains $p) { $errors += "bad profile '$p'" } }
    # optional Romanian texts
    foreach ($n in 'title_ro', 'why_ro', 'breaks_ro') { if ($null -ne $Tweak.PSObject.Properties[$n] -and -not [string]$Tweak.$n) { $errors += "empty '$n'" } }
    if ($Tweak.restart -isnot [bool]) { $errors += 'restart must be true or false' }
    if ($Tweak.minBuild -isnot [int] -and $Tweak.minBuild -isnot [long]) { $errors += 'minBuild must be a number' }
    if (@($Tweak.actions).Count -eq 0) { $errors += 'no actions' }
    foreach ($a in @($Tweak.actions)) { $e = Test-ActionShape $a; if ($e) { $errors += $e } }
    return $errors
}

function Get-Tweaks([string]$Dir) {
    if (-not (Test-Path -LiteralPath $Dir)) { throw "BADARG tweak folder not found: $Dir" }
    $forbidden = Get-Forbidden
    $all = @()
    $seen = @{}
    foreach ($file in @(Get-ChildItem -LiteralPath $Dir -Filter *.json | Sort-Object Name)) {
        try { $list = Read-JsonFile $file.FullName } catch { throw "BADARG $($file.Name) is not valid JSON: $($_.Exception.Message)" }
        foreach ($t in @($list)) {
            $errors = @(Test-TweakShape $t)
            if ($errors.Count -eq 0) {
                foreach ($a in @($t.actions)) { $e = Test-ActionAllowed $a $forbidden; if ($e) { $errors += $e } }
                if ($seen.ContainsKey($t.id)) { $errors += 'duplicate id' }
            }
            if ($errors.Count) { throw "BADARG $($file.Name), tweak '$(Get-Prop $t 'id' '?')': $($errors -join '; ')" }
            $seen[$t.id] = $true
            $t | Add-Member -NotePropertyName group -NotePropertyValue $file.BaseName -Force
            $all += $t
        }
    }
    return $all
}

function Select-Tweaks($Tweaks, [string]$ProfileName, [string[]]$Include, [string[]]$Exclude) {
    $ids = @($Tweaks | ForEach-Object { $_.id })
    foreach ($i in @($Include) + @($Exclude)) { if ($i -and $ids -notcontains $i) { throw "BADARG unknown tweak id: $i" } }
    return @($Tweaks | Where-Object {
        (($ProfileName -and @($_.profiles) -contains $ProfileName) -or ($Include -contains $_.id)) -and ($Exclude -notcontains $_.id)
    })
}

# ---------------------------------------------------------------- registry

function Resolve-RegPath([string]$Path) {
    if ($script:UserSid -and $Path -match '^HKCU\\') { return 'HKU\' + $script:UserSid + $Path.Substring(4) }
    return $Path
}

function Open-RegHive([string]$Path) {
    $hive, $sub = $Path -split '\\', 2
    $map = @{ HKLM = 'LocalMachine'; HKCU = 'CurrentUser'; HKU = 'Users' }
    if (-not $map.ContainsKey($hive)) { throw "unknown registry hive: $hive" }
    return @{ Base = [Microsoft.Win32.RegistryKey]::OpenBaseKey($map[$hive], 'Registry64'); Sub = $sub }
}

function ConvertTo-RegData($Value, [string]$Kind) {
    switch ($Kind) {
        'DWord' { return [BitConverter]::ToInt32([BitConverter]::GetBytes([long]$Value), 0) }
        'QWord' { return [long]$Value }
        'MultiString' { return , ([string[]]@($Value)) }
        'Binary' { return , ([byte[]]@($Value)) }
        'None' { return , ([byte[]]@($Value)) }
        default { return [string]$Value }
    }
}

# the form that goes into JSON and is used for comparing
function ConvertTo-StateData($Value, [string]$Kind) {
    switch ($Kind) {
        'DWord' { return [int](ConvertTo-RegData $Value 'DWord') }
        'QWord' { return [string][long]$Value }
        'MultiString' { return , ([object[]]@($Value | ForEach-Object { [string]$_ })) }
        'Binary' { return , ([object[]]@($Value | ForEach-Object { [int]$_ })) }
        'None' { return , ([object[]]@($Value | ForEach-Object { [int]$_ })) }
        default { return [string]$Value }
    }
}

function Get-RegState([string]$Path, [string]$Name) {
    $h = Open-RegHive $Path
    $state = [ordered]@{ exists = $false; kind = $null; data = $null; createdKeys = @() }
    try {
        $key = $h.Base.OpenSubKey($h.Sub, $false)
        if ($null -eq $key) {
            # remember which keys do not exist yet, deepest first, so undo can remove them
            $parts = $h.Sub -split '\\'
            $missing = @()
            for ($i = $parts.Count - 1; $i -ge 0; $i--) {
                $p = $parts[0..$i] -join '\'
                $k = $h.Base.OpenSubKey($p, $false)
                if ($null -ne $k) { $k.Close(); break }
                $missing += $p
            }
            $state.createdKeys = [object[]]$missing
        } else {
            try {
                if (@($key.GetValueNames()) -contains $Name) {
                    $kind = [string]$key.GetValueKind($Name)
                    $raw = $key.GetValue($Name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
                    $state.exists = $true
                    $state.kind = $kind
                    $state.data = ConvertTo-StateData $raw $kind
                }
            } finally { $key.Close() }
        }
    } finally { $h.Base.Close() }
    return [pscustomobject]$state
}

function Set-RegValue([string]$Path, [string]$Name, $Value, [string]$Kind) {
    $h = Open-RegHive $Path
    try {
        $key = $h.Base.CreateSubKey($h.Sub)
        try { $key.SetValue($Name, (ConvertTo-RegData $Value $Kind), [Microsoft.Win32.RegistryValueKind]$Kind) }
        finally { $key.Close() }
    } finally { $h.Base.Close() }
}

function Restore-RegValue([string]$Path, [string]$Name, $Old) {
    if ($Old.exists) { Set-RegValue $Path $Name $Old.data $Old.kind; return }
    $h = Open-RegHive $Path
    try {
        $key = $h.Base.OpenSubKey($h.Sub, $true)
        if ($null -ne $key) { try { $key.DeleteValue($Name, $false) } finally { $key.Close() } }
        foreach ($p in @($Old.createdKeys)) {
            $k = $h.Base.OpenSubKey([string]$p, $false)
            if ($null -eq $k) { continue }
            $empty = ($k.ValueCount -eq 0 -and $k.SubKeyCount -eq 0)
            $k.Close()
            if (-not $empty) { break }
            $h.Base.DeleteSubKey([string]$p, $false)
        }
    } finally { $h.Base.Close() }
}

# ---------------------------------------------------------------- other action types

function Get-ServiceState([string]$Name) {
    $reg = "HKLM\SYSTEM\CurrentControlSet\Services\$Name"
    $start = Get-RegState $reg 'Start'
    $svc = Get-Service -Name $Name -ErrorAction SilentlyContinue
    if (-not $start.exists -or $null -eq $svc) { return $null }
    $delayed = Get-RegState $reg 'DelayedAutostart'
    $d = $null
    if ($delayed.exists) { $d = [int]$delayed.data }
    return [pscustomobject]@{ start = [int]$start.data; delayed = $d; running = ([string]$svc.Status -eq 'Running') }
}

function Set-ServiceStart([string]$Name, [string]$Mode) {
    $out = & sc.exe config $Name start= $Mode
    if ($LASTEXITCODE -ne 0) { throw "sc.exe config $Name failed ($LASTEXITCODE): $out" }
}

function Get-TaskState([string]$Path, [string]$Name) {
    $t = Get-ScheduledTask -TaskPath $Path -TaskName $Name -ErrorAction SilentlyContinue
    if ($null -eq $t) { return $null }
    return [pscustomobject]@{ enabled = [bool]$t.Settings.Enabled }
}

function Get-ActiveScheme {
    $out = (& powercfg.exe /getactivescheme) -join ' '
    if ($out -match '[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}') { return $Matches[0].ToLower() }
    throw 'could not read the active power plan'
}

function Get-AppxState([string]$Name) {
    $p = @(Get-AppxPackage -Name $Name)
    if ($p.Count -eq 0) { return [pscustomobject]@{ installed = $false; fullName = $null; family = $null; location = $null } }
    return [pscustomobject]@{
        installed = $true; fullName = [string]$p[0].PackageFullName
        family = [string]$p[0].PackageFamilyName; location = [string]$p[0].InstallLocation
    }
}

function Get-StoreLink($Action) {
    $id = Get-Prop $Action 'storeId'
    if ($id) { return "https://apps.microsoft.com/detail/$id  (Store id $id)" }
    return 'https://apps.microsoft.com/search?query=' + [Uri]::EscapeDataString([string](Get-Prop $Action 'label' $Action.name))
}

# $null means: the thing to change does not exist on this PC
function Get-ActionState($A) {
    switch ($A.type) {
        'registry' { return (Get-RegState $A.path $A.name) }
        'service' { return (Get-ServiceState $A.name) }
        'task' { return (Get-TaskState $A.path $A.name) }
        'appx' { return (Get-AppxState $A.name) }
        'power' {
            if (Get-Prop $A 'scheme') { return [pscustomobject]@{ scheme = (Get-ActiveScheme) } }
            $v = Get-RegState 'HKLM\SYSTEM\CurrentControlSet\Control\Power' 'HibernateEnabled'
            if (-not $v.exists) { return $null }
            return [pscustomobject]@{ hibernate = ([int]$v.data -ne 0) }
        }
        'feature' {
            if (-not (Test-Admin)) { return [pscustomobject]@{ state = 'unknown' } }
            try { $f = Get-WindowsOptionalFeature -Online -FeatureName $A.name } catch { return $null }
            if ($null -eq $f -or -not [string]$f.State) { return $null }
            $s = [string]$f.State
            if ($s -like 'Enable*') { $s = 'Enabled' } elseif ($s -like 'Disable*') { $s = 'Disabled' }
            return [pscustomobject]@{ state = $s }
        }
    }
}

# comparable text of a state (only the parts we change)
function Get-StateKey($A, $S) {
    if ($null -eq $S) { return 'absent' }
    switch ($A.type) {
        'registry' { if (-not $S.exists) { return 'novalue' }; return ($S.kind + ':' + (ConvertTo-Json -InputObject $S.data -Compress)) }
        'service' { $d = 0; if ($S.start -eq 2 -and $S.delayed -eq 1) { $d = 1 }; return "$($S.start)/$d" }
        'task' { return [string]$S.enabled }
        'appx' { return [string]$S.installed }
        'power' { if ($null -ne $A.PSObject.Properties['scheme']) { return [string]$S.scheme }; return [string]$S.hibernate }
        'feature' { return [string]$S.state }
    }
}

function Get-TargetKey($A) {
    switch ($A.type) {
        'registry' { return ($A.kind + ':' + (ConvertTo-Json -InputObject (ConvertTo-StateData $A.value $A.kind) -Compress)) }
        'service' { return @{ Disabled = '4/0'; Manual = '3/0'; Automatic = '2/0'; AutomaticDelayed = '2/1' }[[string]$A.startup] }
        'task' { return [string][bool]$A.enabled }
        'appx' { return 'False' }
        'power' { if (Get-Prop $A 'scheme') { return [string]$A.scheme }; return [string][bool]$A.hibernate }
        'feature' { return [string]$A.state }
    }
}

function Test-AtTarget($A, $S) {
    # "alsoOk": values that are already at least as good, left alone (e.g. telemetry 0 when we want 1)
    if ($A.type -eq 'registry' -and $S.exists -and $S.kind -ceq $A.kind -and (@(Get-Prop $A 'alsoOk' @()) -contains $S.data)) { return $true }
    if ((Get-StateKey $A $S) -cne (Get-TargetKey $A)) { return $false }
    if ($A.type -eq 'service' -and (Get-Prop $A 'stop' $false) -and $S.running) { return $false }
    return $true
}

function Get-ActionLabel($A) {
    switch ($A.type) {
        'registry' { $n = $A.name; if (-not $n) { $n = '(default)' }; return "registry $($A.path) : $n" }
        'service' { return "service $($A.name)" }
        'task' { return "task $($A.path)$($A.name)" }
        'appx' { return "app $($A.name)" }
        'power' { if (Get-Prop $A 'scheme') { return 'active power plan' }; return 'hibernation' }
        'feature' { return "Windows feature $($A.name)" }
    }
}

function Format-State($A, $S) {
    if ($null -eq $S) { return 'not on this PC' }
    switch ($A.type) {
        'registry' { if (-not $S.exists) { return 'not set' }; return "$(ConvertTo-Json -InputObject $S.data -Compress) ($($S.kind))" }
        'service' {
            $n = @{ 2 = 'Automatic'; 3 = 'Manual'; 4 = 'Disabled' }[[int]$S.start]
            if ($S.start -eq 2 -and $S.delayed -eq 1) { $n = 'AutomaticDelayed' }
            $r = 'stopped'; if ($S.running) { $r = 'running' }
            return "$n, $r"
        }
        'task' { if ($S.enabled) { return 'enabled' }; return 'disabled' }
        'appx' { if ($S.installed) { return 'installed' }; return 'not installed' }
        'power' { return (Get-StateKey $A $S) }
        'feature' { if ($S.state -eq 'unknown') { return 'unknown (needs admin to read)' }; return $S.state }
    }
}

function Format-Target($A) {
    switch ($A.type) {
        'registry' { return "$(ConvertTo-Json -InputObject (ConvertTo-StateData $A.value $A.kind) -Compress) ($($A.kind))" }
        'service' { $s = [string]$A.startup; if (Get-Prop $A 'stop' $false) { $s += ', stopped' }; return $s }
        'task' { if ($A.enabled) { return 'enabled' }; return 'disabled' }
        'appx' { return 'removed' }
        'power' { if (Get-Prop $A 'scheme') { return $A.scheme }; return [string][bool]$A.hibernate }
        'feature' { return $A.state }
    }
}

function Set-Action($A, $Current) {
    switch ($A.type) {
        'registry' { Set-RegValue $A.path $A.name $A.value $A.kind }
        'service' {
            $mode = @{ Disabled = 'disabled'; Manual = 'demand'; Automatic = 'auto'; AutomaticDelayed = 'delayed-auto' }[[string]$A.startup]
            Set-ServiceStart $A.name $mode
            if ((Get-Prop $A 'stop' $false) -and $Current.running) {
                try { Stop-Service -Name $A.name -WarningAction SilentlyContinue }
                catch { Write-Log "    note: $($A.name) could not be stopped now, it stays off after a restart" Yellow }
            }
        }
        'task' {
            if ($A.enabled) { Enable-ScheduledTask -TaskPath $A.path -TaskName $A.name | Out-Null }
            else { Disable-ScheduledTask -TaskPath $A.path -TaskName $A.name | Out-Null }
        }
        'appx' { foreach ($pkg in @(Get-AppxPackage -Name $A.name)) { Remove-AppxPackage -Package $pkg.PackageFullName } }
        'power' {
            if (Get-Prop $A 'scheme') { & powercfg.exe /setactive $A.scheme; if ($LASTEXITCODE -ne 0) { throw 'powercfg /setactive failed' } }
            else { $v = 'off'; if ($A.hibernate) { $v = 'on' }; & powercfg.exe /hibernate $v; if ($LASTEXITCODE -ne 0) { throw 'powercfg /hibernate failed' } }
        }
        'feature' {
            if ($A.state -eq 'Disabled') { Disable-WindowsOptionalFeature -Online -FeatureName $A.name -NoRestart -WarningAction SilentlyContinue | Out-Null }
            else { Enable-WindowsOptionalFeature -Online -FeatureName $A.name -All -NoRestart -WarningAction SilentlyContinue | Out-Null }
        }
    }
}

function Restore-Action($A, $Old) {
    switch ($A.type) {
        'registry' { Restore-RegValue $A.path $A.name $Old }
        'service' {
            $mode = @{ 2 = 'auto'; 3 = 'demand'; 4 = 'disabled' }[[int]$Old.start]
            if ($Old.start -eq 2 -and $Old.delayed -eq 1) { $mode = 'delayed-auto' }
            Set-ServiceStart $A.name $mode
            $reg = "HKLM\SYSTEM\CurrentControlSet\Services\$($A.name)"
            if ($null -ne $Old.delayed) { Set-RegValue $reg 'DelayedAutostart' $Old.delayed 'DWord' }
            else { Restore-RegValue $reg 'DelayedAutostart' ([pscustomobject]@{ exists = $false; createdKeys = @() }) }
            if ($Old.running -and (Get-Service -Name $A.name).Status -ne 'Running') {
                try { Start-Service -Name $A.name -WarningAction SilentlyContinue }
                catch { Write-Log "    note: $($A.name) could not be started now, restart the PC" Yellow }
            }
        }
        'task' {
            if ($Old.enabled) { Enable-ScheduledTask -TaskPath $A.path -TaskName $A.name | Out-Null }
            else { Disable-ScheduledTask -TaskPath $A.path -TaskName $A.name | Out-Null }
        }
        'appx' {
            if (-not $Old.installed) { return }
            try { Add-AppxPackage -RegisterByFamilyName -MainPackage $Old.family }
            catch {
                $manifest = Join-Path $Old.location 'AppxManifest.xml'
                Add-AppxPackage -DisableDevelopmentMode -Register $manifest
            }
        }
        'power' {
            if (Get-Prop $A 'scheme') { & powercfg.exe /setactive $Old.scheme; if ($LASTEXITCODE -ne 0) { throw 'powercfg /setactive failed' } }
            else { $v = 'off'; if ($Old.hibernate) { $v = 'on' }; & powercfg.exe /hibernate $v; if ($LASTEXITCODE -ne 0) { throw 'powercfg /hibernate failed' } }
        }
        'feature' {
            if ($Old.state -eq 'Enabled') { Enable-WindowsOptionalFeature -Online -FeatureName $A.name -All -NoRestart -WarningAction SilentlyContinue | Out-Null }
            else { Disable-WindowsOptionalFeature -Online -FeatureName $A.name -NoRestart -WarningAction SilentlyContinue | Out-Null }
        }
    }
}

# A copy of the action with HKCU pointed at the desktop user.
function Get-LiveAction($A) {
    $copy = $A.PSObject.Copy()
    if ($copy.type -eq 'registry') { $copy.path = Resolve-RegPath $copy.path }
    return $copy
}

function Get-AccountSid { return [Security.Principal.WindowsIdentity]::GetCurrent().User.Value }

# A saved action. "HKCU" in it means the user of that run, who may not be the account running now.
function Get-SavedAction($A, [string]$RunSid) {
    $copy = $A.PSObject.Copy()
    if ($copy.type -eq 'registry' -and $copy.path -match '^HKCU\\' -and $RunSid -and $RunSid -ne (Get-AccountSid)) {
        $hive = [Microsoft.Win32.Registry]::Users.OpenSubKey($RunSid)
        if ($null -eq $hive) { throw 'these are settings of another user: sign in as that user first' }
        $hive.Close()
        $copy.path = 'HKU\' + $RunSid + $copy.path.Substring(4)
    }
    return $copy
}

# Only actions inside the test key may run without administrator rights.
function Test-Sandbox($Actions) {
    foreach ($a in @($Actions)) {
        if ($a.type -ne 'registry') { return $false }
        if (-not ([string]$a.path).StartsWith($script:Sandbox + '\', [StringComparison]::OrdinalIgnoreCase) -and
            [string]$a.path -ne $script:Sandbox) { return $false }
    }
    return $true
}

# ---------------------------------------------------------------- saved state

# Creates a folder that is protected from its first moment: nobody but administrators
# and the system can write in it. It fails if the folder is already there.
function New-SecureDir([string]$Path, [switch]$AdminsOnly) {
    if (Test-Path -LiteralPath $Path) { throw "$Path already exists" }
    $sddl = 'O:BAG:BAD:P(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)'
    if (-not $AdminsOnly) { $sddl += '(A;OICI;0x1200a9;;;BU)' }
    $acl = New-Object Security.AccessControl.DirectorySecurity
    $acl.SetSecurityDescriptorSddlForm($sddl)
    [void][IO.Directory]::CreateDirectory($Path, $acl)
    # CreateDirectory says nothing if somebody else was faster, so look again
    if (-not (Test-TrustedPath $Path)) { throw "$Path is not protected, stopping" }
}

# True if the file or folder belongs to administrators or the system, is no link,
# and nobody else may write to it.
function Test-TrustedPath([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { return $false }
    $trusted = @('S-1-5-32-544', 'S-1-5-18')
    $acl = Get-Acl -LiteralPath $Path
    if ($trusted -notcontains $acl.GetOwner([Security.Principal.SecurityIdentifier]).Value) { return $false }
    # everything except read, execute, read permissions and synchronize
    $harmless = 0x1200A9
    foreach ($rule in $acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])) {
        if ($rule.AccessControlType -ne 'Allow' -or $trusted -contains $rule.IdentityReference.Value) { continue }
        if ([int64]$rule.FileSystemRights -band (-bnot [int64]$harmless)) { return $false }
    }
    return $true
}

# The whole state folder: itself, runs, every run and every file in it.
function Test-TrustedState([string]$Dir) {
    if (-not (Test-TrustedPath $Dir)) { return $false }
    $root = Join-Path $Dir 'runs'
    if (-not (Test-Path -LiteralPath $root)) { return $true }
    if (-not (Test-TrustedPath $root)) { return $false }
    foreach ($run in @(Get-ChildItem -LiteralPath $root -Force)) {
        if (-not (Test-TrustedPath $run.FullName)) { return $false }
        if (-not $run.PSIsContainer) { continue }
        foreach ($file in @(Get-ChildItem -LiteralPath $run.FullName -Force)) {
            if (-not (Test-TrustedPath $file.FullName)) { return $false }
        }
    }
    return $true
}

# The default folder must be writable by administrators only, or a normal
# program could plant a fake "old value" that undo would write as admin.
function Initialize-StateDir([string]$Dir) {
    if ($Dir -ne $script:DefaultStateDir -or -not (Test-Admin)) {
        New-Item -ItemType Directory -Force -Path (Join-Path $Dir 'runs') | Out-Null
        return
    }
    if ((Test-Path -LiteralPath $Dir) -and -not (Test-TrustedState $Dir)) {
        $aside = $Dir + '.untrusted-' + (Get-Date -Format 'yyyyMMdd-HHmmss')
        Rename-Item -LiteralPath $Dir -NewName (Split-Path -Leaf $aside)
        Write-Log "WARNING: $Dir could be changed by normal programs. Moved to $aside." Yellow
    }
    if (-not (Test-Path -LiteralPath $Dir)) { New-SecureDir $Dir }
    $runs = Join-Path $Dir 'runs'
    if (-not (Test-Path -LiteralPath $runs)) { New-SecureDir $runs }
}

function Get-Runs([string]$StateDir) {
    $root = Join-Path $StateDir 'runs'
    if (-not (Test-Path -LiteralPath $root)) { return @() }
    $runs = @()
    foreach ($d in @(Get-ChildItem -LiteralPath $root -Directory | Sort-Object Name)) {
        $path = Join-Path $d.FullName 'state.json'
        $state = $null
        foreach ($p in $path, "$path.tmp", "$path.bak") {
            if (Test-Path -LiteralPath $p) { try { $state = Read-JsonFile $p; break } catch { } }
        }
        if ($null -eq $state) { Write-Log "WARNING: run $($d.Name) has no readable state file, skipped" Yellow; continue }
        $runs += [pscustomobject]@{ id = $d.Name; dir = $d.FullName; path = $path; state = $state }
    }
    return $runs
}

function New-Run([string]$StateDir, [string]$ProfileName) {
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $id = $stamp
    $n = 1
    while (Test-Path -LiteralPath (Join-Path $StateDir "runs\$id")) { $n++; $id = '{0}-{1:00}' -f $stamp, $n }
    $dir = Join-Path $StateDir "runs\$id"
    New-Item -ItemType Directory -Path $dir | Out-Null
    $state = [pscustomobject]@{
        schema = 1; runId = $id; profile = $ProfileName; build = (Get-OsBuild)
        userSid = $(if ($script:UserSid) { $script:UserSid } else { Get-AccountSid }); actions = [object[]]@()
    }
    return [pscustomobject]@{ id = $id; dir = $dir; path = (Join-Path $dir 'state.json'); state = $state }
}

function Invoke-CrashHook([string]$Point, [int]$Number, [bool]$IsSandbox) {
    if ($IsSandbox -and $env:DANIOS_TEST_CRASH -eq "${Point}:$Number") { [Environment]::Exit(9) }
}

function New-RestorePoint([string]$RunId) {
    try {
        $warn = @()
        Checkpoint-Computer -Description "Before DaniOS $RunId" -RestorePointType MODIFY_SETTINGS -WarningVariable warn -WarningAction SilentlyContinue
        if (@($warn).Count) { Write-Log "WARNING: no new restore point: $($warn[0])" Yellow }
        else { Write-Log 'System restore point created.' }
    } catch {
        Write-Log "WARNING: no system restore point (System Protection is probably off): $($_.Exception.Message)" Yellow
        Write-Log '         Continuing. DaniOS -Undo does not need it.' Yellow
    }
}

function Confirm-Go([string]$Question, [bool]$Yes) {
    if ($Yes) { return $true }
    try { $a = Read-Host "$Question (y/N)" } catch { throw 'BADARG cannot ask here, add -Yes' }
    return ($a -match '^(y|yes)$')
}

# ---------------------------------------------------------------- commands

function Invoke-List($Tweaks, [bool]$Json) {
    if ($Json) {
        # other letters as \uXXXX: the console code page of the reader then cannot damage them
        $text = ConvertTo-Json -InputObject ([object[]]@($Tweaks)) -Depth 8
        Write-Output ([regex]::Replace($text, '[^\x00-\x7F]', { param($m) '\u{0:x4}' -f [int][char]$m.Value }))
        return
    }
    $group = ''
    foreach ($t in $Tweaks) {
        if ($t.group -ne $group) { $group = $t.group; Write-Host ''; Write-Host "[$group]" }
        $p = @($t.profiles) -join ','
        if (-not $p) { $p = 'only with -Include' }
        Write-Host ('  {0,-28} {1,-7} {2,-18} {3}' -f $t.id, $t.risk, $p, $t.title)
    }
    Write-Host ''
    Write-Host "$(@($Tweaks).Count) tweaks."
}

function Invoke-Apply($Tweaks, [string]$ProfileName, [string]$StateDir, [bool]$WhatIf, [bool]$Yes) {
    $build = Get-OsBuild
    $plan = @()
    $failed = 0
    foreach ($t in $Tweaks) {
        if ($t.minBuild -gt $build) { Write-Host "- $($t.id): needs Windows build $($t.minBuild), this is $build. Skipped."; continue }
        $items = @()
        foreach ($raw in @($t.actions)) {
            $a = Get-LiveAction $raw
            if ($script:UserSid -and $a.type -eq 'appx') { Write-Host "- $($t.id): apps belong to the desktop user, not to this account. Skipped."; continue }
            try {
                $cur = Get-ActionState $a
                $skip = ($null -eq $cur) -or (Test-AtTarget $a $cur)
                $items += [pscustomobject]@{ action = $a; current = $cur; skip = $skip }
            } catch {
                Write-Host "- $($t.id): cannot read $(Get-ActionLabel $a): $($_.Exception.Message)" -ForegroundColor Red
                $failed++
            }
        }
        if (@($items).Count) { $plan += [pscustomobject]@{ tweak = $t; items = [object[]]$items } }
    }

    $changes = 0
    foreach ($p in $plan) {
        $todo = @($p.items | Where-Object { -not $_.skip })
        $changes += $todo.Count
        if ($todo.Count -eq 0 -and -not $WhatIf) { continue }
        Write-Host ''
        Write-Host "$($p.tweak.id) - $($p.tweak.title)  [risk: $($p.tweak.risk)]"
        Write-Host "  may break: $($p.tweak.breaks)"
        foreach ($i in $p.items) {
            $now = Format-State $i.action $i.current
            if ($i.skip) {
                if ($null -eq $i.current) { Write-Host "    skip: $(Get-ActionLabel $i.action): $now" }
                else { Write-Host "    ok already: $(Get-ActionLabel $i.action): $now" }
            } else {
                Write-Host "    change: $(Get-ActionLabel $i.action): $now -> $(Format-Target $i.action)"
                if ($i.action.type -eq 'appx') { Write-Host "      undo tries to bring the app back; if it cannot: $(Get-StoreLink $i.action)" }
            }
        }
    }
    Write-Host ''
    Write-Host "$changes change(s) in $(@($plan).Count) tweak(s)."
    if ($WhatIf) { Write-Host 'WhatIf: nothing was changed.'; if ($failed) { return 1 }; return 0 }
    if ($changes -eq 0) { Write-Host 'Nothing to do.'; if ($failed) { return 1 }; return 0 }

    $pending = @($plan | ForEach-Object { $_.items } | Where-Object { -not $_.skip } | ForEach-Object { $_.action })
    $sandbox = Test-Sandbox @($Tweaks | ForEach-Object { $_.actions })
    if (-not $sandbox -and -not (Test-Admin)) {
        Write-Host 'Administrator rights are needed. Start PowerShell with "Run as administrator".' -ForegroundColor Red
        return 3
    }
    if (-not (Confirm-Go "Apply $(@($pending).Count) change(s)?" $Yes)) { Write-Host 'Cancelled, nothing was changed.'; return 0 }

    Initialize-StateDir $StateDir
    $run = New-Run $StateDir $ProfileName
    $script:LogFile = Join-Path $run.dir 'log.txt'
    Write-Log "Run $($run.id), profile '$ProfileName'."
    if (-not $sandbox) { New-RestorePoint $run.id }
    Save-Json $run.state $run.path

    $number = 0
    $restart = $false
    foreach ($p in $plan) {
        $bad = $false
        foreach ($i in $p.items) {
            if ($i.skip) { continue }
            $a = $i.action
            try {
                # read again: another action of this run may have changed it
                $old = Get-ActionState $a
                if ($null -eq $old -or (Test-AtTarget $a $old)) { continue }
                if ($old.PSObject.Properties['state'] -and $old.state -eq 'unknown') { throw 'cannot read the feature state' }
                if ($a.type -eq 'service' -and $old.start -lt 2) { throw 'boot and system drivers are never changed' }
                if ($a.type -eq 'power' -and (Get-Prop $a 'scheme') -and -not ((& powercfg.exe /list) -match $a.scheme)) {
                    Write-Log "  $($p.tweak.id): that power plan does not exist on this PC, skipped"; continue
                }
                $number++
                $rec = [pscustomobject]@{
                    n = $number; tweak = $p.tweak.id; action = $a; old = $old; new = $null
                    status = 'pending'; undone = $false; note = ''
                }
                $run.state.actions = [object[]](@($run.state.actions) + $rec)
                Save-Json $run.state $run.path          # old value is on disk before the change
                Invoke-CrashHook 'before' $number $sandbox
                try {
                    if ($a.type -eq 'feature') { Write-Log "  $(Get-ActionLabel $a): Windows is working on it, this can take a few minutes..." }
                    Set-Action $a $old
                    Invoke-CrashHook 'after' $number $sandbox
                    $rec.new = Get-ActionState $a
                    if ((Get-StateKey $a $rec.new) -cne (Get-TargetKey $a)) { throw "value did not change (now $(Format-State $a $rec.new))" }
                    $rec.status = 'done'
                    Write-Log "  ok   $($p.tweak.id): $(Get-ActionLabel $a)"
                    if ($p.tweak.restart) { $restart = $true }
                } catch {
                    $rec.status = 'failed'
                    $rec.note = $_.Exception.Message
                    throw
                } finally { Save-Json $run.state $run.path }
            } catch {
                $bad = $true
                Write-Log "  FAIL $($p.tweak.id): $(Get-ActionLabel $a): $($_.Exception.Message)" Red
            }
        }
        if ($bad) { $failed++ }
    }
    Write-Log ''
    Write-Log "Done. $failed tweak(s) had a failure. Undo with: DaniOS.ps1 -Undo $($run.id)"
    if ($restart) { Write-Log 'Restart the PC (or sign out and in) so everything takes effect.' Yellow }
    if ($failed) { return 1 }
    return 0
}

function Get-OpenActions($Run) {
    return @(@($Run.state.actions) | Where-Object { -not $_.undone })
}

function Invoke-Undo([string]$StateDir, [string]$Which, [bool]$WhatIf, [bool]$Yes) {
    if ($StateDir -eq $script:DefaultStateDir -and (Test-Path -LiteralPath $StateDir) -and -not (Test-TrustedState $StateDir)) {
        throw "$StateDir can be changed by normal programs, so its contents cannot be trusted"
    }
    $runs = @(Get-Runs $StateDir)
    $open = @($runs | Where-Object { @(Get-OpenActions $_).Count -gt 0 })
    switch ($Which) {
        'all' { $selected = @($open | Sort-Object id -Descending) }
        'last' { $selected = @($open | Sort-Object id -Descending | Select-Object -First 1) }
        default {
            if (@($runs | Where-Object { $_.id -eq $Which }).Count -eq 0) { throw "BADARG no run with id $Which" }
            $selected = @($open | Where-Object { $_.id -eq $Which })
        }
    }
    if ($selected.Count -eq 0) { Write-Host 'Nothing to undo.'; return 0 }

    $actions = @($selected | ForEach-Object { Get-OpenActions $_ })
    $sandbox = Test-Sandbox @($actions | ForEach-Object { $_.action })
    # the saved file is data: never let it reach something DaniOS must not touch
    $forbidden = Get-Forbidden
    foreach ($r in $actions) {
        $why = Test-ActionAllowed $r.action $forbidden
        if ($why) { throw "state file asks for a forbidden change ($why), stopping" }
    }
    Write-Host "Undo $($actions.Count) change(s) from: $(@($selected | ForEach-Object { $_.id }) -join ', ')"
    if (-not $WhatIf) {
        if (-not $sandbox -and -not (Test-Admin)) { Write-Host 'Administrator rights are needed.' -ForegroundColor Red; return 3 }
        if (-not (Confirm-Go 'Restore the old values?' $Yes)) { Write-Host 'Cancelled.'; return 0 }
    }

    $failed = 0
    foreach ($run in $selected) {
        if (-not $WhatIf) { $script:LogFile = Join-Path $run.dir 'log.txt' }
        Write-Log "Run $($run.id) (profile '$($run.state.profile)'):"
        $otherUser = ([string]$run.state.userSid -ne (Get-AccountSid))
        $mine = @{}
        foreach ($r in Get-OpenActions $run) { $mine[(Get-ActionLabel $r.action)] = $true }
        foreach ($later in @($open | Where-Object { $_.id -gt $run.id -and @($selected | ForEach-Object { $_.id }) -notcontains $_.id })) {
            if (@(Get-OpenActions $later | Where-Object { $mine.ContainsKey((Get-ActionLabel $_.action)) }).Count) {
                Write-Log "  WARNING: the newer run $($later.id) changed some of the same things; undo it too" Yellow
            }
        }
        $records = @(Get-OpenActions $run)
        [Array]::Reverse($records)
        foreach ($r in $records) {
            $a = $r.action
            try {
                if ($a.type -eq 'appx' -and $otherUser) { throw 'apps can only be restored from the account that owns them' }
                $a = Get-SavedAction $r.action $run.state.userSid
                $cur = Get-ActionState $a
                if ($null -eq $cur) { throw 'it does not exist on this PC any more' }
                $now = Get-StateKey $a $cur
                $was = Get-StateKey $a $r.old
                $expected = Get-TargetKey $a
                if ($r.status -eq 'done' -and $null -ne $r.new) { $expected = Get-StateKey $a $r.new }
                if ($now -cne $was -and $now -cne $expected) {
                    Write-Log "  NOTE $(Get-ActionLabel $a): changed by someone else after us (now $(Format-State $a $cur)), restoring anyway" Yellow
                }
                if ($WhatIf) { Write-Log "  restore $(Get-ActionLabel $a): $(Format-State $a $cur) -> $(Format-State $a $r.old)"; continue }
                # registry and services are always restored: it also removes keys we created
                if ($a.type -eq 'feature' -and $now -cne $was) { Write-Log "  $(Get-ActionLabel $a): Windows is working on it, this can take a few minutes..." }
                if ($now -cne $was -or $a.type -eq 'registry' -or $a.type -eq 'service') { Restore-Action $a $r.old }
                $after = Get-ActionState $a
                if ((Get-StateKey $a $after) -cne $was) { throw "still $(Format-State $a $after)" }
                $r.undone = $true
                Write-Log "  restored $(Get-ActionLabel $a)"
            } catch {
                $failed++
                Write-Log "  FAIL $(Get-ActionLabel $a): $($_.Exception.Message)" Red
                if ($a.type -eq 'appx' -and -not $WhatIf) {
                    Write-Log "       install it from the Store: $(Get-StoreLink $a)" Yellow
                    # nothing more we can do; do not block older runs behind it
                    if (-not $otherUser) { $r.undone = $true; $r.note = 'reinstall from the Store' }
                }
            }
            if (-not $WhatIf) { Save-Json $run.state $run.path }
        }
    }
    if ($WhatIf) { Write-Host 'WhatIf: nothing was changed.'; return 0 }
    Write-Log "Undo finished, $failed problem(s). A restart may be needed."
    if ($failed) { return 1 }
    return 0
}

function Invoke-Status([string]$StateDir) {
    $runs = @(Get-Runs $StateDir)
    if ($runs.Count -eq 0) { Write-Host "No DaniOS runs found in $StateDir."; return 0 }
    foreach ($run in $runs) {
        $all = @($run.state.actions)
        $open = @(Get-OpenActions $run)
        $inPlace = 0
        foreach ($r in $open) {
            try {
                $a = Get-SavedAction $r.action $run.state.userSid
                $c = Get-ActionState $a
                if ($null -ne $c -and (Get-StateKey $a $c) -ceq (Get-TargetKey $a)) { $inPlace++ }
            } catch { }
        }
        $bad = @($all | Where-Object { $_.status -ne 'done' }).Count
        Write-Host ("{0}  profile={1,-7} changes={2} undone={3} failed_or_interrupted={4} still_in_place={5}/{6}" -f `
            $run.id, $run.state.profile, $all.Count, ($all.Count - $open.Count), $bad, $inPlace, $open.Count)
    }
    return 0
}

# ---------------------------------------------------------------- arguments

function Get-Options([object[]]$Raw) {
    $o = @{
        List = $false; Json = $false; Apply = $false; Undo = $false; Status = $false; WhatIf = $false; Yes = $false
        Profile = ''; Include = @(); Exclude = @(); UndoTarget = ''
        TweakDir = (Join-Path $script:Here 'tweaks'); StateDir = $script:DefaultStateDir
    }
    $i = 0
    $n = @($Raw).Count
    while ($i -lt $n) {
        $token = [string]$Raw[$i]
        if ($token -notmatch '^-([A-Za-z]+):?$') { throw "BADARG unexpected argument: $token" }
        $name = $Matches[1]
        $next = $null
        if ($i + 1 -lt $n -and -not ([string]$Raw[$i + 1]).StartsWith('-')) { $next = $Raw[$i + 1] }
        if (@('List', 'Json', 'Apply', 'Status', 'WhatIf', 'Yes') -contains $name) { $o[$name] = $true }
        elseif ($name -eq 'Undo') {
            $o.Undo = $true
            if ($null -ne $next) { $o.UndoTarget = [string]$next; $i++ }
        }
        elseif (@('Profile', 'Include', 'Exclude', 'TweakDir', 'StateDir') -contains $name) {
            if ($null -eq $next) { throw "BADARG -$name needs a value" }
            $i++
            if ($name -eq 'Include' -or $name -eq 'Exclude') {
                $o[$name] = @($o[$name]) + @(@($next) | ForEach-Object { ([string]$_) -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
                # "a, b" typed with -File arrives as two arguments
                while ($i + 1 -lt $n -and -not ([string]$Raw[$i + 1]).StartsWith('-')) {
                    $i++
                    $o[$name] += @(([string]$Raw[$i]) -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ })
                }
            } else { $o[$name] = [string]$next }
        }
        else { throw "BADARG unknown argument: -$name" }
        $i++
    }
    $commands = @(@($o.List, $o.Apply, $o.Undo, $o.Status) | Where-Object { $_ })
    if ($commands.Count -ne 1) { throw 'BADARG give exactly one of -List, -Apply, -Undo, -Status' }
    if ($o.Profile) {
        $match = @($script:Profiles | Where-Object { $_ -eq $o.Profile })
        if ($match.Count -eq 0) { throw "BADARG unknown profile: $($o.Profile)" }
        $o.Profile = $match[0]
    }
    if ($o.Apply -and -not $o.Profile -and @($o.Include).Count -eq 0) { throw 'BADARG -Apply needs -Profile (Safe, Gaming, Lean or Lite)' }
    if (-not $o.UndoTarget) { $o.UndoTarget = 'last' }
    $o.StateDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($o.StateDir)
    $o.TweakDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($o.TweakDir)
    return $o
}

function Invoke-Main([object[]]$Raw) {
    try {
        $o = Get-Options $Raw
        $script:UserSid = Get-OtherUserSid
        if ($script:UserSid -and -not $o.List) {
            $msg = "WARNING: this runs as another account than the one signed in to the desktop. User settings go to the desktop user ($($script:UserSid)); app removal is skipped."
            Write-Host $msg -ForegroundColor Yellow
        }
        if ($o.Status) { return (Invoke-Status $o.StateDir) }
        $lock = $null
        if (-not $o.List -and -not $o.WhatIf) {
            # one run at a time per state folder
            $lock = New-Object Threading.Mutex($false, ('DaniOS-' + ($o.StateDir.ToLower() -replace '[^a-z0-9]', '_')))
            try { if (-not $lock.WaitOne(0)) { Write-Host 'Another DaniOS run is active.' -ForegroundColor Red; return 1 } }
            catch [Threading.AbandonedMutexException] { }
        }
        try {
            if ($o.Undo) { return (Invoke-Undo $o.StateDir $o.UndoTarget $o.WhatIf $o.Yes) }
            $tweaks = @(Get-Tweaks $o.TweakDir)
            if ($o.List) {
                if ($o.Profile -or @($o.Include).Count -or @($o.Exclude).Count) {
                    if (-not $o.Profile -and -not @($o.Include).Count) { $o.Include = @($tweaks | ForEach-Object { $_.id }) }
                    $tweaks = @(Select-Tweaks $tweaks $o.Profile $o.Include $o.Exclude)
                }
                Invoke-List $tweaks $o.Json
                return 0
            }
            $selected = @(Select-Tweaks $tweaks $o.Profile $o.Include $o.Exclude)
            $name = $o.Profile
            if (-not $name) { $name = 'custom' }
            return (Invoke-Apply $selected $name $o.StateDir $o.WhatIf $o.Yes)
        } finally { if ($null -ne $lock) { $lock.Dispose() } }
    } catch {
        $m = $_.Exception.Message
        if ($m.StartsWith('BADARG ')) {
            Write-Host ('Error: ' + $m.Substring(7)) -ForegroundColor Red
            Write-Host 'Usage: DaniOS.ps1 -List [-Json] | -Apply -Profile <Safe|Gaming|Lean|Lite> [-Include id,..] [-Exclude id,..] [-WhatIf] [-Yes] | -Undo [last|all|<run id>] | -Status'
            return 2
        }
        Write-Log "Error: $m" Red
        return 1
    }
}

# dot-sourcing (the tests, the doc generator) only loads the functions
if ($MyInvocation.InvocationName -ne '.') {
    $result = @(Invoke-Main $args)
    # everything but the last item is real output (-List -Json)
    if ($result.Count -gt 1) { $result[0..($result.Count - 2)] | Write-Output }
    exit [int]$result[-1]
}
