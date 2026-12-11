param(
    [int]$Trials=3,
    [string]$RunSet='comparison',
    [string]$AgentJar='D:\Dev\Bevy\survival-lab-capture\local\capture-agent\reference-agent.jar',
    [string]$Source='D:\Dev\Bevy\Project.Zomboid.v42.22.2',
    [string]$Options='D:\Dev\Bevy\survival-lab\local\reference\game-cache\options.ini',
    [int]$TimeoutSeconds=90
)
$ErrorActionPreference='Stop'
$probeRoot=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$probeOutput=Join-Path $probeRoot ("local\observation-effects\"+$RunSet)
New-Item -ItemType Directory -Path $probeOutput -Force | Out-Null
$probeAgent=Join-Path $probeOutput 'reference-agent.snapshot.jar'
Copy-Item -LiteralPath $AgentJar -Destination $probeAgent -Force
$probeOptions=Join-Path $probeOutput 'options.snapshot.ini'
if(Test-Path -LiteralPath $Options) { Copy-Item -LiteralPath $Options -Destination $probeOptions -Force }
$probeSourceScript=Join-Path $PSScriptRoot 'Probe.lua'
$probeLaunches=@()
foreach($probeArm in @('uninstrumented','instrumented')) {
    for($probeTrial=1;$probeTrial -le $Trials;$probeTrial++) {
        $probeRun=Join-Path $probeOutput ("$probeArm-$probeTrial")
        $probeCache=Join-Path $probeRun 'cache'
        $probeMod=Join-Path $probeCache 'mods\ReferenceProbe'
        if(Test-Path -LiteralPath (Join-Path $probeRun 'launch.json')) { throw "Use a fresh output directory: $probeRun already has a launch record." }
        New-Item -ItemType Directory -Path (Join-Path $probeMod 'common') -Force | Out-Null
        New-Item -ItemType Directory -Path (Join-Path $probeMod '42\media\lua\client') -Force | Out-Null
        New-Item -ItemType Directory -Path (Join-Path $probeRun 'agent\commands') -Force | Out-Null
        "name=Reference Observation Probe`nid=ReferenceProbe`ndescription=Local coarse instrumentation comparison" | Set-Content -LiteralPath (Join-Path $probeMod '42\mod.info') -Encoding utf8
        Copy-Item -LiteralPath $probeSourceScript -Destination (Join-Path $probeMod '42\media\lua\client\Probe.lua')
        "VERSION = 1,`nmods`n{`n mod = ReferenceProbe,`n}`nmaps`n{`n}`n" | Set-Content -LiteralPath (Join-Path $probeCache 'mods\default.txt') -Encoding utf8
        '' | Set-Content -LiteralPath (Join-Path $probeCache 'mods\reset-mods-42_00.txt') -Encoding ascii
        if(Test-Path -LiteralPath $probeOptions) { Copy-Item -LiteralPath $probeOptions -Destination (Join-Path $probeCache 'options.ini') }
        $probeArgs=@('-Djava.awt.headless=true','--enable-native-access=ALL-UNNAMED','--add-exports=java.base/jdk.internal.misc=ALL-UNNAMED',
            '-Xmx3072m','-Dzomboid.steam=0','-Djava.library.path=.','-cp','projectzomboid.jar','zombie.gameStates.MainScreenState','-nosteam',('-cachedir='+$probeCache))
        if($probeArm -eq 'instrumented') { $probeArgs=@(('-javaagent:'+$probeAgent+'='+(Join-Path $probeRun 'agent')))+$probeArgs }
        $probeStart=[DateTime]::UtcNow
        $probeProcess=Start-Process -FilePath (Join-Path $Source 'jre64\bin\java.exe') -ArgumentList $probeArgs -WorkingDirectory $Source -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $probeRun 'stdout.log') -RedirectStandardError (Join-Path $probeRun 'stderr.log')
        $probeRecord=[ordered]@{arm=$probeArm;trial=$probeTrial;pid=$probeProcess.Id;startedAtUtc=$probeStart.ToString('o');source=$Source;cache=$probeCache;args=$probeArgs;agentCommands='empty; no video/audio/input commands';probeSha256=(Get-FileHash -LiteralPath $probeSourceScript -Algorithm SHA256).Hash.ToLowerInvariant();agentSha256=(Get-FileHash -LiteralPath $probeAgent -Algorithm SHA256).Hash.ToLowerInvariant()}
        $probeRecord | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $probeRun 'launch.json') -Encoding utf8
        $probeLaunches+=$probeRecord
        try {
            $probeResult=$null
            while(([DateTime]::UtcNow-$probeStart).TotalSeconds -lt $TimeoutSeconds) {
                $probeResult=Get-ChildItem -LiteralPath $probeCache -Recurse -File -Filter 'observation-probe.jsonl' -ErrorAction SilentlyContinue | Select-Object -First 1
                if($probeResult) { break }
                $probeStdout=Get-Content -LiteralPath (Join-Path $probeRun 'stdout.log') -Raw -ErrorAction SilentlyContinue
                if($probeStdout -and $probeStdout.Contains('OBSERVATION_PROBE completed')) { break }
                if($probeProcess.HasExited) { throw "Owned probe process $($probeProcess.Id) exited before results: $probeArm-$probeTrial" }
                Start-Sleep -Milliseconds 500
            }
            if(-not $probeResult -and -not ($probeStdout -and $probeStdout.Contains('OBSERVATION_PROBE completed'))) { throw "Probe timeout: $probeArm-$probeTrial; inspect $probeRun" }
            $probeRows=@([regex]::Matches($probeStdout,'OBSERVATION_PROBE_ROW (\{[^\r\n]+\})') | ForEach-Object { $_.Groups[1].Value })
            if($probeRows.Count -ne 13) { throw "Expected 13 measured query rows, got $($probeRows.Count): $probeRun" }
            $probeRows | Set-Content -LiteralPath (Join-Path $probeRun 'observation-probe.jsonl') -Encoding utf8
            Write-Output "$($probeArm)-$($probeTrial): measured $($probeRows.Count) query rows in $([math]::Round(([DateTime]::UtcNow-$probeStart).TotalSeconds,1))s"
        } finally {
            # Stop only the process object created by this iteration. No global
            # process-name lookup and no interaction with existing game/Bevy PIDs.
            $probeProcess.Refresh()
            if(-not $probeProcess.HasExited) { Stop-Process -Id $probeProcess.Id }
        }
    }
}
$probeLaunches | ConvertTo-Json -Depth 7 | Set-Content -LiteralPath (Join-Path $probeOutput 'launch-manifest.json') -Encoding utf8
Write-Output "Observation trials completed under $probeOutput"
