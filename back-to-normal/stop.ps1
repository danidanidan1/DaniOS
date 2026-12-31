# Stops the DaniOS programs that run from one folder. Used by the other scripts.
# Programs started from any other folder are left alone.

Add-Type -Namespace DaniOS -Name Win -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("user32.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
public static extern System.IntPtr FindWindowW(string cls, string title);
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern uint GetWindowThreadProcessId(System.IntPtr hwnd, out uint pid);
'@

function Get-DaniProcess([string]$Folder) {
    Get-Process -Name DaniMixer, DaniTasks -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and (Split-Path $_.Path -Parent).TrimEnd('\') -ieq $Folder.TrimEnd('\') }
}

function Stop-DaniOS([string]$Folder) {
    $mine = @(Get-DaniProcess $Folder)
    if ($mine.Count -eq 0) { return }

    # The main program: --quit ends it cleanly (tray icon, wallpaper, desktop icons, taskbar).
    # --quit reaches whichever copy is running, so only use it when that copy is the one in this folder.
    $window = [DaniOS.Win]::FindWindowW('DaniMixer', [NullString]::Value)
    if ($window -ne [IntPtr]::Zero) {
        [uint32]$owner = 0
        [void][DaniOS.Win]::GetWindowThreadProcessId($window, [ref]$owner)
        if ($mine | Where-Object { $_.Id -eq $owner }) {
            Start-Process -FilePath (Join-Path $Folder 'DaniMixer.exe') -ArgumentList '--quit' -Wait
        }
    } elseif (@(Get-Process -Name DaniMixer -ErrorAction SilentlyContinue).Count -eq @($mine | Where-Object { $_.ProcessName -eq 'DaniMixer' }).Count) {
        # no main window, only our wallpaper process is left: --quit stops that too
        if ($mine | Where-Object { $_.ProcessName -eq 'DaniMixer' }) { Start-Process -FilePath (Join-Path $Folder 'DaniMixer.exe') -ArgumentList '--quit' -Wait }
    }

    # 3. the task manager closes like any window
    Get-DaniProcess $Folder | Where-Object { $_.ProcessName -eq 'DaniTasks' } | ForEach-Object { [void]$_.CloseMainWindow() }

    foreach ($i in 1..25) {
        if (@(Get-DaniProcess $Folder).Count -eq 0) { return }
        Start-Sleep -Milliseconds 200
    }
    Get-DaniProcess $Folder | ForEach-Object { Stop-Process -Id $_.Id -Force -Confirm:$false }
}

function Restore-Taskbar([string]$Folder) {
    $exe = Join-Path $Folder 'DaniMixer.exe'
    if (-not (Test-Path -LiteralPath $exe)) { return }
    Start-Process -FilePath $exe -ArgumentList '--taskbar' -Wait
    Start-Process -FilePath $exe -ArgumentList '--bar', 'off' -Wait
}

# The live desktop hides the desktop icons. Quitting puts them back; a program that was killed cannot.
function Restore-Icons([string]$Folder) {
    $exe = Join-Path $Folder 'DaniMixer.exe'
    # wall.log only exists where the live desktop has run; elsewhere hidden icons are the owner's own choice
    if ((Test-Path -LiteralPath $exe) -and (Test-Path -LiteralPath (Join-Path $Folder 'wall.log'))) {
        Start-Process -FilePath $exe -ArgumentList '--icons' -Wait
    }
}

# The Basic look sets the Windows wallpaper (and the dark taskbar) and notes what was there. Puts it back.
# Returns $false only when there was something to put back and that did not work.
function Restore-Wallpaper([string]$Folder) {
    $exe = Join-Path $Folder 'DaniMixer.exe'
    $noted = @('wallpaper-before.txt', 'mode-before.txt' | Where-Object { Test-Path -LiteralPath (Join-Path $Folder $_) })
    if (-not ((Test-Path -LiteralPath $exe) -and $noted)) { return $true }
    $run = Start-Process -FilePath $exe -ArgumentList '--wallpaper-back' -Wait -PassThru
    if ($run.ExitCode -eq 0) { Write-Host 'Your old wallpaper and Windows colours are back.'; return $true }
    Write-Warning 'Could not put the old wallpaper back. Choose it in Settings, Personalisation, Background.'
    return $false
}

# DaniOS saves the lock screen picture it replaces as lock-before.png. Puts that one back.
# Returns $false only when there was a picture to put back and that did not work.
function Restore-LockScreen([string]$Folder) {
    $old = Join-Path $Folder 'lock-before.png'
    if (-not (Test-Path -LiteralPath $old)) { return $true }
    try {
        Add-Type -AssemblyName System.Runtime.WindowsRuntime
        [void][Windows.System.UserProfile.LockScreen, Windows.System.UserProfile, ContentType = WindowsRuntime]
        [void][Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime]
        $methods = [System.WindowsRuntimeSystemExtensions].GetMethods()
        $withResult = ($methods | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0].MakeGenericMethod([Windows.Storage.StorageFile])
        $plain = ($methods | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction' })[0]
        $file = $withResult.Invoke($null, @([Windows.Storage.StorageFile]::GetFileFromPathAsync($old)))
        $file.Wait()
        $plain.Invoke($null, @([Windows.System.UserProfile.LockScreen]::SetImageFileAsync($file.Result))).Wait()
        Write-Host 'The old lock screen picture is back.'
        return $true
    } catch {
        Write-Warning "Could not set the lock screen picture. Choose $old in Settings, Personalisation, Lock screen."
        return $false
    }
}
