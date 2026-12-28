#requires -Version 5.1
<#
.SYNOPSIS
Updates EXOBOX / Cinematec Organizer from the official rolling Windows
development release (`windows-latest`).

.DESCRIPTION
- Uses HTTPS and the official GitHub repository only.
- Reads release-metadata.json, downloads the NSIS installer, verifies SHA-256,
  checks the NSIS and product metadata, installs silently over the current
  per-user installation, and never deletes application data.
- If EXOBOX is running, asks the user before closing it.
- If the installer fails, restores the previous installation copy.

.PARAMETER NoLaunch
Do not start EXOBOX after a successful update.

.PARAMETER InfoOnly
Only show the latest release version/commit and exit without installing.

.PARAMETER Tag
Optional exact release tag to install (for example `web-build-12` or
`windows-latest`). When omitted, the newest non-draft prerelease that carries
release-metadata.json is used (agent web builds and the rolling channel).
#>
param(
    [switch]$NoLaunch,
    [switch]$InfoOnly,
    [string]$Tag = ''
)

$ErrorActionPreference = 'Stop'
try {
    # PowerShell 5.1 defaults to old TLS settings on some machines.
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
} catch {
    # Ignore when the runtime already enforces modern TLS.
}

$Repo = 'arcteam1405-gif/-ExoBox---OrGnizerBox'
$Channel = 'windows-latest'
$ExpectedProduct = 'Cinematec Mac'
$ExpectedIdentifier = 'com.cinematec.organizer'
$ExpectedInstallerName = 'EXOBOX-Setup-windows-x64.exe'
$DataDir = Join-Path $env:APPDATA $ExpectedIdentifier
$workDir = Join-Path $env:TEMP ("exobox-update-" + [Guid]::NewGuid().ToString('N'))
$exitCode = 0
$installedLauncher = $null

function Assert-HttpsUrl {
    param([string]$Url, [string]$ExpectedPrefix)
    if (-not $Url) { throw 'Missing download URL.' }
    $uri = $null
    if (-not [Uri]::TryCreate($Url, [UriKind]::Absolute, [ref]$uri)) {
        throw "Invalid URL: $Url"
    }
    if ($uri.Scheme -ne 'https') {
        throw "Refusing non-HTTPS URL: $Url"
    }
    if ($ExpectedPrefix -and -not $Url.StartsWith($ExpectedPrefix, [StringComparison]::Ordinal)) {
        throw "Refusing unexpected download URL: $Url"
    }
}

function Get-ExoboxProcesses {
    $names = @('cinematec-organizer', 'cinematec mac', 'cinematec-mac', 'exobox')
    $found = @()
    foreach ($name in $names) {
        $list = @(Get-Process -Name $name -ErrorAction SilentlyContinue)
        foreach ($item in $list) {
            if ($item -and ($found -notcontains $item)) { $found += $item }
        }
    }
    return $found
}

function Find-InstallDir {
    $candidates = New-Object System.Collections.Generic.List[string]
    $uninstallRoots = @(
        'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall',
        'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall',
        'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall'
    )
    foreach ($root in $uninstallRoots) {
        if (-not (Test-Path $root)) { continue }
        $keys = @(Get-ChildItem $root -ErrorAction SilentlyContinue)
        foreach ($key in $keys) {
            $props = $null
            try { $props = Get-ItemProperty $key.PSPath -ErrorAction SilentlyContinue } catch { $props = $null }
            if (-not $props) { continue }
            $display = [string]$props.DisplayName
            if ($display -notmatch 'Cinematec|EXOBOX') { continue }
            if ($props.InstallLocation) {
                $candidates.Add([string]$props.InstallLocation)
            }
            if ($props.DisplayIcon) {
                $icon = ([string]$props.DisplayIcon).Trim('"')
                $iconDir = Split-Path -Parent $icon
                if ($iconDir) { $candidates.Add($iconDir) }
            }
        }
    }
    $candidates.Add((Join-Path $env:LOCALAPPDATA 'Cinematec Mac'))
    $candidates.Add((Join-Path $env:LOCALAPPDATA 'EXOBOX'))
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Container)) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }
    return $null
}

function Find-InstalledExe {
    param([string]$InstallDir)
    if (-not $InstallDir -or -not (Test-Path -LiteralPath $InstallDir)) { return $null }
    $exe = Get-ChildItem -LiteralPath $InstallDir -Filter '*.exe' -File -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match 'cinematec|exobox' } |
        Sort-Object Length -Descending |
        Select-Object -First 1
    if ($exe) { return $exe.FullName }
    return $null
}

try {
    New-Item -ItemType Directory -Force -Path $workDir | Out-Null

    Write-Host 'EXOBOX updater - channel windows-latest'
    Write-Host "Repository: https://github.com/$Repo/releases"

    $headers = @{
        'User-Agent' = 'EXOBOX-Updater'
        'Accept' = 'application/vnd.github+json'
    }
    if ($Tag) {
        $selectedTag = $Tag
        $ReleaseApiUrl = "https://api.github.com/repos/$Repo/releases/tags/$selectedTag"
        Assert-HttpsUrl -Url $ReleaseApiUrl -ExpectedPrefix 'https://api.github.com/'
        $release = Invoke-RestMethod -Uri $ReleaseApiUrl -Headers $headers -UseBasicParsing -TimeoutSec 60
    } else {
        # The releases list is newest first and includes prereleases.
        $listUrl = "https://api.github.com/repos/$Repo/releases?per_page=30"
        Assert-HttpsUrl -Url $listUrl -ExpectedPrefix 'https://api.github.com/'
        $releases = @(Invoke-RestMethod -Uri $listUrl -Headers $headers -UseBasicParsing -TimeoutSec 60)
        $candidate = @($releases | Where-Object {
            $_ -and -not [bool]$_.draft -and [bool]$_.prerelease -and
            @($_.assets | Where-Object { $_.name -eq 'release-metadata.json' }).Count -gt 0
        }) | Select-Object -First 1
        if (-not $candidate) { throw 'No prerelease with release-metadata.json was found.' }
        $release = $candidate
        $selectedTag = [string]$release.tag_name
    }
    if (-not $release) { throw 'No release found for the requested channel.' }
    if ($selectedTag -notmatch '^(windows-latest|web-build-\d+)$') { throw "Unexpected release tag: $selectedTag" }
    if ([string]$release.tag_name -ne $selectedTag) { throw "Unexpected release tag: $($release.tag_name)" }
    if (-not [bool]$release.prerelease) { throw 'The selected release is not marked as a prerelease.' }
    if ([bool]$release.draft) { throw 'The selected release is still a draft.' }
    $ReleaseDownloadBase = "https://github.com/$Repo/releases/download/$selectedTag"
    Write-Host "Selected release tag: $selectedTag"

    $metadataAsset = @($release.assets | Where-Object { $_.name -eq 'release-metadata.json' }) | Select-Object -First 1
    if (-not $metadataAsset) { throw 'release-metadata.json is missing from the release.' }
    $metadataUrl = [string]$metadataAsset.browser_download_url
    Assert-HttpsUrl -Url $metadataUrl -ExpectedPrefix "$ReleaseDownloadBase/release-metadata.json"
    if ($metadataUrl -ne "$ReleaseDownloadBase/release-metadata.json") {
        throw "Unexpected release metadata URL: $metadataUrl"
    }

    $metadataPath = Join-Path $workDir 'release-metadata.json'
    Invoke-WebRequest -Uri $metadataUrl -Headers $headers -UseBasicParsing -OutFile $metadataPath -TimeoutSec 120
    $metadata = Get-Content -LiteralPath $metadataPath -Raw -Encoding UTF8 | ConvertFrom-Json

    if ([int]$metadata.schemaVersion -ne 1) { throw "Unsupported release metadata schema: $($metadata.schemaVersion)" }
    if ([string]$metadata.channel -ne $Channel) { throw 'Release metadata channel does not match windows-latest.' }
    if ([string]$metadata.repository -ne $Repo) { throw 'Release metadata repository does not match the official repository.' }
    if ([string]$metadata.productName -ne $ExpectedProduct) { throw 'Release metadata product name is not EXOBOX / Cinematec Mac.' }
    if ([string]$metadata.identifier -ne $ExpectedIdentifier) { throw 'Release metadata application identifier is not com.cinematec.organizer.' }
    if (-not [bool]$metadata.prerelease) { throw 'Release metadata is not marked as a prerelease.' }
    if ([string]$metadata.version -notmatch '^\d+\.\d+\.\d+([-.][0-9A-Za-z.-]+)?$') { throw 'Release metadata has an invalid version.' }
    if ([string]$metadata.commitSha -notmatch '^[0-9a-f]{40}$') { throw 'Release metadata has an invalid commit SHA.' }
    if ([string]$metadata.installerName -ne $ExpectedInstallerName) { throw "Unexpected installer name: $($metadata.installerName)" }
    if ([string]$metadata.installerSha256 -notmatch '^[0-9a-fA-F]{64}$') { throw 'Release metadata has an invalid SHA-256.' }
    if ([int64]$metadata.installerSize -le 0) { throw 'Release metadata has an invalid installer size.' }

    Write-Host ("Latest development build: version {0}, build {1}, commit {2}" -f $metadata.version, $metadata.buildNumber, $metadata.commitSha)
    Write-Host ("Published at {0}" -f $metadata.buildDate)

    if ($InfoOnly) {
        Write-Host 'Info only: nothing was downloaded or installed.'
    } else {
        $installerAsset = @($release.assets | Where-Object { $_.name -eq $ExpectedInstallerName }) | Select-Object -First 1
        if (-not $installerAsset) { throw "Installer $ExpectedInstallerName is missing from the release." }
        if ([int64]$installerAsset.size -ne [int64]$metadata.installerSize) {
            throw 'Release asset size does not match release metadata.'
        }
        $installerUrl = [string]$installerAsset.browser_download_url
        Assert-HttpsUrl -Url $installerUrl -ExpectedPrefix $ReleaseDownloadBase
        if ($installerUrl -ne "$ReleaseDownloadBase/$ExpectedInstallerName") {
            throw "Unexpected installer URL: $installerUrl"
        }

        $installerPath = Join-Path $workDir $ExpectedInstallerName
        Write-Host 'Downloading installer...'
        Invoke-WebRequest -Uri $installerUrl -Headers $headers -UseBasicParsing -OutFile $installerPath -TimeoutSec 600

        $actualSize = (Get-Item -LiteralPath $installerPath).Length
        if ($actualSize -ne [int64]$metadata.installerSize) {
            throw "Downloaded installer size mismatch: expected $($metadata.installerSize), got $actualSize."
        }
        $actualHash = (Get-FileHash -LiteralPath $installerPath -Algorithm SHA256).Hash.ToLowerInvariant()
        $expectedHash = ([string]$metadata.installerSha256).ToLowerInvariant()
        if ($actualHash -ne $expectedHash) {
            throw "SHA-256 verification failed. Expected $expectedHash, got $actualHash. Installer was not executed."
        }
        Write-Host "SHA-256 verified: $actualHash"

        # Product/package verification before execution.
        $stream = [IO.File]::OpenRead($installerPath)
        try {
            $buffer = New-Object byte[] 1048576
            $read = $stream.Read($buffer, 0, $buffer.Length)
            $headerText = [Text.Encoding]::ASCII.GetString($buffer, 0, $read)
        } finally {
            $stream.Dispose()
        }
        if ($headerText.IndexOf('NullsoftInst', [StringComparison]::Ordinal) -lt 0) {
            throw 'Downloaded file is not an NSIS installer. It was not executed.'
        }
        $versionInfo = (Get-Item -LiteralPath $installerPath).VersionInfo
        $productName = [string]$versionInfo.ProductName
        $companyName = [string]$versionInfo.CompanyName
        if ($productName) {
            if ($productName -ne [string]$metadata.productName -and $productName -notmatch 'Cinematec|EXOBOX') {
                throw "Installer product name does not match EXOBOX/Cinematec: $productName"
            }
        } elseif ($companyName) {
            if ($companyName -notmatch 'Cinematec|EXOBOX') {
                throw "Installer company name does not match EXOBOX/Cinematec: $companyName"
            }
        } else {
            throw 'Installer has no product metadata for EXOBOX/Cinematec. It was not executed.'
        }

        # Ask before closing a running application.
        $running = @(Get-ExoboxProcesses)
        if ($running.Count -gt 0) {
            Write-Host 'EXOBOX is currently running.' -ForegroundColor Yellow
            $answer = Read-Host 'Close EXOBOX and continue the update? Type Y to continue'
            if ($answer -notmatch '^(?i:y|yes)$') {
                throw 'Update cancelled by the user. EXOBOX was not closed and nothing was installed.'
            }
            foreach ($process in $running) {
                try { [void]$process.CloseMainWindow() } catch { }
            }
            $deadline = (Get-Date).AddSeconds(10)
            do {
                Start-Sleep -Milliseconds 500
                $left = @(Get-ExoboxProcesses)
            } while ($left.Count -gt 0 -and (Get-Date) -lt $deadline)
            if ($left.Count -gt 0) {
                $force = Read-Host 'EXOBOX did not close. Force close it? Type Y to force close'
                if ($force -notmatch '^(?i:y|yes)$') {
                    throw 'Update cancelled. EXOBOX is still running and nothing was installed.'
                }
                $left | ForEach-Object { try { Stop-Process -Id $_.Id -Force -ErrorAction Stop } catch { } }
                Start-Sleep -Seconds 2
                if (@(Get-ExoboxProcesses).Count -gt 0) {
                    throw 'EXOBOX could not be closed. Close it manually and run the updater again.'
                }
            }
        }

        $installDir = Find-InstallDir
        $backupDir = $null
        if ($installDir) {
            Write-Host "Existing installation: $installDir"
            $backupDir = Join-Path $workDir 'install-backup'
            Copy-Item -LiteralPath $installDir -Destination $backupDir -Recurse -Force
        } else {
            Write-Host 'No existing installation was found; performing a fresh per-user install.'
        }

        Write-Host 'Installing update silently...'
        $process = Start-Process -FilePath $installerPath -ArgumentList '/S' -Wait -PassThru
        if ($process.ExitCode -ne 0) {
            if ($installDir -and $backupDir -and (Test-Path -LiteralPath $backupDir)) {
                try {
                    New-Item -ItemType Directory -Force -Path $installDir | Out-Null
                    Copy-Item -Path (Join-Path $backupDir '*') -Destination $installDir -Recurse -Force
                } catch {
                    Write-Host "Could not restore the previous installation copy: $($_.Exception.Message)" -ForegroundColor Yellow
                }
            }
            throw "Installer failed with exit code $($process.ExitCode). The previous installation was kept or restored."
        }

        # Verify installed files and record the installed build metadata.
        $newInstallDir = Find-InstallDir
        if (-not $newInstallDir) { $newInstallDir = $installDir }
        $exePath = Find-InstalledExe -InstallDir $newInstallDir
        if (-not $exePath) {
            throw 'Installer finished but no EXOBOX executable was found in the installation folder.'
        }
        if (-not (Test-Path -LiteralPath $DataDir)) {
            New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
        }
        $installedInfo = [ordered]@{
            channel = [string]$metadata.channel
            version = [string]$metadata.version
            buildNumber = [string]$metadata.buildNumber
            commitSha = [string]$metadata.commitSha
            buildDate = [string]$metadata.buildDate
            installedAt = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
            installerSha256 = $expectedHash
            installDir = $newInstallDir
            executable = $exePath
        }
        $installedJson = $installedInfo | ConvertTo-Json -Depth 5
        [IO.File]::WriteAllText(
            (Join-Path $DataDir 'installed-build.json'),
            $installedJson,
            (New-Object System.Text.UTF8Encoding($false))
        )
        $installedLauncher = $exePath

        Write-Host ''
        Write-Host 'EXOBOX updated successfully.' -ForegroundColor Green
        Write-Host ("  Version: {0}  Build: {1}  Channel: {2}" -f $metadata.version, $metadata.buildNumber, $metadata.channel)
        Write-Host ("  Commit:  {0}" -f $metadata.commitSha)
        Write-Host ("  Install: {0}" -f $newInstallDir)
        Write-Host ("  Data:    {0} (preserved)" -f $DataDir)
    }
} catch {
    Write-Host ''
    Write-Host ("Update failed: " + $_.Exception.Message) -ForegroundColor Red
    Write-Host 'No application data was deleted. Report this message if the problem continues.'
    $exitCode = 1
} finally {
    # Remove only the unique temporary folder created by this updater.
    try {
        if ($workDir -and (Test-Path -LiteralPath $workDir)) {
            $fullWork = [IO.Path]::GetFullPath($workDir)
            $fullTemp = [IO.Path]::GetFullPath($env:TEMP).TrimEnd('\') + '\'
            $leaf = Split-Path -Leaf $fullWork
            if ($fullWork.StartsWith($fullTemp, [StringComparison]::OrdinalIgnoreCase) -and $leaf -match '^exobox-update-[0-9a-f]{32}$') {
                Remove-Item -LiteralPath $fullWork -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
    } catch {
        # Cleanup failure must not hide the update result.
    }
}

if ($exitCode -eq 0 -and $installedLauncher -and -not $NoLaunch) {
    try {
        Write-Host 'Starting EXOBOX...'
        Start-Process -FilePath $installedLauncher
    } catch {
        Write-Host ("Update installed, but EXOBOX could not be started automatically: " + $_.Exception.Message) -ForegroundColor Yellow
    }
}

exit $exitCode
