param([string]$ProjectRoot=(Split-Path -Parent (Split-Path -Parent $PSScriptRoot)))
$ErrorActionPreference='Stop'

function Find-X64Compiler {
    if ($env:VCToolsInstallDir) {
        $candidate=Join-Path $env:VCToolsInstallDir 'bin/Hostx64/x64/cl.exe'
        if (Test-Path -LiteralPath $candidate) { return $candidate }
    }
    $locator=Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
    if (Test-Path -LiteralPath $locator) {
        $vs=& $locator -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($vs) {
            $versions=Get-ChildItem -LiteralPath (Join-Path $vs 'VC/Tools/MSVC') -Directory |
                Sort-Object { [version]$_.Name } -Descending
            foreach ($version in $versions) {
                $candidate=Join-Path $version.FullName 'bin/Hostx64/x64/cl.exe'
                if (Test-Path -LiteralPath $candidate) { return $candidate }
            }
        }
    }
    # A portable Build Tools install may be registered only with this Rust workspace.
    $repoRoot=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    $config=Join-Path $repoRoot '.cargo/config.toml'
    if (Test-Path -LiteralPath $config) {
        $link=Select-String -LiteralPath $config -Pattern '^\s*linker\s*=\s*"([^"]+[/\\]x64[/\\]link\.exe)"' | Select-Object -First 1
        if ($link) {
            $candidate=Join-Path (Split-Path $link.Matches[0].Groups[1].Value) 'cl.exe'
            if (Test-Path -LiteralPath $candidate) { return $candidate }
        }
    }
    throw 'Install the Visual Studio C++ x64 build tools or run this script in an x64 Developer PowerShell.'
}

$pzBuild=Join-Path $ProjectRoot 'local/audio-tap'
New-Item -ItemType Directory -Path $pzBuild -Force | Out-Null
$pzPreviousPath=$env:PATH
$pzPreviousLib=$env:LIB
$pzPreviousInclude=$env:INCLUDE
Push-Location -LiteralPath $pzBuild
try {
    $active=Get-Command cl.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($active -and $env:LIB -and $env:INCLUDE -and
        ($env:VSCMD_ARG_TGT_ARCH -eq 'x64' -or (Split-Path -Leaf (Split-Path $active.Source)) -eq 'x64')) {
        $compiler=$active.Source
    } else {
        $compiler=Find-X64Compiler
        $bin=Get-Item -LiteralPath (Split-Path $compiler)
        $msvc=$bin.Parent.Parent.Parent.FullName
        $sdk=$env:WindowsSdkDir
        if (-not $sdk) {
            $sdk=(Get-ItemProperty 'HKLM:/SOFTWARE/Microsoft/Windows Kits/Installed Roots' -Name KitsRoot10).KitsRoot10
        }
        $sdkVersion=Get-ChildItem -LiteralPath (Join-Path $sdk 'Include') -Directory |
            Where-Object {
                (Test-Path -LiteralPath (Join-Path $_.FullName 'um/windows.h')) -and
                (Test-Path -LiteralPath (Join-Path $_.FullName 'ucrt/stdio.h')) -and
                (Test-Path -LiteralPath (Join-Path $sdk "Lib/$($_.Name)/um/x64/kernel32.lib")) -and
                (Test-Path -LiteralPath (Join-Path $sdk "Lib/$($_.Name)/ucrt/x64/ucrt.lib"))
            } | Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
        if (-not $sdkVersion) { throw "No complete x64 Windows SDK was found in $sdk." }
        $v=$sdkVersion.Name
        $env:INCLUDE="$msvc/include;$sdk/Include/$v/ucrt;$sdk/Include/$v/shared;$sdk/Include/$v/um"
        $env:LIB="$msvc/lib/x64;$sdk/Lib/$v/ucrt/x64;$sdk/Lib/$v/um/x64"
        $env:PATH="$($bin.FullName);$env:PATH"
    }
    & $compiler /nologo /LD /O2 /EHsc (Join-Path $PSScriptRoot 'audio_tap.cpp') /link /OUT:audio_tap.dll
    if ($LASTEXITCODE -ne 0) { throw 'PCM tap build failed' }
} finally {
    Pop-Location
    $env:PATH=$pzPreviousPath
    $env:LIB=$pzPreviousLib
    $env:INCLUDE=$pzPreviousInclude
}
Write-Output (Join-Path $pzBuild 'audio_tap.dll')
