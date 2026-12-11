param([string]$RunName='walkthrough', [switch]$StartScenario, [switch]$WithAudio,
    [string]$ProjectRoot=(Split-Path -Parent (Split-Path -Parent $PSScriptRoot)),
    [int]$CaptureFps=15,[int]$CaptureSeconds=490,
    [string]$AgentRoot='', [string]$CacheDirectory='', [string]$Installation='')
$ErrorActionPreference='Stop'
$pzRoot=$ProjectRoot
if(-not $AgentRoot){
    $AgentRoot=$pzRoot
    $pzDefaultAgent=Join-Path $AgentRoot 'local\capture-agent\reference-agent.jar'
    $pzHasCaptureCommands=$false
    if(Test-Path -LiteralPath $pzDefaultAgent){
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $pzArchive=[IO.Compression.ZipFile]::OpenRead($pzDefaultAgent)
        try {
            $pzHasCaptureCommands=$null -ne $pzArchive.GetEntry('NativeFrameCapture.class') -and $null -ne $pzArchive.GetEntry('LiveDoorRecords.class') -and $null -ne $pzArchive.GetEntry('LiveInteriorSound.class') -and $null -ne $pzArchive.GetEntry('WallDistanceReading.class') -and $null -ne $pzArchive.GetEntry('LiveFootstepSurface.class') -and $null -ne $pzArchive.GetEntry('DoorLoadOffsets.class')
        }
        finally { $pzArchive.Dispose() }
    }
    $pzAgentSources=Get-Item -LiteralPath (Join-Path $PSScriptRoot 'ReferenceAgent.java'),(Join-Path $PSScriptRoot 'NativeFrameCapture.java'),(Join-Path $PSScriptRoot 'LiveDoorRecords.java'),(Join-Path $PSScriptRoot 'LiveInteriorSound.java'),(Join-Path $PSScriptRoot 'LiveFootstepSurface.java'),(Join-Path $PSScriptRoot 'DoorLoadOffsets.java'),(Join-Path $PSScriptRoot '../reference_harness/WallDistanceReading.java')
    if(-not $pzHasCaptureCommands -or ($pzAgentSources | Where-Object LastWriteTimeUtc -gt (Get-Item -LiteralPath $pzDefaultAgent).LastWriteTimeUtc)){
        & (Join-Path $PSScriptRoot 'build_reference_agent.ps1') -ProjectRoot $AgentRoot
    }
    $pzTap=Join-Path $AgentRoot 'local\audio-tap\audio_tap.dll'
    $pzTapSource=Get-Item -LiteralPath (Join-Path $PSScriptRoot 'audio_tap.cpp')
    $pzHaveTap=Test-Path -LiteralPath $pzTap
    if(($pzHaveTap -and $pzTapSource.LastWriteTimeUtc -gt (Get-Item -LiteralPath $pzTap).LastWriteTimeUtc) -or (-not $pzHaveTap -and ($WithAudio -or $StartScenario))){
        & (Join-Path $PSScriptRoot 'build_audio_tap.ps1') -ProjectRoot $AgentRoot
    }
}
$pzSource=if($Installation){$Installation}else{Join-Path (Split-Path -Parent $pzRoot) 'Project.Zomboid.v42.22.2'}
$pzRun=Join-Path $pzRoot "local\reference\runs\$RunName"
$pzCache=if($CacheDirectory){$CacheDirectory}else{Join-Path $pzRoot 'local\reference\game-cache'}
New-Item -ItemType Directory -Path "$pzRun\commands" -Force | Out-Null
New-Item -ItemType Directory -Path "$pzCache\Screenshots\$RunName" -Force | Out-Null
$pzArgs=@('-Djava.awt.headless=true','--enable-native-access=ALL-UNNAMED','--add-exports=java.base/jdk.internal.misc=ALL-UNNAMED',
    ('-javaagent:'+(Join-Path $AgentRoot 'local\capture-agent\reference-agent.jar')+'='+$pzRun),
    ('-Dreference.tap='+(Join-Path $AgentRoot 'local\audio-tap\audio_tap.dll')),
    ('-Dreference.ffmpeg='+(Get-Command ffmpeg).Source),('-Dreference.fps='+$CaptureFps),('-Dreference.seconds='+$CaptureSeconds),
    '-Xmx4096m','-Dzomboid.steam=0','-Djava.library.path=.','-cp','projectzomboid.jar','zombie.gameStates.MainScreenState','-nosteam',('-cachedir='+$pzCache))
if($StartScenario){
    "MainScreen.startTutorial()" | Set-Content -LiteralPath "$pzRun\commands\001.menu.lua" -Encoding utf8
    'continue loaded world' | Set-Content -LiteralPath "$pzRun\commands\002.enter"
    (Join-Path $pzRun 'native-mixer.wav') | Set-Content -LiteralPath "$pzRun\commands\003.ingame.audio-start"
    'native render capture' | Set-Content -LiteralPath "$pzRun\commands\004.ingame.video-start"
    $pzScript=Get-Content -LiteralPath (Join-Path $PSScriptRoot 'reference_walkthrough.lua') -Raw
    $pzScript=$pzScript.Replace('__RUN_NAME__',$RunName)
    $pzScript | Set-Content -LiteralPath "$pzRun\commands\005.ingame.lua" -Encoding utf8
}
# Start-Process joins its argument array into a Windows command line. Quoted path
# arguments need doubled trailing backslashes before their closing quote.
$pzLaunchArgs=foreach($pzArg in $pzArgs){
    if($pzArg -match '\s'){'"' + ($pzArg -replace '(\\+)$','$1$1') + '"'}else{$pzArg}
}
$pzProcess=Start-Process -FilePath "$pzSource\jre64\bin\java.exe" -ArgumentList $pzLaunchArgs -WorkingDirectory $pzSource -WindowStyle Hidden -PassThru -RedirectStandardOutput "$pzRun\stdout.log" -RedirectStandardError "$pzRun\stderr.log"
@{pid=$pzProcess.Id;args=$pzArgs;run=$RunName;capture='native game framebuffer and FMOD master DSP'} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$pzRun\launch.json"
Write-Output "Reference process $($pzProcess.Id); evidence $pzRun"
