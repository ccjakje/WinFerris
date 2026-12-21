# Called by WinFerris with -NoProfile. Never execute strings from shortcuts.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$env:PSModulePath = "$PSHOME\Modules"
Import-Module "$PSHOME\Modules\StartLayout\StartLayout.psd1"
$file = [IO.Path]::Combine([IO.Path]::GetTempPath(), "winferris-$([guid]::NewGuid()).json")
try {
    Export-StartLayout -Path $file
    $layout = [IO.File]::ReadAllText($file) | ConvertFrom-Json
} finally {
    if ([IO.File]::Exists($file)) { [IO.File]::Delete($file) }
}
$labels = @{}
Get-StartApps | ForEach-Object { $labels[$_.AppID] = $_.Name }
function Write-ShortcutRecord($item) {
    if ($item.items) {
        foreach ($child in $item.items) { Write-ShortcutRecord $child }
        return
    }
    $id = $item.packagedAppId
    if (!$id) { $id = $item.desktopAppId }
    if ($item.desktopAppLink) {
        $path = [Environment]::ExpandEnvironmentVariables($item.desktopAppLink)
        if (![IO.File]::Exists($path)) { return }
        $label = [IO.Path]::GetFileNameWithoutExtension($path)
    } elseif ($id) {
        $path = "shell:AppsFolder\$id"
        $label = $labels[$id]
        if (!$label) { $label = ($id -split '!')[0] }
    } else { return }
    [Console]::WriteLine([string]$label + [char]9 + [string]$path)
}
foreach ($item in $layout.pinnedList) { Write-ShortcutRecord $item }

foreach ($id in $labels.Keys) {
    if ($id.Contains('!')) {
        [Console]::WriteLine("app" + [char]9 + $labels[$id] + [char]9 + "shell:AppsFolder\$id")
    }
}

# Prefer transparent package artwork to the Start tile rendered by the shell.
try {
    Import-Module "$PSHOME\Modules\Appx\Appx.psd1"
    foreach ($pkg in Get-AppxPackage -PackageTypeFilter Main) {
        try {
            if (!$pkg.InstallLocation) { continue }
            $manifest = Get-AppxPackageManifest -Package $pkg.PackageFullName
            foreach ($app in $manifest.Package.Applications.Application) {
                $id = $pkg.PackageFamilyName + '!' + $app.Id
                if (!$labels.ContainsKey($id)) { continue }
                $logo = $app.VisualElements.Square44x44Logo
                if (!$logo) { continue }
                $base = [IO.Path]::Combine($pkg.InstallLocation, $logo)
                $dir = [IO.Path]::GetDirectoryName($base)
                $stem = [IO.Path]::GetFileNameWithoutExtension($base)
                $match = [IO.Directory]::EnumerateFiles($dir, "$stem.*unplated*.png") |
                    Sort-Object { if ($_ -match 'targetsize-(\d+)') { [Math]::Abs([int]$Matches[1] - 48) } else { 999 } } |
                    Select-Object -First 1
                if ($match) {
                    [Console]::WriteLine("icon" + [char]9 + "shell:AppsFolder\$id" + [char]9 + $match + [char]9 + [IO.Path]::Combine($pkg.InstallLocation, [string]$app.Executable))
                }
            }
        } catch { continue }
    }
} catch { }
