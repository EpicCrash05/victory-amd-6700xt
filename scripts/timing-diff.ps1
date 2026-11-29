# Compares two timing runs (VICTORY_GPU_TIMING=1, logs of scripts\trial-amd.ps1) command by command: each
# pipeline's ms a frame averaged over all of a run's reports (a report it is missing from counts 0), the
# biggest differences first. One report alone moves 30-70% with the scene (docs\run-amd-6700xt.md, 142-143).
#   scripts\timing-diff.ps1 run147 run151 [-Top 30]
param([Parameter(Mandatory)][string]$A, [Parameter(Mandatory)][string]$B, [int]$Top = 30)
$dir = Join-Path $env:LOCALAPPDATA 'victory-belobug\logs\trials'
function Read-Run([string]$name) {
    $text = Get-Content (Join-Path $dir "$name.log") -Raw
    $lines = ($text -replace "`r?`n", '') -split '(?=\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+Z)'
    $sum = @{}; $reports = 0; $total = 0.0
    foreach ($l in $lines) {
        if ($l -match 'time by command \(timing run\), all \d+ kinds together: +([\d.]+) ms a frame') {
            if ([double]$Matches[1] -gt 20) { $reports++; $total += [double]$Matches[1] }
        } elseif ($l -match 'time by command \(timing run\): +([\d.]+) ms a frame in ([\d.]+) commands a frame, the longest [\d.]+ ms: (.+)$') {
            $key = ($Matches[3] -replace '\s{2,}', ' ').Trim()
            $sum[$key] = $sum[$key] + [double]$Matches[1]
        }
    }
    [pscustomobject]@{ Reports = [Math]::Max(1, $reports); Total = $total / [Math]::Max(1, $reports); Sum = $sum }
}
$ra = Read-Run $A; $rb = Read-Run $B
"$A : $($ra.Reports) reports, all commands $([Math]::Round($ra.Total, 1)) ms a frame"
"$B : $($rb.Reports) reports, all commands $([Math]::Round($rb.Total, 1)) ms a frame"
$keys = @($ra.Sum.Keys) + @($rb.Sum.Keys) | Sort-Object -Unique
$rows = foreach ($k in $keys) {
    $x = $ra.Sum[$k] / $ra.Reports; $y = $rb.Sum[$k] / $rb.Reports
    [pscustomobject]@{ Diff = [Math]::Round($y - $x, 2); $A = [Math]::Round($x, 2); $B = [Math]::Round($y, 2); Command = $k }
}
$rows | Sort-Object { [Math]::Abs($_.Diff) } -Descending | Select-Object -First $Top | Format-Table -AutoSize | Out-String -Width 220
