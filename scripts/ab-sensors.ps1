# Reads MSI Afterburner's sensors (its shared memory "MAHMSharedMemory": GPU usage, power, clocks, and
# RivaTuner's framerate) while Afterburner runs. One line per sample:
#   scripts\ab-sensors.ps1 -Seconds 30 -Every 2 -Match 'usage|power|clock|frame'
param([int]$Seconds = 0, [double]$Every = 2, [string]$Match = 'GPU usage|GPU1 usage|Power|Core clock|Memory clock|Framerate|Frametime|CPU usage|Temperature')
Add-Type -AssemblyName System.Core
function Read-Sensors {
    try { $m = [System.IO.MemoryMappedFiles.MemoryMappedFile]::OpenExisting('MAHMSharedMemory') } catch { return $null }
    try {
        $v = $m.CreateViewAccessor(0, 0, 'Read')
        if ($v.ReadUInt32(0) -ne 0x4D41484D) { return $null }   # 'MAHM'
        $header = $v.ReadUInt32(8); $count = $v.ReadUInt32(12); $size = $v.ReadUInt32(16)
        $name = New-Object byte[] 260
        $out = [ordered]@{}
        for ($i = 0; $i -lt $count; $i++) {
            $at = $header + $i * $size
            $v.ReadArray($at, $name, 0, 260) | Out-Null
            $n = [Text.Encoding]::ASCII.GetString($name).Split([char]0)[0]
            $v.ReadArray($at + 260, $name, 0, 260) | Out-Null
            $u = [Text.Encoding]::ASCII.GetString($name).Split([char]0)[0]
            $data = $v.ReadSingle($at + 5 * 260)
            if ($n -match $Match -and $data -lt 1e30) { $out["$n"] = '{0:0.#}{1}' -f $data, $u }
        }
        $out
    } finally { $m.Dispose() }
}
$end = (Get-Date).AddSeconds($Seconds)
do {
    $s = Read-Sensors
    if (-not $s) { 'MSI Afterburner is not running (no MAHMSharedMemory)'; return }
    (Get-Date -Format 'HH:mm:ss') + '  ' + (($s.GetEnumerator() | ForEach-Object { "$($_.Key) $($_.Value)" }) -join ' | ')
    if ($Seconds -le 0) { break }
    Start-Sleep -Milliseconds ([int]($Every * 1000))
} while ((Get-Date) -lt $end)
