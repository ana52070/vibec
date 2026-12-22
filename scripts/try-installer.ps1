# 装上、打开、卸掉，确认安装包真的能用。会动本机已装的 Vibec，所以只在 CI 里跑。
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw '只在 CI 里跑' }
function Check($ok, $what) { if (-not $ok) { throw "不对：$what" }; Write-Host "通过  $what" }

$p = Start-Process $Setup '/S' -Wait -PassThru
Check ($p.ExitCode -eq 0) "静默安装，退出码 $($p.ExitCode)"
$dir = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Vibec').InstallLocation.Trim('"')
Get-ChildItem $dir | ForEach-Object { Write-Host "      $($_.Name)  $($_.Length)" }
foreach ($f in 'vibec.exe', 'vbc.exe', 'THIRD-PARTY.txt') { Check (Test-Path "$dir\$f") "装了 $f" }
$v = & "$dir\vbc.exe" --version
Check ($v -eq "vbc $((Get-Item "$dir\vibec.exe").VersionInfo.ProductVersion)") "vbc 版本：$v"

$env:VIBEC_DATA_DIR = Join-Path $env:RUNNER_TEMP 'vibec-data'
$app = Start-Process "$dir\vibec.exe" -PassThru
Start-Sleep 15
$app.Refresh()
Check (-not $app.HasExited) '打开 15 秒后还在运行'
Check ($app.MainWindowHandle -ne 0) '有窗口'
# 一切正常时可能一个日志都没有；不拼成文字的话，空结果的 -notmatch 会算成“有报错”
$log = @(Get-ChildItem $env:VIBEC_DATA_DIR -Recurse -Filter *.log -ErrorAction SilentlyContinue | Get-Content -Raw) -join "`n"
Check ($log -notmatch 'PANIC|FATAL|UI_ERROR|\[error\]') "日志里没有报错 $log"
$app.CloseMainWindow() | Out-Null
Check ($app.WaitForExit(15000)) '能正常关掉'

$p = Start-Process "$dir\uninstall.exe" '/S' -Wait -PassThru
for ($i = 0; $i -lt 30 -and (Test-Path "$dir\vibec.exe"); $i++) { Start-Sleep 1 }
Check (-not (Test-Path "$dir\vibec.exe")) '卸载干净'
