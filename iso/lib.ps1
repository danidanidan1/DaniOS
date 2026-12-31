# Helper functions of build-iso.ps1. Kept apart so that tests\run-tests.ps1 can check them
# without administrator rights and without DISM. Windows PowerShell 5.1, ASCII only.

# Small fallback, used only when optimizer\tweaks has no "appx" action at all.
$script:FallbackApps = @(
    'Clipchamp.Clipchamp'
    'Microsoft.BingNews'
    'Microsoft.MicrosoftSolitaireCollection'
    'Microsoft.MicrosoftOfficeHub'
    'Microsoft.Getstarted'
    'Microsoft.WindowsFeedbackHub'
    'Microsoft.PowerAutomateDesktop'
)

# Never removed, whatever a list says (wildcards).
$script:ProtectedApps = @(
    'Microsoft.WindowsStore', 'Microsoft.StorePurchaseApp', 'Microsoft.DesktopAppInstaller'
    '*WebView*', '*MicrosoftEdge*', '*Extension*', '*Codec*'
    '*Xbox*', 'Microsoft.GamingServices', 'Microsoft.GamingApp'
    'Microsoft.SecHealthUI', '*VCLibs*', 'Microsoft.NET.*', 'Microsoft.UI.Xaml*'
    'Microsoft.WindowsAppRuntime*', 'MicrosoftWindows.Client*', 'Microsoft.Windows.ShellExperienceHost'
    'Microsoft.Windows.StartMenuExperienceHost', 'windows.immersivecontrolpanel'
)

function Test-ProtectedApp([string]$Name) {
    foreach ($pattern in $script:ProtectedApps) { if ($Name -like $pattern) { return $true } }
    return $false
}

# Returns @{ Names; Source; Skipped } for the chosen profile.
function Get-AppRemovalList([string]$TweakDir, [string]$ProfileName) {
    $names = @()
    $anyAppx = $false
    if ($TweakDir -and (Test-Path -LiteralPath $TweakDir)) {
        foreach ($file in Get-ChildItem -LiteralPath $TweakDir -Filter '*.json' -File) {
            try { $json = Get-Content -LiteralPath $file.FullName -Raw -Encoding UTF8 | ConvertFrom-Json }
            catch { throw "Tweak file $($file.Name) is not valid JSON: $($_.Exception.Message)" }
            $tweaks = @()
            foreach ($item in @($json)) {
                if ($item.PSObject.Properties['tweaks']) { $tweaks += @($item.tweaks) } else { $tweaks += $item }
            }
            foreach ($tweak in $tweaks) {
                foreach ($action in @($tweak.actions)) {
                    if (-not $action -or $action.type -ne 'appx') { continue }
                    $anyAppx = $true
                    if (@($tweak.profiles) -notcontains $ProfileName) { continue }
                    foreach ($key in 'name', 'names', 'package', 'packages') {
                        if ($action.PSObject.Properties[$key]) { $names += @($action.$key) }
                    }
                }
            }
        }
    }
    $source = 'optimizer\tweaks'
    if (-not $anyAppx) { $names = $script:FallbackApps; $source = 'built-in fallback list' }
    $names = @($names | Where-Object { $_ } | Sort-Object -Unique)
    return @{
        Names   = @($names | Where-Object { -not (Test-ProtectedApp $_) })
        Skipped = @($names | Where-Object { Test-ProtectedApp $_ })
        Source  = $source
    }
}

# $Images: objects with ImageIndex and ImageName (what Get-WindowsImage returns).
# Accepts an index, the full name, or the name without "Windows 11 ". Returns $null if no match.
function Resolve-Edition($Images, [string]$Edition) {
    if (-not $Edition) { return $null }
    $number = 0
    if ([int]::TryParse($Edition, [ref]$number)) {
        return @($Images | Where-Object { $_.ImageIndex -eq $number }) | Select-Object -First 1
    }
    foreach ($wanted in @($Edition, "Windows 11 $Edition")) {
        $hit = @($Images | Where-Object { $_.ImageName -eq $wanted })
        if ($hit.Count -eq 1) { return $hit[0] }
    }
    return $null
}

# $Image: the detailed object of one index. Returns a list of problems (empty = fine).
function Test-ImageInfo($Image) {
    $problems = @()
    $version = $null
    try { $version = [version]"$($Image.Version)" } catch { }
    if (-not $version -or $version.Major -ne 10 -or $version.Build -lt 22000) { $problems += "not Windows 11 (version '$($Image.Version)')" }
    if ("$($Image.Architecture)" -notin @('9', 'amd64', 'x64')) { $problems += 'not a 64-bit x86 image (ARM is not supported)' }
    if ($Image.InstallationType -and $Image.InstallationType -ne 'Client') { $problems += "not a client edition ($($Image.InstallationType))" }
    return $problems
}

# Signs in the media that someone already changed it. $Root is the root of the ISO.
function Test-MediaLayout([string]$Root) {
    $problems = @()
    foreach ($need in 'setup.exe', 'bootmgr', 'boot\etfsboot.com', 'efi\boot\bootx64.efi', 'efi\microsoft\boot\efisys.bin', 'sources\boot.wim') {
        if (-not (Test-Path -LiteralPath (Join-Path $Root $need))) { $problems += "missing $need" }
    }
    if (-not (Test-Path -LiteralPath (Join-Path $Root 'sources\install.wim')) -and
        -not (Test-Path -LiteralPath (Join-Path $Root 'sources\install.esd'))) { $problems += 'missing sources\install.wim or install.esd' }
    foreach ($extra in 'autounattend.xml', 'unattend.xml', 'sources\$OEM$') {
        if (Test-Path -LiteralPath (Join-Path $Root $extra)) { $problems += "contains $extra, which Microsoft ISOs do not have" }
    }
    return $problems
}

# where Windows looks for its answers at the first start (Microsoft: implicit answer file search order)
$AnswerFile = 'Windows\Panther\Unattend\unattend.xml'

function Get-Answerfile([string]$Template, [string]$ProfileName, [bool]$LocalAccount) {
    if (@('Safe', 'Gaming', 'Lean', 'Lite') -cnotcontains $ProfileName) { throw "Unknown profile $ProfileName" }
    $local = ''
    if ($LocalAccount) { $local = '<HideOnlineAccountScreens>true</HideOnlineAccountScreens>' }
    return $Template.Replace('{{PROFILE}}', $ProfileName).Replace('<!--LOCAL_ACCOUNT-->', $local)
}

# Windows features the profile switches off. Done in the image, because at the first start each one takes minutes.
function Get-FeatureOffList([string]$TweakDir, [string]$ProfileName) {
    $names = @()
    if (-not (Test-Path -LiteralPath $TweakDir)) { return $names }
    foreach ($file in Get-ChildItem -LiteralPath $TweakDir -Filter '*.json' -File) {
        $json = Get-Content -LiteralPath $file.FullName -Raw -Encoding UTF8 | ConvertFrom-Json
        foreach ($tweak in @($json | ForEach-Object { $_ })) {
            if (@($tweak.profiles) -notcontains $ProfileName) { continue }
            foreach ($action in @($tweak.actions)) {
                if ($action.type -eq 'feature' -and $action.state -eq 'Disabled') { $names += [string]$action.name }
            }
        }
    }
    # the same border as optimizer\forbidden.json
    return @($names | Where-Object { $_ -match '^[A-Za-z0-9-]+$' -and $_ -notmatch '(?i)Defender|Hyper-?V|VirtualMachine|Hypervisor|Subsystem|NetFx' } | Sort-Object -Unique)
}

# What goes to \ProgramData\DaniOS\setup in the image: @{ Source; Target (relative) }.
function Get-SetupFileList([string]$Repo) {
    $list = @(@{ Source = (Join-Path $Repo 'iso\first-logon.ps1'); Target = 'first-logon.ps1' })
    foreach ($name in 'install.ps1', 'uninstall.ps1', 'LICENSE') {
        $path = Join-Path $Repo $name
        if (Test-Path -LiteralPath $path -PathType Leaf) { $list += @{ Source = $path; Target = $name } }
    }
    $folders = @('optimizer', 'back-to-normal')
    if (Test-Path -LiteralPath (Join-Path $Repo 'dist\DaniMixer.exe')) { $folders += 'dist' }
    foreach ($folder in $folders) {
        $path = Join-Path $Repo $folder
        if (-not (Test-Path -LiteralPath $path)) { continue }
        $base = (Get-Item -LiteralPath $path).FullName
        foreach ($file in Get-ChildItem -LiteralPath $base -Recurse -File) {
            $rel = $file.FullName.Substring($base.Length + 1)
            if ($folder -eq 'optimizer' -and $rel -like 'tests\*') { continue }
            $list += @{ Source = $file.FullName; Target = (Join-Path $folder $rel) }
        }
    }
    return $list
}

function Find-Oscdimg {
    foreach ($base in ${env:ProgramFiles(x86)}, $env:ProgramFiles) {
        if (-not $base) { continue }
        $path = Join-Path $base 'Windows Kits\10\Assessment and Deployment Kit\Deployment Tools\amd64\Oscdimg\oscdimg.exe'
        if (Test-Path -LiteralPath $path) { return $path }
    }
    return $null
}

# Writes a UDF ISO that boots with BIOS and UEFI, using only what Windows has (IMAPI2FS).
function New-IsoWithImapi([string]$Source, [string]$Path, [string]$Label) {
    if (-not ('DaniOSIso' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;
public static class DaniOSIso {
    public static void Save(object source, string path) {
        IStream stream = (IStream)source;
        byte[] buffer = new byte[1 << 20];
        IntPtr read = Marshal.AllocHGlobal(4);
        try {
            using (FileStream file = new FileStream(path, FileMode.CreateNew, FileAccess.Write)) {
                while (true) {
                    stream.Read(buffer, buffer.Length, read);
                    int count = Marshal.ReadInt32(read);
                    if (count <= 0) break;
                    file.Write(buffer, 0, count);
                }
            }
        } finally { Marshal.FreeHGlobal(read); }
    }
}
'@
    }
    $com = @()
    try {
        $image = New-Object -ComObject IMAPI2FS.MsftFileSystemImage
        $com += $image
        $image.FileSystemsToCreate = 4      # UDF: install.wim can be larger than 4 GB
        $image.UDFRevision = 0x102
        $bytes = (Get-ChildItem -LiteralPath $Source -Recurse -File -Force | Measure-Object -Property Length -Sum).Sum
        $image.FreeMediaBlocks = [int]([math]::Ceiling($bytes / 2048 * 1.1) + 100000)
        $image.VolumeName = $Label

        $boots = @()
        # platform 0 = BIOS, 0xEF = UEFI; efisys.bin keeps the "press any key" question
        foreach ($entry in @(@(0, 'boot\etfsboot.com'), @(0xEF, 'efi\microsoft\boot\efisys.bin'))) {
            $stream = New-Object -ComObject ADODB.Stream
            $stream.Type = 1
            $stream.Open()
            $stream.LoadFromFile((Join-Path $Source $entry[1]))
            $boot = New-Object -ComObject IMAPI2FS.BootOptions
            $boot.AssignBootImage($stream.PSObject.BaseObject)
            $boot.PlatformId = $entry[0]
            $boot.Emulation = 0
            $boots += $boot.PSObject.BaseObject
            $com += $boot, $stream
        }
        $image.BootImageOptionsArray = [object[]]$boots
        $image.Root.AddTree($Source, $false)
        $result = $image.CreateResultImage()
        $com += $result
        [DaniOSIso]::Save($result.ImageStream, $Path)
    } finally {
        foreach ($object in $com) { [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($object) }
        [GC]::Collect()
        [GC]::WaitForPendingFinalizers()
    }
}

function New-IsoFile([string]$Source, [string]$Path, [string]$Label) {
    $oscdimg = Find-Oscdimg
    if (-not $oscdimg) {
        Write-Host 'Writing the ISO with the Windows IMAPI2FS component (no ADK found) ...'
        New-IsoWithImapi $Source $Path $Label
        return
    }
    Write-Host 'Writing the ISO with oscdimg from the Windows ADK ...'
    $boot = '2#p0,e,b{0}#pEF,e,b{1}' -f (Join-Path $Source 'boot\etfsboot.com'), (Join-Path $Source 'efi\microsoft\boot\efisys.bin')
    # oscdimg wants the quotes inside the -bootdata value
    if ($boot.Contains(' ')) {
        $boot = '2#p0,e,b"{0}"#pEF,e,b"{1}"' -f (Join-Path $Source 'boot\etfsboot.com'), (Join-Path $Source 'efi\microsoft\boot\efisys.bin')
    }
    & $oscdimg -m -o -u2 -udfver102 "-l$Label" "-bootdata:$boot" $Source $Path
    if ($LASTEXITCODE -ne 0) { throw "oscdimg failed with code $LASTEXITCODE" }
}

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
