param([switch]$Identity, [switch]$TestIdentity)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    cargo build --locked --release
    if ($LASTEXITCODE) { throw 'Rust build failed' }
    $payload = "target\release\winferris.exe"
    $setup = "WinFerris-Setup.exe"
    $extra = @()
    if ($Identity -or $TestIdentity) {
        $base = [Environment]::GetFolderPath('ProgramFilesX86')
        $sdk = Get-ChildItem "$base\Windows Kits\10\bin\*\x64\makeappx.exe" |
            Sort-Object FullName -Descending | Select-Object -First 1
        if (!$sdk) { throw 'Windows SDK required for the identity build' }
        $dir = if ($TestIdentity) { "target\identity-test" } else { "target\identity" }
        $null = New-Item -ItemType Directory -Force "$dir\package"
        $payload = "$dir\WinFerris.exe"
        $setup = "$dir\WinFerris-Setup.exe"
        $publisher = 'CN=ccjakje'
        if ($TestIdentity) {
            $publisher += ', OID.2.25.311729368913984317654407730594956997722=1'
            $extra = @("/resource:$dir\WinFerris.msix,WinFerris.msix")
        }
        foreach ($file in @('identity.manifest','identity\AppxManifest.xml')) {
            $dest = if ($file -eq 'identity.manifest') { "$dir\identity.manifest" } else { "$dir\package\AppxManifest.xml" }
            $xml = [IO.File]::ReadAllText("$PSScriptRoot\$file").Replace('CN=ccjakje',$publisher)
            [IO.File]::WriteAllText("$PWD\$dest",$xml)
        }
        Copy-Item -LiteralPath target\release\winferris.exe -Destination $payload -Force
        & "$($sdk.DirectoryName)\mt.exe" -nologo -manifest "$dir\identity.manifest" "-outputresource:$payload;#1"
        if ($LASTEXITCODE) { throw 'Identity manifest failed' }
        & $sdk.FullName pack /o /nv /d "$dir\package" /p "$dir\WinFerris.msix"
        if ($LASTEXITCODE) { throw 'Identity packaging failed' }
    }
    $compiler = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
    & $compiler @extra /nologo /target:winexe /platform:x64 /optimize+ /utf8output /codepage:65001 /win32manifest:installer\app.manifest "/resource:$payload,WinFerris.exe" /resource:LICENSE,LICENSE "/out:$setup" installer\Setup.cs
    if ($LASTEXITCODE) { throw 'Setup build failed' }
    $test = Start-Process -FilePath (Resolve-Path $setup).Path -ArgumentList '--verify' -WindowStyle Hidden -Wait -PassThru
    if ($test.ExitCode) { throw 'Setup verification failed' }
    'Verified WinFerris-Setup.exe'
} finally { Pop-Location }
