param([string]$RunName='walkthrough02')
$ErrorActionPreference='Stop'
$pzRoot=Split-Path -Parent $PSScriptRoot
$pzSource='D:\Dev\Bevy\Project.Zomboid.v42.22.2'
$pzRun=Join-Path $pzRoot "local\reference\runs\$RunName"
$pzCache=Join-Path $pzRoot 'local\reference\game-cache'
$pzCargo=Join-Path (Split-Path -Parent $pzRoot) '.toolchains\cargo'
$env:CARGO_HOME=$pzCargo
$env:RUSTUP_HOME=Join-Path (Split-Path -Parent $pzRoot) '.toolchains\rustup'
$pzJvm=@(& "$pzSource\jre64\bin\java.exe" -XshowSettings:properties -version 2>&1 | ForEach-Object {"$_"} | Where-Object {$_ -match '^\s*(java\.runtime.version|java.vendor|file.encoding|native.encoding|user.language|user.country|user.timezone|sun.cpu.endian|os.arch)\s*='})
$pzHashes=[ordered]@{}
foreach($pzFile in @('Cargo.lock','rust-toolchain.toml','Cargo.toml','.cargo\config.toml')){
    $pzHashes[$pzFile]=(Get-FileHash -LiteralPath (Join-Path $pzRoot $pzFile) -Algorithm SHA256).Hash.ToLowerInvariant()
}
$pzCapture=Get-Content -LiteralPath (Join-Path $pzRun 'launch.json') -Raw | ConvertFrom-Json
$pzExtra=@()
foreach($pzArgument in $pzCapture.args){
    $pzArtifact=$null
    if($pzArgument -like '-javaagent:*'){$pzArtifact=($pzArgument.Substring(11) -split '=')[0]}
    if($pzArgument -like '-Dreference.tap=*'){$pzArtifact=$pzArgument.Substring(16)}
    if($pzArtifact -and (Test-Path -LiteralPath $pzArtifact)){
        $pzExtra+=@{path=$pzArtifact;sha256=(Get-FileHash -LiteralPath $pzArtifact -Algorithm SHA256).Hash.ToLowerInvariant()}
    }
}
$pzEnv=[ordered]@{
    schemaVersion=1
    capturedAtUtc=[DateTime]::UtcNow.ToString('o')
    referenceJarSha256=(Get-FileHash -LiteralPath "$pzSource\projectzomboid.jar" -Algorithm SHA256).Hash.ToLowerInvariant()
    runtimeVersionObserved='42.22.2 3d39148846; instrumented Core.getVersion adds agents=1'
    observationEffectsReport='local/reference/observation-effects/comparison/comparison.json'
    sceneRepeatabilityReport='local/reference/runs/repeatability02/raw-repeatability-report.json'
    originalLauncher=(Get-Content -LiteralPath "$pzSource\ProjectZomboid64.json" -Raw | ConvertFrom-Json)
    captureLaunch=$pzCapture
    diagnosticDifferences=@('Offline Steam-disabled configuration','Private cache directory','Java instrumentation on GameWindow/RenderThread','Pass-through master DSP PCM tap','4096 MiB heap rather than original 3072 MiB','Scripted tutorial control and research overlay')
    os=(Get-CimInstance Win32_OperatingSystem | Select-Object Caption,Version,BuildNumber,OSArchitecture)
    cpu=(Get-CimInstance Win32_Processor | Select-Object Name,NumberOfCores,NumberOfLogicalProcessors)
    memoryBytes=(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
    gpu=(Get-CimInstance Win32_VideoController | Select-Object Name,DriverVersion,CurrentHorizontalResolution,CurrentVerticalResolution)
    timezone=(Get-TimeZone | Select-Object Id,BaseUtcOffset)
    culture=(Get-Culture).Name
    jvmProperties=$pzJvm
    bundledRuntime=@(Get-Content -LiteralPath "$pzSource\jre64\release")
    rustCompiler=@(& "$pzCargo\bin\rustc.exe" -vV)
    cargo=@(& "$pzCargo\bin\cargo.exe" --version)
    buildInputHashes=$pzHashes
    rustFlags=@{RUSTFLAGS=$env:RUSTFLAGS;CARGO_ENCODED_RUSTFLAGS=$env:CARGO_ENCODED_RUSTFLAGS;target='x86_64-pc-windows-msvc';profiles='Cargo.toml [profile.dev], [profile.dev.package.*]; standard release'}
    gameOptions=@{path="$pzCache\options.ini";sha256=(Get-FileHash -LiteralPath "$pzCache\options.ini" -Algorithm SHA256).Hash.ToLowerInvariant();text=@(Get-Content -LiteralPath "$pzCache\options.ini")}
    mods=@(Get-Content -LiteralPath "$pzCache\mods\default.txt")
    diagnosticArtifactHashes=$pzExtra
    contentManifest='local/reference/content-manifest.json'
    contentManifestSha256=(Get-FileHash -LiteralPath (Join-Path $pzRoot 'local\reference\content-manifest.json') -Algorithm SHA256).Hash.ToLowerInvariant()
    contentManifestNote='Original initial inventory had 47818 files; game startup additionally extracted sqlitejdbc.dll (989696 bytes), included in the frozen runtime manifest.'
    captureProtocol=@{video='Game render thread GL_FRONT framebuffer; raw RGBA8 with recorded wall-clock timestamps before H.264 encoding';screenshots='Core.TakeFullScreenshot, original game API; PNG';audio='Pass-through master-channel DSP float32 PCM before OS mix; rate and channel count from final native diagnostics, not assumed';comparison='Raw image pixels and PCM bytes first; any masks, alignment, downmix or perceptual scores are separate diagnostics'}
    videoFinal=(Get-Content -LiteralPath (Join-Path $pzRun 'video-final.json') -Raw | ConvertFrom-Json)
    audioFinal=(Get-Content -LiteralPath (Join-Path $pzRun 'audio-final.json') -Raw | ConvertFrom-Json)
    scope='Reference qualification and selected method parity; full game, save, candidate pixel and PCM parity remain unproven'
}
$pzOutput=Join-Path $pzRoot 'local\reference\environment-manifest.json'
$pzEnv | ConvertTo-Json -Depth 16 | Set-Content -LiteralPath $pzOutput -Encoding utf8
Write-Output $pzOutput
