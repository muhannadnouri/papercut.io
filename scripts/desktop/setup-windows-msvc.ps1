# Export the x64 compiler environment for native Ninja builds in later Actions steps.
$vs = & "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
$vars = Join-Path $vs 'VC/Auxiliary/Build/vcvars64.bat'
$lines = & cmd.exe /s /c "call `"$vars`" >nul && set"
foreach ($line in $lines) {
  if ($line -match '^(INCLUDE|LIB|LIBPATH|VCToolsInstallDir|WindowsSdkDir|WindowsSDKVersion|VCINSTALLDIR|VSCMD_ARG_TGT_ARCH)=(.*)$') { "$($Matches[1])=$($Matches[2])" >> $env:GITHUB_ENV }
  if ($line -match '^Path=(.*)$') {
    ($Matches[1] -split ';') | Where-Object { $_ -and $_ -notin ($env:Path -split ';') } | ForEach-Object { $_ >> $env:GITHUB_PATH }
  }
}
'CMAKE_GENERATOR=Ninja' >> $env:GITHUB_ENV
ninja --version
