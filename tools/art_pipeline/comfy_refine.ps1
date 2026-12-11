#Requires -Version 7.2
[CmdletBinding(DefaultParameterSetName = 'Service')]
param(
    [Parameter(Mandatory)][ValidatePattern('^[A-Za-z0-9][A-Za-z0-9_.@-]*$')][string]$SshDestination,
    [Parameter(Mandatory)][string]$InputImage,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [Parameter(Mandatory, ParameterSetName = 'Container')][ValidatePattern('^[a-zA-Z0-9][a-zA-Z0-9_.-]{0,95}$')][string]$Container,
    [Parameter(ParameterSetName = 'Service')][ValidateRange(1, 65535)][int]$RemotePort = 8188,
    [ValidateRange(1, 900)][int]$TimeoutSeconds = 180,
    [ValidateRange(2, 65535)][int]$MaxReferenceSide = 1024,
    [ValidateRange(1, 65535)][int]$PreviewSide = 192,
    [string]$SshConfig,
    [string]$Python = 'py'
)
$ErrorActionPreference = 'Stop'
$source = (Get-Item -LiteralPath $InputImage).FullName
$output = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
if (-not [IO.File]::Exists($source)) { throw 'Choose an input image file.' }
foreach ($name in 'reference.png', 'input_half.png', 'bicubic.png', 'refined.png', 'comparison.png', 'receipt.json') {
    if ([IO.File]::Exists((Join-Path $output $name))) { throw "Output already contains $name. Choose a fresh output directory." }
}
$ssh = (Get-Command ssh -CommandType Application | Select-Object -First 1).Source
$pythonExe = (Get-Command $Python -CommandType Application | Select-Object -First 1).Source
$sshArgs = @('-q', '-T', '-a', '-x', '-o', 'PermitLocalCommand=no', '-o', 'BatchMode=yes', '-o', 'StrictHostKeyChecking=yes', '-o', 'ConnectTimeout=6',
    '-o', 'ControlMaster=no', '-o', 'ControlPath=none', '-o', 'ServerAliveInterval=5', '-o', 'ServerAliveCountMax=2')
if ($SshConfig) { $sshArgs += @('-F', (Get-Item -LiteralPath $SshConfig).FullName) }
$clock = [Diagnostics.Stopwatch]::StartNew()
function Remaining-Milliseconds {
    $left = [int]($TimeoutSeconds * 1000 - $clock.ElapsedMilliseconds)
    if ($left -le 0) { throw 'Experiment deadline expired.' }
    return $left
}
function Start-Child([string]$Executable, [string[]]$Arguments, [switch]$Lease) {
    $info = [Diagnostics.ProcessStartInfo]::new($Executable)
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $Lease.IsPresent
    $info.RedirectStandardOutput = $Lease.IsPresent
    foreach ($arg in $Arguments) { $info.ArgumentList.Add($arg) }
    $process = [Diagnostics.Process]::Start($info)
    if ($Lease) { $process.StandardInput.NewLine = [char]10 }
    return $process
}
function Stop-Child($Process) {
    if ($Process -and -not $Process.HasExited) {
        $Process.Kill($true)
        [void]$Process.WaitForExit(3000)
    }
    if ($Process) { $Process.Dispose() }
}
$holder = $null
$tunnel = $null
$client = $null
try {
    $forwards = & $ssh @sshArgs -G $SshDestination | Where-Object { $_ -match '^(localforward|remoteforward|dynamicforward) ' }
    if ($LASTEXITCODE -ne 0) { throw 'The SSH destination configuration could not be resolved.' }
    if ($forwards) { throw 'Choose a dedicated SSH alias without configured forwards.' }
    if ($Container) {
        $scriptText = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'comfy_scope.sh')).Replace([string][char]13, '')
        $payload = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($scriptText))
        # Container names are restricted to Docker name characters. The remote shell sees the script as base64.
        $leaseCommand = 'flock -n -E 73 "$HOME/.comfy-{0}.lock" sh -c "$(printf %s {1} | base64 -d)" scope {0}' -f $Container, $payload
        $holder = Start-Child $ssh ($sshArgs + @('-o', 'ClearAllForwardings=yes', $SshDestination, $leaseCommand)) -Lease
        $readyLine = $holder.StandardOutput.ReadLineAsync()
        if (-not $readyLine.Wait((Remaining-Milliseconds))) { throw 'SSH container lease timed out.' }
        if ($readyLine.Result -notmatch '^PORT ([0-9]{1,5}) ([01])$') {
            throw 'Container lease unavailable. Check SSH trust, Docker access, scope label, loopback port binding and other active runs.'
        }
        $RemotePort = [int]$Matches[1]
        if ($Matches[2] -eq '1') { Write-Host 'Started the prepared experiment container.' }
    }
    $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
    try {
        $listener.Start()
        $localPort = $listener.LocalEndpoint.Port
    } finally { $listener.Stop() }
    $forward = '127.0.0.1:{0}:127.0.0.1:{1}' -f $localPort, $RemotePort
    $tunnel = Start-Child $ssh ($sshArgs + @('-N', '-o', 'GatewayPorts=no', '-o', 'ExitOnForwardFailure=yes',
        '-L', $forward, $SshDestination))
    $api = "http://127.0.0.1:$localPort"
    while ($true) {
        $left = Remaining-Milliseconds
        if ($tunnel.HasExited) { throw 'The loopback SSH tunnel could not be established.' }
        try {
            $response = Invoke-RestMethod "$api/prompt" -NoProxy -TimeoutSec ([Math]::Max(1, [Math]::Min(2, [Math]::Floor($left / 1000))))
        } catch {
            Start-Sleep -Milliseconds 200
            continue
        }
        if ($null -eq $response.exec_info.queue_remaining) { throw 'The forwarded endpoint did not return a ComfyUI queue.' }
        if ($response.exec_info.queue_remaining -ne 0) { throw 'ComfyUI has queued work. The existing queue was left alone.' }
        break
    }
    if ($holder) {
        $holder.StandardInput.WriteLine('USED')
        $holder.StandardInput.Flush()
    }
    $seconds = [Math]::Max(1, [Math]::Floor((Remaining-Milliseconds) / 1000))
    $client = Start-Child $pythonExe @((Join-Path $PSScriptRoot 'comfy_refine.py'), $source, $output, '--api', $api,
        '--deadline', $seconds, '--max-reference-side', $MaxReferenceSide, '--preview-side', $PreviewSide)
    if (-not $client.WaitForExit((Remaining-Milliseconds))) { throw 'Image refinement exceeded the experiment deadline.' }
    if ($client.ExitCode -ne 0) { throw "Image refinement exited with code $($client.ExitCode)." }
    Write-Host "Completed. $(Join-Path $output 'receipt.json')"
} finally {
    Stop-Child $client
    Stop-Child $tunnel
    if ($holder) {
        try {
            $holder.StandardInput.Close()
            if ($holder.WaitForExit(12000)) {
                $disposition = $holder.StandardOutput.ReadToEnd().Trim()
                if ($disposition -eq 'STOPPED') { Write-Host 'Stopped the container started by this run.' }
                elseif ($disposition -like 'RETAINED_*') { Write-Warning 'The container remains running because its queue was busy or unavailable.' }
            } else { Write-Warning 'Container cleanup is still pending on the SSH host.' }
        } finally { Stop-Child $holder }
    }
}
