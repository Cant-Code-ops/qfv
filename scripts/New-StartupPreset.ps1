<#
.SYNOPSIS
Build a local prewarm list for the first scene of a recorded Vulkan run.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Log,
    [Parameter(Mandatory)] [string] $Record,
    [Parameter(Mandatory)] [string] $Output,
    [ValidateRange(0, 120)] [int] $SecondsAfterScene = 10
)

$ErrorActionPreference = 'Stop'
$logPath = (Resolve-Path -LiteralPath $Log).Path
$recordPath = (Resolve-Path -LiteralPath $Record).Path
$outputPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output)
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$rootPrefix = $root.TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar
if ($outputPath.StartsWith($rootPrefix, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Write the generated preset outside the repository.'
}

$timestamp = '^(?<time>\d{4}-\d{2}-\d{2}T[\d:.]+Z)'
$draws = [regex]($timestamp + '.*?\b\d+(?:\.\d+)? fps, \d+(?:\.\d+)? ms/frame .*?, (?<draws>\d+) draws/frame')
$bind = [regex]($timestamp + '.*?first bind pipeline=(?<pipeline>\S+) frame=(?<frame>\d+) stage="(?<stage>[a-z]+)".*?hash=(?<hash>[0-9a-f]{16})')
$culture = [Globalization.CultureInfo]::InvariantCulture
$sceneStart = $null
foreach ($line in [IO.File]::ReadLines($logPath)) {
    $sample = $draws.Match($line)
    if (!$sample.Success -or [int]$sample.Groups['draws'].Value -le 3000) { continue }
    $time = [DateTimeOffset]::Parse($sample.Groups['time'].Value, $culture)
    if ($null -eq $sceneStart -or $time -lt $sceneStart) {
        $sceneStart = $time
    }
}
if ($null -eq $sceneStart) { throw 'The log has no high-draw scene sample.' }
$cutoff = $sceneStart.AddSeconds($SecondsAfterScene)

$shaderGroups = @{}
foreach ($line in [IO.File]::ReadLines($logPath)) {
    $match = $bind.Match($line)
    if (!$match.Success) { continue }
    if ([DateTimeOffset]::Parse($match.Groups['time'].Value, $culture) -gt $cutoff) {
        continue
    }
    $key = $match.Groups['pipeline'].Value + '/' + $match.Groups['frame'].Value
    if (!$shaderGroups.ContainsKey($key)) {
        $shaderGroups[$key] = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    }
    [void]$shaderGroups[$key].Add($match.Groups['stage'].Value + ':' + $match.Groups['hash'].Value)
}

$bindings = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
foreach ($shaders in $shaderGroups.Values) {
    [void]$bindings.Add((($shaders | Sort-Object) -join ','))
}
$records = [Collections.Generic.List[string]]::new()
$seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
$counts = @{ c = 0; g = 0; f = 0 }
foreach ($line in [IO.File]::ReadLines($recordPath)) {
    $fields = $line.Split("`t", 3)
    if ($fields.Length -lt 2 -or !$counts.ContainsKey($fields[0])) { continue }
    $stages = ($fields[1].Split(',') | Sort-Object) -join ','
    if ($bindings.Contains($stages) -and $seen.Add($line)) {
        $records.Add($line)
        $counts[$fields[0]]++
    }
}
if (!$counts.c -or !$counts.g) {
    throw 'Use the log and pipeline record from the same run with compute and graphics pipelines.'
}

$stream = [IO.File]::Open($outputPath, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
try {
    $writer = [IO.StreamWriter]::new($stream, [Text.UTF8Encoding]::new($false))
    try {
        $writer.NewLine = "`n"
        $writer.WriteLine('# Local first-scene preset')
        $writer.WriteLine("# core $($records.Count)")
        foreach ($recordLine in $records) { $writer.WriteLine($recordLine) }
    } finally { $writer.Dispose() }
} finally { $stream.Dispose() }
Write-Output "$($records.Count) records: $($counts.c) compute, $($counts.g) graphics, $($counts.f) fades"
