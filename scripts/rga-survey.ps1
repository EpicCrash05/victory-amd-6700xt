# Compiles translated compute shaders (.dxil, as `victory translate --list` writes them with VICTORY_EMIT_DUMP)
# for the 6700 XT (gfx1031) with Radeon GPU Analyzer and prints what each costs the card: VGPRs, spills,
# scratch, LDS, loops (on RDNA most are waterfalls over per-lane descriptors), loads and stores.
# A root signature for each is made from its own resource bindings (dxc -dumpbin), compiled with the SDK's
# dxc: RGA's own parser refuses CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED.
#   scripts\rga-survey.ps1 -Dir %LOCALAPPDATA%\victory-belobug\emit-top
param([Parameter(Mandatory)][string]$Dir, [string]$Out = (Join-Path $env:TEMP 'victory-rga'),
    [string]$Rga = 'I:\Claude\amd-rdts\rdts\RadeonDeveloperToolSuite-2026-10-02-1872\rga.exe',
    [string]$Dxc = 'C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\dxc.exe', [string]$Asic = 'gfx1031')
New-Item -ItemType Directory -Force $Out | Out-Null
foreach ($f in Get-ChildItem $Dir -Filter *.dxil) {
    $hash = [regex]::Match($f.Name, '__([0-9a-f]{16})__').Groups[1].Value
    $name = ($f.Name -replace '_Wrapped.*', '') -replace '^.*?(CS_)', '$1'
    $dump = & $Dxc -dumpbin $f.FullName 2>&1 | ForEach-Object { "$_" }
    $parts = @()
    foreach ($l in $dump) {
        if ($l -match '^;\s+\S*\s+(cbuffer|texture|UAV|sampler)\s+\S+\s+\S+\s+\S+\s+([a-z]+)(\d+)(?:,space(\d+))?\s+(\S+)') {
            # (constant buffers bind as cb0: b0 in a root signature)
            $kind = $Matches[1]; $reg = "$($Matches[2] -replace '^cb$', 'b')$($Matches[3])"; $space = if ($Matches[4]) { $Matches[4] } else { '0' }; $n = $Matches[5]
            if ($n -eq 'unbounded') { $n = 'unbounded' }
            switch ($kind) {
                'cbuffer' { $parts += "CBV($reg, space=$space)" }
                'texture' { $parts += "DescriptorTable(SRV($reg, space=$space, numDescriptors=$n))" }
                'UAV' { $parts += "DescriptorTable(UAV($reg, space=$space, numDescriptors=$n))" }
                'sampler' { $parts += "DescriptorTable(Sampler($reg, space=$space, numDescriptors=$n))" }
            }
        }
    }
    $rs = 'RootFlags(CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED | SAMPLER_HEAP_DIRECTLY_INDEXED)' + (($parts | ForEach-Object { ", $_" }) -join '')
    Set-Content -Encoding ascii "$Out\$hash.rs.hlsl" "#define RS `"$rs`""
    & $Dxc -T rootsig_1_1 -E RS "$Out\$hash.rs.hlsl" -Fo "$Out\$hash.rs.bin" 2>&1 | Out-Null
    & $Rga -s dx12 -c $Asic --cs-blob $f.FullName --rs-bin "$Out\$hash.rs.bin" -a "$Out\$hash.csv" --isa "$Out\$hash.isa" 2>&1 | Out-Null
    $csv = "$Out\$($Asic)_$($hash)_comp.csv"; $isaf = "$Out\$($Asic)_$($hash)_comp.isa"
    if (-not (Test-Path $csv)) { "{0} {1,-60} RGA failed" -f $hash, $name; continue }
    $st = (Get-Content $csv)[1] -split ','
    $isa = Get-Content $isaf
    $wave = if (($dump | Select-String 'WaveSize=64')) { 64 } else { 32 }
    $threads = [regex]::Match(($dump -join ' '), 'NumThreads=\((\d+),(\d+),(\d+)\)')
    $tg = if ($threads.Success) { [int]$threads.Groups[1].Value * [int]$threads.Groups[2].Value * [int]$threads.Groups[3].Value } else { 0 }
    [pscustomobject]@{
        Hash = $hash; Shader = $name.Substring(0, [Math]::Min(48, $name.Length)); Wave = $wave; Group = $tg
        VGPR = [int]$st[10]; Spill = [int]$st[11]; SGPR = [int]$st[7]; Scratch = [int]$st[1]; LDS = [int]$st[5]
        Loops = ($isa | Select-String 's_cbranch_execnz').Count; RFL = ($isa | Select-String 'v_readfirstlane').Count
        Loads = ($isa | Select-String 'buffer_load|image_load|image_sample|global_load').Count; Barriers = ($isa | Select-String 's_barrier').Count
    }
}
