$ErrorActionPreference = 'Stop'

# The SDK supplies build tools. Only the separately verified x64 loader is packaged.
$sdkVersion = '1.4.363.1'
$runtimeVersion = '1.4.363.0'
$scratch = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }
$sdk = if ($env:GITHUB_ENV) { $null } else { $env:VULKAN_SDK }
if (!$sdk -or !(Test-Path "$sdk/Bin/glslc.exe") -or !(Test-Path "$sdk/Lib/vulkan-1.lib")) {
    $installer = Join-Path $scratch "vulkan-sdk-$sdkVersion.exe"
    $sdk = Join-Path $scratch "Papercut-VulkanSDK-$sdkVersion"
    Invoke-WebRequest "https://sdk.lunarg.com/sdk/download/$sdkVersion/windows/vulkan_sdk.exe" -OutFile $installer
    if ((Get-FileHash $installer).Hash -ne 'c02932bd9a968b22d404536108adaacac908c081cd6b0113f5bfefc523dd0a6a') {
        throw 'Unexpected Vulkan SDK checksum'
    }
    $install = Start-Process $installer -ArgumentList "--root `"$sdk`" --accept-licenses --default-answer --confirm-command install copy_only=1" -Wait -PassThru
    if ($install.ExitCode -ne 0 -or !(Test-Path "$sdk/Bin/glslc.exe") -or !(Test-Path "$sdk/Lib/vulkan-1.lib")) {
        throw 'Vulkan SDK setup failed'
    }
}

$root = Resolve-Path (Join-Path $PSScriptRoot '../..')
$stage = Join-Path $root 'src-tauri/target/windows-vulkan-runtime'
$archive = Join-Path $scratch "vulkan-runtime-$runtimeVersion.zip"
$extract = Join-Path $scratch "papercut-vulkan-runtime-$runtimeVersion"
Invoke-WebRequest "https://sdk.lunarg.com/sdk/download/$runtimeVersion/windows/vulkan-runtime-components.zip" -OutFile $archive
if ((Get-FileHash $archive).Hash -ne 'a25a927aa8b9f0371048f1861cf88ac3b9bc9b1fb332c42d897c8ab32695769a') {
    throw 'Unexpected Vulkan runtime checksum'
}
Expand-Archive $archive -DestinationPath $extract -Force
$runtime = Join-Path $extract "VulkanRT-X64-$runtimeVersion-Components"
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Copy-Item "$runtime/x64/vulkan-1.dll","$runtime/VulkanRT-License.txt" -Destination $stage -Force
$env:VULKAN_SDK = $sdk
$env:Path = "$stage;$sdk/Bin;$env:Path"
if ($env:GITHUB_ENV) {
    # Keep native shader builds below the Windows path limit and cache the actual target.
    $target = 'D:/t'
    "VULKAN_SDK=$sdk" >> $env:GITHUB_ENV
    "CARGO_TARGET_DIR=$target" >> $env:GITHUB_ENV
    $workspace = Join-Path $root 'src-tauri'
    "PAPERCUT_DESKTOP_CACHE_TARGET=$([IO.Path]::GetRelativePath($workspace, $target))" >> $env:GITHUB_ENV
    "PAPERCUT_WINDOWS_VULKAN_SDK_VERSION=$sdkVersion" >> $env:GITHUB_ENV
    $stage >> $env:GITHUB_PATH
    "$sdk/Bin" >> $env:GITHUB_PATH
}
