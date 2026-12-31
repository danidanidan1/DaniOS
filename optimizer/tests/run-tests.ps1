# DaniOS optimizer tests. No Pester. Writes only under HKCU:\Software\DaniOS-test and a temp folder,
# and removes both. Exit code 0 = all passed.
$ErrorActionPreference = 'Stop'
$opt = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$engine = Join-Path $opt 'DaniOS.ps1'
. $engine

$script:Passed = 0
$script:Failed = 0
function Check([string]$Name, $Condition) {
    if ($Condition) { $script:Passed++ }
    else { $script:Failed++; Write-Host "FAIL: $Name" -ForegroundColor Red }
}

# own subkey, so another test run at the same time cannot disturb this one
$RootPs = 'HKCU:\Software\DaniOS-test'
$KeyPs = "$RootPs\opt-$PID"
$Key = "HKCU\Software\DaniOS-test\opt-$PID"

$Work = Join-Path ([IO.Path]::GetTempPath()) ('danios-test-' + $PID)

function Run([string[]]$Arguments) {
    $old = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $out = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $engine @Arguments 2>&1 | Out-String
    $code = $LASTEXITCODE
    $ErrorActionPreference = $old
    return [pscustomobject]@{ code = $code; out = $out }
}

# removes our subkey, and the shared test key too when nothing else is in it
function Reset-Key {
    if (Test-Path $KeyPs) { Remove-Item $KeyPs -Recurse -Force }
    if (Test-Path $RootPs) {
        $r = Get-Item $RootPs
        if ($r.SubKeyCount -eq 0 -and $r.ValueCount -eq 0) { Remove-Item $RootPs -Force }
    }
}

# every key and value under the test key, as one text
function Get-Dump {
    if (-not (Test-Path $KeyPs)) { return '<no key>' }
    $keys = @(Get-Item $KeyPs) + @(Get-ChildItem $KeyPs -Recurse)
    $lines = foreach ($k in $keys) {
        "[$($k.Name)]"
        foreach ($n in @($k.GetValueNames() | Sort-Object)) {
            $v = $k.GetValue($n, $null, 'DoNotExpandEnvironmentNames')
            "$n|$($k.GetValueKind($n))|$(@($v) -join ',')"
        }
    }
    return ($lines | Sort-Object) -join "`n"
}

function Act([string]$Sub, [string]$Name, [string]$Kind, $Value) {
    $p = $Key
    if ($Sub) { $p = "$Key\$Sub" }
    return @{ type = 'registry'; path = $p; name = $Name; kind = $Kind; value = $Value }
}

function New-Case([string]$Name, [object[]]$Tweaks) {
    $dir = Join-Path $Work $Name
    New-Item -ItemType Directory -Force -Path (Join-Path $dir 'tweaks'), (Join-Path $dir 'state') | Out-Null
    $list = foreach ($t in $Tweaks) {
        [ordered]@{ id = $t.id; title = 'test'; why = 'test'; risk = 'none'; breaks = 'nothing'; profiles = @('Safe')
            minBuild = 0; restart = $false; actions = [object[]]$t.actions }
    }
    Save-Json ([object[]]@($list)) (Join-Path $dir 'tweaks\t.json')
    return @('-TweakDir', (Join-Path $dir 'tweaks'), '-StateDir', (Join-Path $dir 'state'))
}

function Get-States([string[]]$CaseArgs) { return @(Get-Runs $CaseArgs[3]) }

try {
    New-Item -ItemType Directory -Force -Path $Work | Out-Null
    Reset-Key

    Write-Host '== sources'
    foreach ($f in @(Get-ChildItem $opt -Recurse -Include *.ps1, *.json)) {
        $bytes = [IO.File]::ReadAllBytes($f.FullName)
        if ($f.Extension -eq '.ps1') {
            Check "ASCII only: $($f.Name)" (@($bytes | Where-Object { $_ -gt 127 }).Count -eq 0)
            $errors = $null
            [void][Management.Automation.Language.Parser]::ParseFile($f.FullName, [ref]$null, [ref]$errors)
            Check "parses: $($f.Name)" (@($errors).Count -eq 0)
        }
    }

    Write-Host '== tweak files'
    $files = @(Get-ChildItem (Join-Path $opt 'tweaks') -Filter *.json)
    $expected = 'apps', 'background', 'gaming', 'interface', 'lowmemory', 'privacy', 'storage'
    Check 'all groups present' ((@($files | ForEach-Object { $_.BaseName } | Sort-Object) -join ',') -eq ($expected -join ','))
    $ids = @()
    foreach ($f in $files) {
        foreach ($t in @(Read-JsonFile $f.FullName)) {
            $e = @(Test-TweakShape $t)
            Check "schema $($f.Name) $(Get-Prop $t 'id' '?'): $($e -join '; ')" ($e.Count -eq 0)
            $ids += $t.id
        }
    }
    foreach ($t in @(Get-Tweaks (Join-Path $opt 'tweaks'))) {
        $missing = @('title_ro', 'why_ro', 'breaks_ro' | Where-Object { -not [string](Get-Prop $t $_ '') })
        Check "Romanian texts: $($t.id) $($missing -join ', ')" ($missing.Count -eq 0)
    }
    Check 'no duplicate ids' (@($ids | Group-Object | Where-Object { $_.Count -gt 1 }).Count -eq 0)
    $tweaks = @(Get-Tweaks (Join-Path $opt 'tweaks'))
    Check 'loads all tweaks' ($tweaks.Count -eq $ids.Count)
    $safe = @($tweaks | Where-Object { @($_.profiles) -contains 'Safe' })
    foreach ($t in $safe) {
        Check "Safe is inside Gaming and Lean: $($t.id)" ((@($t.profiles) -contains 'Gaming') -and (@($t.profiles) -contains 'Lean'))
        Check "Safe removes no app: $($t.id)" (@($t.actions | Where-Object { $_.type -eq 'appx' }).Count -eq 0)
        Check "Safe has no medium risk: $($t.id)" ($t.risk -ne 'medium')
    }
    foreach ($t in @($tweaks | Where-Object { @($_.profiles) -contains 'Gaming' -and @($_.profiles) -notcontains 'Safe' })) {
        Check "Gaming adds only gaming tweaks: $($t.id)" ($t.group -eq 'gaming')
    }

    Write-Host '== forbidden list'
    # written out again here on purpose, so weakening forbidden.json is noticed
    $deny = 'WinDefend|WdNisSvc|\bSense\b|SecurityHealth|wscsvc|wuauserv|UsoSvc|WaaSMedic|mpssvc|\bBFE\b|SmartScreen|EnableLUA|ConsentPrompt|DeviceGuard|HypervisorEnforced|Windows Defender|WindowsUpdate|FirewallPolicy|FeatureSettingsOverride|PagingFiles|NetworkThrottlingIndex|SystemResponsiveness|bcdedit|useplatformclock|WindowsStore|DesktopAppInstaller|WebView|Xbox|GamingServices|EasyAntiCheat|BEService|\bvgk\b'
    $all = ($tweaks | ForEach-Object { ConvertTo-Json -InputObject ([object[]]@($_.actions)) -Depth 5 -Compress }) -join "`n"
    Check 'no forbidden name in any action' ($all -notmatch $deny)
    $forbidden = Get-Forbidden
    $bad = @(
        @{ type = 'service'; name = 'WinDefend'; startup = 'Disabled' }, @{ type = 'service'; name = 'wuauserv'; startup = 'Manual' },
        @{ type = 'service'; name = 'mpssvc'; startup = 'Disabled' },
        @{ type = 'registry'; path = 'HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'; name = 'EnableLUA' },
        @{ type = 'registry'; path = 'HKLM\SOFTWARE\Policies\Microsoft\Windows\System'; name = 'EnableSmartScreen' },
        @{ type = 'registry'; path = 'HKLM\SYSTEM\CurrentControlSet\Control\DeviceGuard'; name = 'EnableVirtualizationBasedSecurity' },
        @{ type = 'registry'; path = 'HKLM\SYSTEM\CurrentControlSet\Services\WinDefend'; name = 'Start' },
        @{ type = 'registry'; path = 'HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU'; name = 'NoAutoUpdate' },
        @{ type = 'appx'; name = 'Microsoft.WindowsStore' }, @{ type = 'appx'; name = 'Microsoft.XboxIdentityProvider' },
        @{ type = 'appx'; name = 'Microsoft.HEVCVideoExtension' },
        @{ type = 'task'; path = '\Microsoft\Windows\Windows Defender\'; name = 'Windows Defender Scheduled Scan' },
        @{ type = 'feature'; name = 'Windows-Defender-ApplicationGuard' }
    )
    foreach ($b in $bad) {
        $o = New-Object psobject -Property $b
        Check "engine refuses $($b.type) $($b['name'])" ([bool](Test-ActionAllowed $o $forbidden))
    }
    $case = New-Case 'forbidden' @(@{ id = 'x'; actions = @(@{ type = 'service'; name = 'WinDefend'; startup = 'Disabled' }) })
    Check 'a forbidden tweak file is rejected with code 2' ((Run (@('-List') + $case)).code -eq 2)

    Write-Host '== arguments'
    foreach ($a in @('-Nope'), @('-Apply'), @('-Apply', '-Profile', 'Turbo'), @('-List', '-Status'), @('stray'), @('-Apply', '-Profile', 'Safe', '-Include', 'no-such-id', '-WhatIf')) {
        Check "exit 2 for: $a" ((Run $a).code -eq 2)
    }
    $r = Run @('-List', '-Json')
    $parsed = ConvertFrom-Json -InputObject $r.out
    Check '-List -Json is valid JSON with all tweaks' ($r.code -eq 0 -and @($parsed).Count -eq $tweaks.Count)
    $same = @($parsed | Where-Object { $p = $_; $t = @($tweaks | Where-Object { $_.id -eq $p.id })[0]; $p.title_ro -ceq $t.title_ro -and $p.why_ro -ceq $t.why_ro -and $p.breaks_ro -ceq $t.breaks_ro })
    Check '-List -Json passes the Romanian texts on unharmed' ($same.Count -eq $tweaks.Count -and $r.out -match '\\u0219' -and $r.out -notmatch '[^\x00-\x7F]')

    Write-Host '== apply and undo: every type, new and existing values, missing keys'
    Reset-Key
    New-Item "$KeyPs\Old" -Force | Out-Null
    $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Software\DaniOS-test\opt-$PID\Old", $true)
    $k.SetValue('d', 5, 'DWord'); $k.SetValue('big', [BitConverter]::ToInt32([byte[]](255, 255, 255, 255), 0), 'DWord')
    $k.SetValue('q', [long]9000000000000, 'QWord'); $k.SetValue('s', 'hello', 'String'); $k.SetValue('empty', '', 'String')
    $k.SetValue('e', '%TEMP%\x', 'ExpandString'); $k.SetValue('m', [string[]]('a', 'b'), 'MultiString')
    $k.SetValue('m1', [string[]]@('one'), 'MultiString'); $k.SetValue('b', [byte[]](1, 2, 255), 'Binary')
    $k.SetValue('b1', [byte[]]@(7), 'Binary'); $k.SetValue('type', 'was a string', 'String'); $k.SetValue('', 'default', 'String')
    $k.Close()
    $before = Get-Dump
    $actions = @(
        (Act 'Old' 'd' 'DWord' 1), (Act 'Old' 'big' 'DWord' 0), (Act 'Old' 'q' 'QWord' 12), (Act 'Old' 's' 'String' 'bye'),
        (Act 'Old' 'empty' 'String' 'full'), (Act 'Old' 'e' 'ExpandString' '%WINDIR%'), (Act 'Old' 'm' 'MultiString' @('c')),
        (Act 'Old' 'm1' 'MultiString' @()), (Act 'Old' 'b' 'Binary' @(9)), (Act 'Old' 'b1' 'Binary' @()),
        (Act 'Old' 'type' 'DWord' 3), (Act 'Old' '' 'String' 'new default'),
        (Act 'Old' 'newD' 'DWord' 4294967295), (Act 'Old' 'newQ' 'QWord' 1), (Act 'Old' 'newS' 'String' 'x'),
        (Act 'Old' 'newE' 'ExpandString' '%TEMP%'), (Act 'Old' 'newM' 'MultiString' @('z', 'y')), (Act 'Old' 'newB' 'Binary' @(0, 128)),
        (Act 'Missing\Deep\Er' 'v' 'DWord' 1), (Act 'Missing\Other' 'w' 'String' 'w')
    )
    $case = New-Case 'round' @(@{ id = 'round'; actions = $actions })
    $w = Run (@('-Apply', '-Profile', 'Safe', '-WhatIf') + $case)
    Check 'WhatIf changes nothing' ($w.code -eq 0 -and (Get-Dump) -ceq $before -and @(Get-States $case).Count -eq 0)
    $r = Run (@('-Apply', '-Profile', 'Safe', '-Yes') + $case)
    Check "apply exit 0: $($r.out)" ($r.code -eq 0)
    Check 'apply changed the key' ((Get-Dump) -cne $before)
    Check 'values were written' ((Get-ItemProperty "$KeyPs\Missing\Deep\Er").v -eq 1 -and (Get-ItemProperty "$KeyPs\Old").d -eq 1)
    $state = @(Get-States $case)
    Check 'one run saved with all changes' ($state.Count -eq 1 -and @($state[0].state.actions).Count -eq $actions.Count)
    Check 'status works' ((Run (@('-Status') + $case)).out -match "still_in_place=$($actions.Count)/$($actions.Count)")
    $again = Run (@('-Apply', '-Profile', 'Safe', '-Yes') + $case)
    Check 'second apply does nothing' ($again.code -eq 0 -and $again.out -match 'Nothing to do' -and @(Get-States $case).Count -eq 1)
    $r = Run (@('-Undo', '-Yes') + $case)
    Check "undo exit 0: $($r.out)" ($r.code -eq 0)
    Check "undo restores exactly:`n$(Get-Dump)`n---`n$before" ((Get-Dump) -ceq $before)
    Check 'nothing left to undo' ((Run (@('-Undo', '-Yes') + $case)).out -match 'Nothing to undo')

    Write-Host '== missing test key is removed again'
    Reset-Key
    $case = New-Case 'nokey' @(@{ id = 'nokey'; actions = @((Act 'A\B' 'v' 'DWord' 1), (Act 'A\B' 'w' 'DWord' 2), (Act 'A' 'u' 'DWord' 3)) })
    [void](Run (@('-Apply', '-Profile', 'Safe', '-Yes') + $case))
    [void](Run (@('-Undo', '-Yes') + $case))
    Check 'keys we created are gone' (-not (Test-Path $KeyPs))

    Write-Host '== changed by someone else'
    Reset-Key
    New-Item $KeyPs -Force | Out-Null
    Set-ItemProperty $KeyPs -Name d -Value 5 -Type DWord
    $case = New-Case 'other' @(@{ id = 'other'; actions = @((Act '' 'd' 'DWord' 1)) })
    [void](Run (@('-Apply', '-Profile', 'Safe', '-Yes') + $case))
    Set-ItemProperty $KeyPs -Name d -Value 77 -Type DWord
    $r = Run (@('-Undo', '-Yes') + $case)
    Check 'reported' ($r.out -match 'changed by someone else')
    Check 'and still restored' ((Get-ItemProperty $KeyPs).d -eq 5)

    Write-Host '== several runs, reverse order'
    Reset-Key
    New-Item $KeyPs -Force | Out-Null
    Set-ItemProperty $KeyPs -Name d -Value 1 -Type DWord
    $c1 = New-Case 'multi' @(@{ id = 'two'; actions = @((Act '' 'd' 'DWord' 2)) })
    [void](Run (@('-Apply', '-Profile', 'Safe', '-Yes') + $c1))
    [void](New-Case 'multi' @(@{ id = 'three'; actions = @((Act '' 'd' 'DWord' 3)) }))
    [void](Run (@('-Apply', '-Profile', 'Safe', '-Yes') + $c1))
    Check 'two runs' (@(Get-States $c1).Count -eq 2)
    [void](Run (@('-Undo', 'last', '-Yes') + $c1))
    Check 'undo last goes one step back' ((Get-ItemProperty $KeyPs).d -eq 2)
    [void](Run (@('-Apply', '-Profile', 'Safe', '-Yes') + $c1))
    [void](Run (@('-Undo', 'all', '-Yes') + $c1))
    Check 'undo all goes to the start' ((Get-ItemProperty $KeyPs).d -eq 1)
    Check 'unknown run id exit 2' ((Run (@('-Undo', '19990101-000000', '-Yes') + $c1)).code -eq 2)

    Write-Host '== crash half way'
    foreach ($point in 'before:1', 'after:1', 'before:2', 'after:2', 'after:3') {
        Reset-Key
        New-Item $KeyPs -Force | Out-Null
        Set-ItemProperty $KeyPs -Name a -Value 10 -Type DWord
        Set-ItemProperty $KeyPs -Name b -Value 'ten' -Type String
        $before = Get-Dump
        $case = New-Case ('crash-' + $point.Replace(':', '-')) @(@{ id = 'crash'; actions = @((Act '' 'a' 'DWord' 1), (Act 'New' 'n' 'DWord' 1), (Act '' 'b' 'String' 'one')) })
        $env:DANIOS_TEST_CRASH = $point
        try { $r = Run (@('-Apply', '-Profile', 'Safe', '-Yes') + $case) } finally { $env:DANIOS_TEST_CRASH = $null }
        Check "$point stopped hard" ($r.code -eq 9)
        $r = Run (@('-Undo', '-Yes') + $case)
        Check "$point undo ok: $($r.out)" ($r.code -eq 0)
        Check "$point restored exactly" ((Get-Dump) -ceq $before)
    }

    Write-Host '== one tweak fails, the others go on'
    Reset-Key
    New-Item $KeyPs -Force | Out-Null
    $case = New-Case 'fail' @(
        @{ id = 'broken'; actions = @((Act ('x' * 300) 'v' 'DWord' 1)) },
        @{ id = 'fine'; actions = @((Act '' 'ok' 'DWord' 1)) })
    $r = Run (@('-Apply', '-Profile', 'Safe', '-Yes') + $case)
    Check "exit 1: $($r.out)" ($r.code -eq 1)
    Check 'the good tweak was applied' ((Get-ItemProperty $KeyPs).ok -eq 1)
    Check 'undo after a failure' ((Run (@('-Undo', '-Yes') + $case)).code -eq 0)

    Write-Host '== a value that is already better is left alone'
    Reset-Key
    New-Item $KeyPs -Force | Out-Null
    Set-ItemProperty $KeyPs -Name d -Value 0 -Type DWord
    $act = Act '' 'd' 'DWord' 1
    $act.alsoOk = @(0)
    $case = New-Case 'alsook' @(@{ id = 'alsook'; actions = @($act) })
    $r = Run (@('-Apply', '-Profile', 'Safe', '-Yes') + $case)
    Check 'alsoOk keeps the value' ($r.code -eq 0 -and (Get-ItemProperty $KeyPs).d -eq 0)

    Write-Host '== include and exclude'
    Reset-Key
    $case = New-Case 'inc' @(@{ id = 'one'; actions = @((Act '' 'one' 'DWord' 1)) }, @{ id = 'two'; actions = @((Act '' 'two' 'DWord' 1)) }, @{ id = 'three'; actions = @((Act '' 'three' 'DWord' 1)) })
    $r = Run (@('-Apply', '-Profile', 'Safe', '-Exclude', 'one,three', '-Yes') + $case)
    $p = Get-ItemProperty $KeyPs
    Check 'exclude' ($r.code -eq 0 -and $p.two -eq 1 -and $null -eq $p.PSObject.Properties['one'] -and $null -eq $p.PSObject.Properties['three'])

    Write-Host '== admin rule'
    $inside = New-Object psobject -Property @{ type = 'registry'; path = "$Key\a" }
    $outside = New-Object psobject -Property @{ type = 'registry'; path = 'HKCU\Software\DaniOS-testX' }
    Check 'test key needs no admin' (Test-Sandbox @($inside))
    Check 'anything else needs admin' (-not (Test-Sandbox @($inside, $outside)))

    Write-Host '== TWEAKS.md is up to date'
    $tmp = Join-Path $Work 'TWEAKS.md'
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $opt 'make-docs.ps1') -Out $tmp | Out-Null
    $have = Join-Path $opt 'TWEAKS.md'
    Check 'run make-docs.ps1 after changing tweaks' ((Test-Path $have) -and ([IO.File]::ReadAllText($have).Replace("`r", '') -ceq [IO.File]::ReadAllText($tmp)))
}
finally {
    Reset-Key
    if (Test-Path $Work) { Remove-Item -LiteralPath $Work -Recurse -Force }
}

Check 'test key removed' (-not (Test-Path $KeyPs))
Write-Host ''
Write-Host "$script:Passed passed, $script:Failed failed."
if ($script:Failed) { exit 1 }
exit 0
