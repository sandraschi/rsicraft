# Search curve and held-out result for a bench-models.ps1 output directory.
#
# For every run it prints the first working score, the best score after a
# third, two thirds and all of the cards, and the built-in held-out check
# (rsicraft holdout). A task has headroom for search when the curve is still
# rising at the end and the held-out gain is clear; a task that reaches its
# final score in the first third is saturated and cannot tell search variants
# apart.
#
# Example:
#   powershell -File scripts\bench-curve.ps1 -Dir D:\Dev\repos\temp\rsi_v3_headroom -Exe target\release\rsicraft.exe
param(
    [Parameter(Mandatory = $true)][string]$Dir,
    [string]$Exe = '',
    [int]$SeedOffset = 1000,
    [int]$TimeoutSecs = 30
)

$ErrorActionPreference = 'Continue'
if (-not $Exe) { $Exe = Join-Path $Dir 'rsicraft.exe' }
if (-not (Test-Path -LiteralPath $Exe)) {
    Write-Host "[ERROR] $Exe not found" -ForegroundColor Red
    exit 1
}

function Get-BestSoFar($cards, [int]$count) {
    $part = @($cards | Select-Object -First $count | Where-Object { $_.execution_status -eq 'SUCCESS' })
    if ($part.Count -eq 0) { return 0 }
    return [math]::Round(($part | Measure-Object primary_score -Maximum).Maximum, 2)
}

$rows = @()
Get-ChildItem -LiteralPath $Dir -Directory | ForEach-Object {
    $model = $_.Name
    Get-ChildItem -LiteralPath $_.FullName -Filter '*.db' | ForEach-Object {
        $task = $_.BaseName -replace '-t\d+$', ''
        $bundle = $null
        try { $bundle = ((& $Exe --db $_.FullName --json export --task-id $task 2>$null) -join "`n") | ConvertFrom-Json } catch { $bundle = $null }
        if ($null -eq $bundle -or $null -eq $bundle.cards) { return }
        $cards = @($bundle.cards | Sort-Object created_at)
        $n = $cards.Count
        if ($n -eq 0) { return }
        $held = $null
        try { $held = ((& $Exe --db $_.FullName --json holdout --task-id $task --seed-offset $SeedOffset --timeout-secs $TimeoutSecs 2>$null) -join "`n") | ConvertFrom-Json } catch { $held = $null }
        $working = @($cards | Where-Object { $_.execution_status -eq 'SUCCESS' -and $_.primary_score -gt 0 })
        $rows += [pscustomobject]@{
            model      = $model
            task       = $task
            run        = $_.BaseName
            cards      = $n
            first      = if ($working.Count) { [math]::Round($working[0].primary_score, 2) } else { 0 }
            third      = Get-BestSoFar $cards ([math]::Ceiling($n / 3))
            two_thirds = Get-BestSoFar $cards ([math]::Ceiling(2 * $n / 3))
            final      = Get-BestSoFar $cards $n
            first_held = if ($held -and $held.baseline) { [math]::Round($held.baseline.score_held_out, 2) } else { '' }
            final_held = if ($held -and $held.best) { [math]::Round($held.best.score_held_out, 2) } else { '' }
            verdict    = if ($held) { $held.verdict } else { 'error' }
        }
    }
}

if ($rows.Count -eq 0) {
    Write-Host 'No runs found.'
    exit 0
}
# The model column stays in curve.csv; on screen it would push the verdict off the line.
$rows | Sort-Object model, task, run |
    Format-Table run, cards, first, third, two_thirds, final, first_held, final_held, verdict -AutoSize |
    Out-String -Width 200 | Write-Host
$rows | Export-Csv -LiteralPath (Join-Path $Dir 'curve.csv') -NoTypeInformation
