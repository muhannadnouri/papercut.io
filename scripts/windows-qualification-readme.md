# Windows CUDA translation probe

This test executable exercises the same native translation commands as Papercut. It runs a Spanish HTML save and reopen, checks French EPUB and Spanish HTML emphasis, cancels a running generation and resumes an interrupted document into one saved reader. Its CUDA kernels target compute capability 8.6. Keeping the CUDA SDK available on this test PC is required for this probe. A future standalone installer needs its own redistributable DLLs and a separate clean-PC test.

Install a compatible Windows NVIDIA driver and NVIDIA CUDA Toolkit 12.8 Update 1, including cuBLAS. Extract this entire ZIP. In Windows PowerShell open its folder and run the following, substituting the full path of your installed desktop Hy-MT3 7B Q4_K_M model.

```powershell
$env:PAPERCUT_HY_MT3_MODEL = "C:\path\to\Hy-MT3-7B-Q4_K_M.gguf"
if ((Get-FileHash $env:PAPERCUT_HY_MT3_MODEL).Hash -ne "e08a5098918c6615e1a84fbe714637237bfdc832e17761bdde4bb65878eb17c9") { throw "Unexpected model" }
$env:Path = "C:\Program Files\NVIDIA GPU Computing Toolkit\CUDA\v12.8\bin;$env:Path"
$env:PAPERCUT_TEST_EPUB = (Resolve-Path .\paragraph-preview-fr.epub).Path
$env:PAPERCUT_TEST_EXE = (Resolve-Path .\windows-translation-probe.exe).Path
$env:PAPERCUT_TRANSLATION_DEVICE_LOG = "1"
New-Item evidence -ItemType Directory -Force
nvidia-smi | Out-File evidence/driver.txt
powershell -ExecutionPolicy Bypass -File .\windows-qualification.ps1 -Phase translation
Select-String -Path evidence/accelerated.txt -Pattern 'QUALIFICATION device=','offloaded .* layers to GPU','Reopened paragraph'
```

Keep the model on the same NTFS volume as the Windows temporary folder so the probe can link it without making a second 4 GB copy. Compare the CPU and accelerated logs for the device, elapsed seconds and saved passage. Look for the physical NVIDIA device and a nonzero count of layers offloaded to GPU. The tests also verify the mandatory facts and bold span in the reopened passage. Send the evidence folder back for review.
