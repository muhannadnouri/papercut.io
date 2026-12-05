param([ValidateSet('installers','translation')] $Phase)
$ErrorActionPreference = 'Stop'
if ($Phase -eq 'installers') {
    foreach ($kind in @('msi','nsis')) {
        $ext = if ($kind -eq 'msi') {'msi'} else {'exe'}
        $installer = (Get-ChildItem "$env:CARGO_TARGET_DIR/release/bundle/$kind/*.$ext" -ErrorAction Stop | Select-Object -First 1).FullName
        $folder = "D:\pc-$kind"
        if ($kind -eq 'msi') {
            $p = Start-Process msiexec -Wait -PassThru -ArgumentList "/i `"$installer`" /qn /norestart INSTALLDIR=$folder /l*v evidence\install-msi.log"
        } else {
            $p = Start-Process $installer -Wait -PassThru -ArgumentList "/S /D=$folder"
        }
        if ($p.ExitCode -ne 0) { throw "Installing $kind failed with $($p.ExitCode)" }
        $exe = Get-ChildItem $folder -Filter '*.exe' | Where-Object { $_.Name -notmatch 'uninst' } | Select-Object -First 1
        if (!$exe) { throw "Installer did not create the executable in $folder" }
        $app = Start-Process $exe.FullName -PassThru
        try {
            $deadline = (Get-Date).AddSeconds(60)
            do { Start-Sleep 1; $app.Refresh() } until ($app.HasExited -or $app.MainWindowTitle -eq 'Papercut' -or (Get-Date) -gt $deadline)
            if ($app.HasExited -or $app.MainWindowTitle -ne 'Papercut') { throw "$kind did not open its main window" }
            "$kind opened $($app.MainWindowTitle)" | Tee-Object "evidence/launch-$kind.txt"
        } finally {
            if (!$app.HasExited) { Stop-Process -Id $app.Id -Force }
        }
        $p = if ($kind -eq 'msi') {
            Start-Process msiexec -Wait -PassThru -ArgumentList "/x `"$installer`" /qn /norestart"
        } else {
            Start-Process "$folder/uninstall.exe" -Wait -PassThru -ArgumentList '/S'
        }
        if ($p.ExitCode -ne 0) { throw "$kind uninstall exited $($p.ExitCode)" }
        for ($i = 0; $i -lt 20 -and (Test-Path $exe.FullName); $i++) { Start-Sleep 1 }
        if (Test-Path $exe.FullName) { throw "$kind uninstall left its executable behind" }
    }
    return
}

function Run-Control($filter, $label) {
    $log = "evidence/$label.txt"
    & $env:PAPERCUT_TEST_EXE $filter --ignored --nocapture --test-threads=1 2>&1 | Tee-Object $log
    if ($LASTEXITCODE -ne 0 -or !(Select-String -Path $log -Pattern 'test result: ok. 1 passed;')) {
        throw "$label failed or did not run exactly one test"
    }
}
$failed = @()
foreach ($mode in @('cpu','accelerated','cancel','formatting','interruption')) {
    try {
        $env:QUALIFICATION_DEVICE = $mode
        if ($mode -eq 'interruption') { Run-Control foreground_interruption_resumes_into_one_saved_reader interruption; continue }
        if ($mode -eq 'cancel') { Run-Control interrupts_a_passage_during_generation cancel; continue }
        if ($mode -eq 'formatting') { Run-Control preview_imported_html_and_epub_with_local_model formatting; continue }
        Run-Control windows_qualify_saved_reader $mode
        $log = "evidence/$mode.txt"
        $gpu = Select-String -Path $log -Pattern 'QUALIFICATION device=.* GPU\)'
        $layers = Select-String -Path $log -Pattern 'offloaded [1-9][0-9]*/[0-9]+ layers to GPU'
        if ($gpu -and !$layers) { throw 'Device label lacks backend proof of offload' }
        if (!$gpu -and $layers) { throw 'CPU result disagrees with offload evidence' }
    } catch {
        $failed += "$mode $_"
    }
}
if ($failed) { throw ($failed -join "`n") }
