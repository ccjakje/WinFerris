# Called by WinRust with -NoProfile. Never execute strings from shortcuts.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$env:PSModulePath = "$PSHOME\Modules"
Import-Module "$PSHOME\Modules\StartLayout\StartLayout.psd1"
$file = [IO.Path]::Combine([IO.Path]::GetTempPath(), "winrust-$([guid]::NewGuid()).json")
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
