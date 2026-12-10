[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
# Never connect to the user's running Word instance or inspect existing documents.
if (Get-Process -Name WINWORD -ErrorAction SilentlyContinue) { throw 'Word is already running. Close it before the isolated probe.' }
$artifactRoot = Join-Path $root 'artifacts\word-com'
[IO.Directory]::CreateDirectory($artifactRoot) | Out-Null
$fixturePath = Join-Path $artifactRoot ('Reservoir-M0-synthetic-word-fixture-' + [DateTimeOffset]::Now.ToUnixTimeMilliseconds() + '.docx')
if (Test-Path -LiteralPath $fixturePath) { throw 'A fixture already exists; use a new probe directory or inspect it explicitly.' }
$word = $null
$document = $null
$cleanupWarnings = @()
$result = $null
try {
    $word = New-Object -ComObject Word.Application
    $word.Visible = $false
    $word.DisplayAlerts = 0
    $document = $word.Documents.Add()
    $document.Content.Text = "Reservoir M0 page one`rSynthetic paragraph one.`r"
    $document.Paragraphs.Item(1).OutlineLevel = 1
    foreach ($pageNumber in @(2, 3)) {
        $end = $document.Range($document.Content.End - 1, $document.Content.End - 1)
        $end.InsertBreak(7)
        $start = $document.Content.End - 1
        $end = $document.Range($start, $start)
        $end.InsertAfter("Reservoir M0 page $pageNumber`rSynthetic paragraph $pageNumber.`r")
        $document.Range($start, $document.Content.End - 1).Paragraphs.Item(1).OutlineLevel = 1
    }
    $document.SaveAs2($fixturePath, 16)
    $document.Repaginate()
    $word.Selection.GoTo(1, 1, 3) | Out-Null
    $word.Selection.MoveDown(5, 1) | Out-Null

    $timer = [Diagnostics.Stopwatch]::StartNew()
    $fullPath = $document.FullName
    if ($fullPath -ne $fixturePath) { throw 'The open document is not the dedicated fixture.' }
    $currentPage = $word.Selection.Information(3)
    $cursor = $word.Selection.Range.Start
    $paragraphs = $document.Range(0, $cursor).Paragraphs
    $heading = $null
    $examined = 0
    for ($i = $paragraphs.Count; $i -ge 1 -and $examined -lt 300; $i--) {
        $paragraph = $paragraphs.Item($i)
        $examined++
        if ($paragraph.OutlineLevel -lt 10) { $heading = $paragraph.Range.Text.Trim(); break }
    }
    $timer.Stop()
    $result = [ordered]@{
        syntheticOnly = $true
        fileName = [IO.Path]::GetFileName($fullPath)
        page = $currentPage
        heading = $heading
        metadataMilliseconds = $timer.ElapsedMilliseconds
        passed = ($currentPage -eq 3 -and $heading -eq 'Reservoir M0 page 3' -and $timer.ElapsedMilliseconds -lt 3000)
    }
    if (-not $result.passed) { throw 'Word metadata did not meet M0 acceptance.' }
} finally {
    # Closing the last hidden document can terminate the COM server before Quit.
    if ($document) { try { $document.Close(0) } catch { $cleanupWarnings += 'Close: ' + $_.Exception.HResult } }
    if ($word) { try { $word.Quit(0) } catch { $cleanupWarnings += 'Quit: ' + $_.Exception.HResult } }
    if ($document) { try { [Runtime.InteropServices.Marshal]::FinalReleaseComObject($document) | Out-Null } catch { $cleanupWarnings += 'Release document: ' + $_.Exception.HResult } }
    if ($word) { try { [Runtime.InteropServices.Marshal]::FinalReleaseComObject($word) | Out-Null } catch { $cleanupWarnings += 'Release application: ' + $_.Exception.HResult } }
}
$result.cleanupWarnings = $cleanupWarnings
$result.wordProcessPresentAfterCleanup = [bool](Get-Process -Name WINWORD -ErrorAction SilentlyContinue)
$json = $result | ConvertTo-Json
[IO.File]::WriteAllText((Join-Path $root 'docs\evidence\word-com-Windows.json'), $json, [Text.UTF8Encoding]::new($false))
$json
