param(
    [ValidateSet('msi','nsis')] [string] $kind,
    [ValidateSet('cuda','vulkan')] [string] $backend
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force evidence | Out-Null
$ext = if ($kind -eq 'msi') {'msi'} else {'exe'}
$installers = @(Get-ChildItem bundles -Recurse -File -Filter "*.$ext" -ErrorAction Stop)
if ($installers.Count -ne 1) { throw "Expected one $kind installer, found $($installers.Count)" }
$installer = $installers[0].FullName
$folder = "D:\pc-$kind"
if ($kind -eq 'msi') {
    $p = Start-Process msiexec -Wait -PassThru -ArgumentList "/i `"$installer`" /qn /norestart INSTALLDIR=$folder /l*v evidence\install-msi.log"
} else {
    $p = Start-Process $installer -Wait -PassThru -ArgumentList "/S /D=$folder"
}
if ($p.ExitCode -ne 0) { throw "Installing $kind failed with $($p.ExitCode)" }
$exe = Get-ChildItem $folder -Filter '*.exe' | Where-Object { $_.Name -in @('app.exe','Papercut.exe') } | Select-Object -First 1
if (!$exe) { throw "Installer did not create the executable in $folder" }
$required = if ($backend -eq 'cuda') {
    'cudart64_12.dll','cublas64_12.dll','cublasLt64_12.dll'
} else {
    'vulkan-1.dll','licensing-vulkan/VulkanRT-License.txt'
}
foreach ($dll in $required) {
    if (!(Test-Path (Join-Path $folder $dll))) { throw "Installer omitted $dll" }
}
Add-Type -Name Errors -Namespace Win32 -MemberDefinition '[System.Runtime.InteropServices.DllImport("kernel32.dll")] public static extern uint SetErrorMode(uint mode);'
[void][Win32.Errors]::SetErrorMode(3)
$port = 9229
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$port"
$app = Start-Process $exe.FullName -WorkingDirectory $folder -PassThru -RedirectStandardError "evidence/stderr.txt" -RedirectStandardOutput "evidence/stdout.txt"
$seen = $false
try {
    $deadline = (Get-Date).AddSeconds(60)
    do {
        Start-Sleep 1
        $app.Refresh()
        try {
            $pages = Invoke-RestMethod -TimeoutSec 2 "http://127.0.0.1:$port/json/list"
            $page = $pages | Where-Object { $_.type -eq 'page' -and $_.url -match 'tauri.localhost|tauri://localhost' } | Select-Object -First 1
            if ($page) { $page | ConvertTo-Json | Out-File evidence/webview.json; $seen = $true }
        } catch {}
    } until ($app.HasExited -or $seen -or $app.MainWindowTitle -eq 'Papercut' -or (Get-Date) -gt $deadline)
    $app | Select-Object Id,Name,HasExited,ExitCode,MainWindowTitle,MainWindowHandle,Responding | Format-List | Tee-Object evidence/process.txt
    if ($app.HasExited -or (!$seen -and $app.MainWindowTitle -ne 'Papercut')) {
        Get-WinEvent -FilterHashtable @{LogName='Application';StartTime=(Get-Date).AddMinutes(-3)} -ErrorAction SilentlyContinue | Select-Object -First 25 TimeCreated,ProviderName,Message | Out-File evidence/events.txt
        throw "$kind did not open its main window or WebView2 page"
    }
    if ($backend -eq 'vulkan') {
        # Verify the installed process uses the packaged loader rather than a runner-provided copy.
        $loader = Get-Process -Id $app.Id -Module | Where-Object ModuleName -eq 'vulkan-1.dll' | Select-Object -First 1
        if (!$loader -or $loader.FileName -ne (Join-Path $folder 'vulkan-1.dll')) {
            throw 'Papercut did not load its app-local Vulkan runtime'
        }
    }
    "$kind opened $($app.MainWindowTitle) webview=$seen" | Tee-Object "evidence/launch-$kind.txt"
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
