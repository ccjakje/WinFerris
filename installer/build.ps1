$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    cargo build --locked --release
    if ($LASTEXITCODE) { throw 'Rust build failed' }
    $compiler = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
    & $compiler /nologo /target:winexe /platform:x64 /optimize+ /utf8output /codepage:65001 /win32manifest:installer\app.manifest /resource:target\release\winrust.exe,WinRust.exe /resource:LICENSE,LICENSE /out:WinRust-Setup.exe installer\Setup.cs
    if ($LASTEXITCODE) { throw 'Setup build failed' }
    $test = Start-Process -FilePath .\WinRust-Setup.exe -ArgumentList '--verify' -WindowStyle Hidden -Wait -PassThru
    if ($test.ExitCode) { throw 'Setup verification failed' }
    'Verified WinRust-Setup.exe'
} finally { Pop-Location }
