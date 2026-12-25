# Builds ui\explorer\GameAddonsBlur.dll, which the app carries inside its exe.
param([string]$Out = (Join-Path $PSScriptRoot '..\ui\explorer'))
$ErrorActionPreference = 'Stop'
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Visual Studio Build Tools with C++ not found.' }
$tmp = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid())
[void](New-Item -ItemType Directory $tmp)
try {
    # Compiled by its bare name, so the DLL does not carry the path of this PC.
    Copy-Item "$PSScriptRoot\blur.cpp", "$PSScriptRoot\blur.def" $tmp
    $cmd = "`"$vs\VC\Auxiliary\Build\vcvars64.bat`" >nul && cd /d `"$tmp`" && cl /nologo /std:c++20 /O2 /MT /EHsc /W3 /LD blur.cpp /Fe:GameAddonsBlur.dll /link /DEF:blur.def /Brepro windowsapp.lib ole32.lib oleaut32.lib dxguid.lib"
    [IO.File]::WriteAllText("$tmp\b.cmd", "@$cmd`r`n")
    & cmd.exe /d /c "$tmp\b.cmd"
    if ($LASTEXITCODE -ne 0) { throw 'Build failed.' }
    Copy-Item "$tmp\GameAddonsBlur.dll" (Join-Path $Out 'GameAddonsBlur.dll') -Force
} finally { Remove-Item -LiteralPath $tmp -Recurse -Force }
