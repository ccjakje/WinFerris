param([switch]$Identity)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    cargo build --locked --release
    if ($LASTEXITCODE) { throw 'Rust build failed' }
    $payload = "target\release\winrust.exe"
    $setup = "WinRust-Setup.exe"
    if ($Identity) {
        $base = [Environment]::GetFolderPath('ProgramFilesX86')
        $sdk = Get-ChildItem "$base\Windows Kits\10\bin\*\x64\makeappx.exe" |
            Sort-Object FullName -Descending | Select-Object -First 1
        if (!$sdk) { throw 'Windows SDK required for the identity build' }
        $null = New-Item -ItemType Directory -Force target\identity
        $payload = "target\identity\WinRust.exe"
        $setup = "target\identity\WinRust-Setup.exe"
        Copy-Item -LiteralPath target\release\winrust.exe -Destination $payload -Force
        & "$($sdk.DirectoryName)\mt.exe" -nologo -manifest installer\identity.manifest "-outputresource:$payload;#1"
        if ($LASTEXITCODE) { throw 'Identity manifest failed' }
        & $sdk.FullName pack /o /nv /d installer\identity /p target\identity\WinRust.msix
        if ($LASTEXITCODE) { throw 'Identity packaging failed' }
    }
    $compiler = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
    & $compiler /nologo /target:winexe /platform:x64 /optimize+ /utf8output /codepage:65001 /win32manifest:installer\app.manifest "/resource:$payload,WinRust.exe" /resource:LICENSE,LICENSE "/out:$setup" installer\Setup.cs
    if ($LASTEXITCODE) { throw 'Setup build failed' }
    $test = Start-Process -FilePath (Resolve-Path $setup).Path -ArgumentList '--verify' -WindowStyle Hidden -Wait -PassThru
    if ($test.ExitCode) { throw 'Setup verification failed' }
    'Verified WinRust-Setup.exe'
} finally { Pop-Location }
