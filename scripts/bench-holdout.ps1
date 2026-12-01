# Held-out check for a bench-models.ps1 output directory.
#
# A search scores every candidate on the same few instances (fixed seeds), so
# its best card can be the one that happens to fit those instances. This
# script takes the first working card and the best card of every run and
# scores both again on instances no search step saw (RSI_SEED_OFFSET shifts
# the evaluator's seeds). If the held-out amplification is close to the
# in-search one, the gain is real; if it collapses towards 1, the search
# fitted its test instances.
#
# The task pack must read RSI_SEED_OFFSET (tasks/pack-v2 does).
#
# Example:
#   powershell -File scripts\bench-holdout.ps1 -Dir D:\Dev\repos\temp\rsi_gate_new
param(
    [Parameter(Mandatory = $true)][string]$Dir,
    [string]$Pack = '',
    [int]$Offset = 1000,
    [int]$TimeoutSecs = 90,
    [string]$Exe = '',
    [string]$Python = ''
)

$ErrorActionPreference = 'Continue'
# Not a parameter default: Windows PowerShell 5.1 has no $PSScriptRoot there
# once a parameter is mandatory.
if (-not $Pack) { $Pack = Join-Path $PSScriptRoot '..\tasks\pack-v2' }
if (-not $Exe) { $Exe = Join-Path $Dir 'rsicraft.exe' }
if (-not (Test-Path -LiteralPath $Exe)) {
    Write-Host "[ERROR] $Exe not found" -ForegroundColor Red
    exit 1
}
if (-not $Python) { $Python = $env:RSICRAFT_PYTHON }
if (-not $Python) {
    # Same choice as the local sandbox: the newest uv-managed CPython.
    $uv = Join-Path $env:APPDATA 'uv\python'
    $best = Get-ChildItem -LiteralPath $uv -Directory -Filter 'cpython-3.*' -ErrorAction SilentlyContinue |
        Sort-Object { [version](($_.Name -split '-')[1]) } | Select-Object -Last 1
    if ($best) { $Python = Join-Path $best.FullName 'python.exe' } else { $Python = 'python' }
}
$inv = [cultureinfo]::InvariantCulture
$work = Join-Path ([IO.Path]::GetTempPath()) ('rsi-holdout-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $work | Out-Null
$utf8 = New-Object Text.UTF8Encoding($false)

function Get-HeldOutScore([string]$code, [string]$evaluator) {
    [IO.File]::WriteAllText((Join-Path $work 'candidate.py'), $code, $utf8)
    [IO.File]::WriteAllText((Join-Path $work 'evaluator.py'), $evaluator, $utf8)
    $psi = New-Object Diagnostics.ProcessStartInfo
    $psi.FileName = $Python
    $psi.Arguments = '-B evaluator.py'
    $psi.WorkingDirectory = $work
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $psi.EnvironmentVariables['RSI_SEED_OFFSET'] = "$Offset"
    $psi.EnvironmentVariables['PYTHONIOENCODING'] = 'utf-8'
    $p = [Diagnostics.Process]::Start($psi)
    $outTask = $p.StandardOutput.ReadToEndAsync()
    $errTask = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit($TimeoutSecs * 1000)) {
        try { $p.Kill() } catch { }
        return 0.0
    }
    $line = ($outTask.Result -split "`n" | Where-Object { $_ -like 'RSI_METRIC_JSON=*' } | Select-Object -Last 1)
    if (-not $line) { return 0.0 }
    try {
        $m = ($line -replace '^RSI_METRIC_JSON=', '') | ConvertFrom-Json
        if ($m.status -ne 'SUCCESS') { return 0.0 }
        return [double]$m.score
    } catch { return 0.0 }
}

$rows = @()
Get-ChildItem -LiteralPath $Dir -Directory | ForEach-Object {
    $model = $_.Name
    Get-ChildItem -LiteralPath $_.FullName -Filter '*.db' | ForEach-Object {
        $task = $_.BaseName -replace '-t\d+$', ''
        $evalFile = Get-ChildItem -LiteralPath $Pack -Filter '*.py' |
            Where-Object { (Get-Content -LiteralPath $_.FullName -TotalCount 1) -match ('^# id:\s*' + [regex]::Escape($task) + '\s*$') } |
            Select-Object -First 1
        if (-not $evalFile) { return }
        $evaluator = [IO.File]::ReadAllText($evalFile.FullName)
        $bundle = $null
        try { $bundle = ((& $Exe --db $_.FullName --json export --task-id $task 2>$null) -join "`n") | ConvertFrom-Json } catch { $bundle = $null }
        if ($null -eq $bundle -or $null -eq $bundle.cards) { return }
        $ok = @($bundle.cards | Sort-Object created_at | Where-Object { $_.execution_status -eq 'SUCCESS' -and $_.primary_score -gt 0 })
        if ($ok.Count -eq 0) { return }
        $first = $ok[0]
        $best = $ok | Sort-Object primary_score -Descending | Select-Object -First 1
        $firstHeld = Get-HeldOutScore $first.code $evaluator
        $bestHeld = if ($best.card_id -eq $first.card_id) { $firstHeld } else { Get-HeldOutScore $best.code $evaluator }
        $rows += [pscustomobject]@{
            model      = $model
            task       = $task
            run        = $_.BaseName
            first      = [math]::Round($first.primary_score, 2)
            best       = [math]::Round($best.primary_score, 2)
            amp        = [math]::Round($best.primary_score / [math]::Max($first.primary_score, 0.01), 3)
            first_held = [math]::Round($firstHeld, 2)
            best_held  = [math]::Round($bestHeld, 2)
            amp_held   = if ($firstHeld -gt 0) { [math]::Round($bestHeld / $firstHeld, 3) } else { 0 }
            best_op    = $best.operator_used
        }
    }
}
Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue

if ($rows.Count -eq 0) {
    Write-Host 'No runs with a working candidate.'
    exit 0
}
$rows | Sort-Object model, task, run | Format-Table -AutoSize | Out-String -Width 220 | Write-Host

function Get-Median($values) {
    $v = @($values | Sort-Object)
    if ($v.Count -eq 0) { return 0 }
    if ($v.Count % 2) { return $v[($v.Count - 1) / 2] }
    return ($v[$v.Count / 2 - 1] + $v[$v.Count / 2]) / 2
}
$held = @($rows | Where-Object { $_.amp_held -gt 0 })
Write-Host ('Runs: {0}   held-out seeds offset: {1}' -f $rows.Count, $Offset)
Write-Host ('Median amplification in search: {0}' -f (Get-Median ($rows | ForEach-Object { $_.amp })).ToString('F3', $inv))
Write-Host ('Median amplification held out:  {0}   (over {1} runs whose first card also works held out)' -f (Get-Median ($held | ForEach-Object { $_.amp_held })).ToString('F3', $inv), $held.Count)
Write-Host ('Runs whose best card beats the first card held out: {0} of {1}' -f @($rows | Where-Object { $_.best_held -gt $_.first_held }).Count, $rows.Count)
$rows | Export-Csv -LiteralPath (Join-Path $Dir 'holdout.csv') -NoTypeInformation
