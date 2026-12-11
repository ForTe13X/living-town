param([string]$ProjectRoot=(Split-Path -Parent (Split-Path -Parent $PSScriptRoot)))
$ErrorActionPreference = 'Stop'
$pzRoot = $ProjectRoot
$pzOutput = Join-Path $pzRoot 'local\capture-agent'
New-Item -ItemType Directory -Path $pzOutput -Force | Out-Null
$pzAsmJar = Join-Path $pzRoot 'local\asm-9.9.jar'
if (-not (Test-Path -LiteralPath $pzAsmJar)) {
    Invoke-WebRequest -Uri 'https://repo.maven.apache.org/maven2/org/ow2/asm/asm/9.9/asm-9.9.jar' -OutFile $pzAsmJar
}
& javac -cp $pzAsmJar -d $pzOutput (Join-Path $PSScriptRoot 'ReferenceAgent.java') (Join-Path $PSScriptRoot 'NativeFrameCapture.java') (Join-Path $PSScriptRoot 'DoorLoadOffsets.java') (Join-Path $PSScriptRoot 'LiveDoorRecords.java') (Join-Path $PSScriptRoot 'LiveInteriorSound.java') (Join-Path $PSScriptRoot 'LiveFootstepSurface.java') (Join-Path $PSScriptRoot '../reference_harness/WallDistanceReading.java')
if ($LASTEXITCODE -ne 0) { throw 'Agent compilation failed' }
"Premain-Class: ReferenceAgent`n`n" | Set-Content -LiteralPath (Join-Path $pzOutput 'MANIFEST.MF') -Encoding ascii
Push-Location $pzOutput
try {
    & jar xf $pzAsmJar org
    if ($LASTEXITCODE -ne 0) { throw 'ASM extraction failed' }
    $pzAgentClasses = @(Get-ChildItem -File -Path 'ReferenceAgent*.class','NativeFrameCapture*.class','DoorLoadOffsets*.class','LiveDoorRecords.class','LiveInteriorSound.class','LiveFootstepSurface.class','WallDistanceReading.class' | ForEach-Object Name)
    & jar cfm reference-agent.jar MANIFEST.MF @pzAgentClasses org
    if ($LASTEXITCODE -ne 0) { throw 'Agent packaging failed' }
} finally { Pop-Location }
Write-Output (Join-Path $pzOutput 'reference-agent.jar')
