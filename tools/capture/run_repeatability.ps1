param([string]$ProjectRoot='D:\Dev\Bevy\survival-lab',
    [string]$AgentRoot=(Split-Path -Parent (Split-Path -Parent $PSScriptRoot)),
    [string]$RunName='repeatability01')
$ErrorActionPreference='Stop'
$pzRun=Join-Path $ProjectRoot "local\reference\runs\$RunName"
$pzCache=Join-Path $ProjectRoot 'local\reference\repeatability-cache'
New-Item -ItemType Directory -Path $pzCache -Force | Out-Null
$pzOptions=Join-Path $ProjectRoot 'local\reference\game-cache\options.ini'
if(Test-Path -LiteralPath $pzOptions){Copy-Item -LiteralPath $pzOptions -Destination (Join-Path $pzCache 'options.ini') -Force}
& (Join-Path $PSScriptRoot 'run_reference.ps1') -RunName $RunName -ProjectRoot $ProjectRoot -AgentRoot $AgentRoot -CacheDirectory $pzCache
$pzSequence=0
function New-PzCommand([string]$Suffix,[string]$Content){
    $script:pzSequence++
    $pzPath=Join-Path $pzRun ('commands\{0:d4}.{1}' -f $script:pzSequence,$Suffix)
    [IO.File]::WriteAllText($pzPath,$Content,[Text.UTF8Encoding]::new($false))
    return $pzPath
}
function Wait-PzLog([string]$Marker,[int]$Seconds=40){
    $pzUntil=[DateTime]::UtcNow.AddSeconds($Seconds)
    while([DateTime]::UtcNow -lt $pzUntil){
        if((Test-Path -LiteralPath "$pzRun\stdout.log") -and (Select-String -LiteralPath "$pzRun\stdout.log" -SimpleMatch -Pattern $Marker -Quiet)){return}
        Start-Sleep -Milliseconds 250
    }
    throw "Native reference marker missing: $Marker"
}
New-PzCommand 'menu.lua' 'MainScreen.startTutorial()' | Out-Null
New-PzCommand 'enter' 'continue tutorial' | Out-Null
$pzSetup=(Get-Content -LiteralPath (Join-Path $PSScriptRoot 'reference_repeatability.lua') -Raw).Replace('__RUN_NAME__',$RunName)
New-PzCommand 'ingame.lua' $pzSetup | Out-Null
Wait-PzLog 'REFERENCE_REPEAT ready' 80
$pzProtocol=[ordered]@{kind='original-vs-original native paused-scene probes';scenes=@('stationary','inventory','door_zombie');trialsPerScene=3;worldPause='setGameSpeed(0) after two-second scene/render warmup';controlled=@('same process','same paused scene','same supplied scalar controls','same UI sound event name');uncontrolled=@('render/UI animation time','camera interpolation','FMOD ambience/mixer phase','audio callback timing','OS/injected performance overlay');pcm='FMOD active master DSP; no desktop loopback';event='UISelectListItem';requestedAudioSeconds=2.25;run=$RunName}
$pzProtocol | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$pzRun\probe-protocol.json" -Encoding utf8
foreach($pzScene in @('stationary','inventory','door_zombie')){
    New-PzCommand 'ingame.lua' "setGameSpeed(1);getGameTime():setTimeOfDay(12);ReferenceRepeatability.scene('$pzScene')" | Out-Null
    Start-Sleep -Seconds 2
    New-PzCommand 'ingame.lua' "setGameSpeed(0);print('REFERENCE_REPEAT frozen','$pzScene',getTimestampMs())" | Out-Null
    Start-Sleep -Seconds 1
    foreach($pzTrial in 1..3){
        New-PzCommand 'ingame.lua' "ReferenceRepeatability.capture('$pzScene',$pzTrial)" | Out-Null
        Start-Sleep -Milliseconds 1250
        $pzAudio=Join-Path $pzRun "$pzScene-$pzTrial.wav"
        New-PzCommand 'ingame.audio-start' $pzAudio | Out-Null
        Start-Sleep -Milliseconds 750
        New-PzCommand 'ingame.lua' "ReferenceRepeatability.sound('$pzScene',$pzTrial)" | Out-Null
        Start-Sleep -Milliseconds 2250
        New-PzCommand 'ingame.audio-stop' 'stop native PCM' | Out-Null
        Start-Sleep -Milliseconds 750
        Copy-Item -LiteralPath "$pzRun\audio-start.json" -Destination "$pzRun\$pzScene-$pzTrial.start.json" -Force
    }
}
New-PzCommand 'ingame.lua' "print('REFERENCE_REPEAT finished',getTimestampMs())" | Out-Null
Wait-PzLog 'REFERENCE_REPEAT finished' 20
Write-Output "Native paused-scene probes finished: $pzRun"
