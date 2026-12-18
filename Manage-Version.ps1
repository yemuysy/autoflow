$ErrorActionPreference='Stop'
$repo='yemuysy/autoflow'
$app='AutoFlow'
$dir=(Get-Location).Path
$exe=Join-Path $dir ($app+'.exe')
function Localized-Text($cn,$en){if ($env:SUITE_LANG -eq 'zh'){$cn}else{$en}}
function Assert-Plain($p){
 if((Get-Item -LiteralPath $p -Force).Attributes -band [IO.FileAttributes]::ReparsePoint){throw (Localized-Text '拒绝链接路径' 'Linked paths are not supported')}
}
function Assert-Closed {
 if(Get-Process -Name $app -ErrorAction SilentlyContinue){throw (Localized-Text '程序仍在运行，请退出后重试。' 'The app is still running. Close it and try again.')}
}
function Install-Verified($source,$digest){
 Assert-Closed
 Assert-Plain $dir;Assert-Plain $exe;Assert-Plain $source
 if($digest -notmatch '^[a-f0-9]{64}$' -or (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash -ne $digest){throw (Localized-Text '文件校验失败。' 'Checksum mismatch.')}
 $backup=Join-Path $dir 'Versions'
 [IO.Directory]::CreateDirectory($backup)|Out-Null
 Assert-Plain $backup
 $oldHash=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
 $prev=Join-Path $backup ((Get-Date -Format 'yyyyMMddHHmmssfffffff')+'-'+$oldHash+'.exe')
 $candidate=Join-Path $dir ([guid]::NewGuid().ToString()+'.pending')
 try{
   [IO.File]::Copy($source,$candidate,$false)
   if((Get-FileHash -LiteralPath $candidate -Algorithm SHA256).Hash -ne $digest){throw 'SHA256'}
   Assert-Closed
   [IO.File]::Replace($candidate,$exe,$prev)
   if((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -ne $digest){
     [IO.File]::Replace($prev,$exe,$candidate);throw 'SHA256'
   }
 }finally{if(Test-Path -LiteralPath $candidate){Remove-Item -LiteralPath $candidate}}
}
function Start-ManageVersion {
 $undo=$env:SUITE_MODE -eq 'rollback'
 if($undo){
   $backup=Join-Path $dir 'Versions'
   if(!(Test-Path -LiteralPath $backup)){throw (Localized-Text '没有可回退版本。' 'No previous version.')}
   Assert-Plain $backup
   $prev=Get-ChildItem -LiteralPath $backup -Filter '*.exe' -File|Where-Object {$_.Name -match '^\d{21}-[0-9A-F]{64}\.exe$'}|Sort-Object Name -Descending|Select-Object -First 1
   if(!$prev){throw (Localized-Text '没有可回退版本。' 'No previous version.')}
   $src=$prev.FullName
   $sha=$prev.BaseName.Split('-')[1]
   Write-Host (Localized-Text '回退至' 'Restore') $src
 }else{
   $version=$env:SUITE_VERSION
   if($version -notmatch '^\d+\.\d+\.\d+$'){throw 'Version / 版本'}
   [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12
   $release=Invoke-RestMethod -Uri ('https://api.github.com/repos/'+$repo+'/releases/latest') -TimeoutSec 25
   $file=$app+'-v'+$version+'-windows-x64.zip'
   $asset=$release.assets|Where-Object name -eq $file
   $url='https://github.com/'+$repo+'/releases/download/v'+$version+'/'+$file
   if($release.tag_name -ne ('v'+$version) -or $asset.browser_download_url -ne $url -or $asset.digest -notmatch '^sha256:[0-9a-f]{64}$'){throw (Localized-Text '发布信息有变，请重新检查。' 'Release metadata changed. Check again.')}
   $zip=Join-Path $tmp $file
   Write-Host $url
   $ProgressPreference='SilentlyContinue'
   Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip -TimeoutSec 300
   if(('sha256:'+(Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash) -ne $asset.digest){throw 'SHA256'}
   Add-Type -AssemblyName System.IO.Compression.FileSystem
   $arc=[IO.Compression.ZipFile]::OpenRead($zip)
   $src=Join-Path $tmp ($app+'.exe')
   try{
    $entry=$arc.GetEntry($app+'/'+$app+'.exe')
    if(!$entry -or $entry.Length -gt 250MB){throw 'ZIP'}
    [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,$src)
   }finally{$arc.Dispose()}
   $sha=(Get-FileHash -LiteralPath $src -Algorithm SHA256).Hash
 }
 Write-Host $exe
 if((Read-Host (Localized-Text '请完成任务并退出应用，仅替换主程序。输入 YES 确认' 'Finish all tasks and close this app. Type YES to replace only the executable')) -cne 'YES'){return}
 Install-Verified $src $sha
 Write-Host (Localized-Text '完成，请重新打开应用并核对。如启动异常，可从 Versions 目录恢复上版。' 'Done. Reopen the app and verify. If startup fails, restore the previous executable from Versions.')
}
if($MyInvocation.InvocationName -ne '.'){
 $tmp=Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
 try{
  [IO.Directory]::CreateDirectory($tmp)|Out-Null
  Start-ManageVersion
 }catch{Write-Host (Localized-Text '未完成' 'Not completed') $_.Exception.Message}
 finally{
  Get-ChildItem -LiteralPath $tmp -File -ErrorAction SilentlyContinue|ForEach-Object {Remove-Item -LiteralPath $_.FullName}
  if(Test-Path -LiteralPath $tmp){[IO.Directory]::Delete($tmp)}
  Read-Host (Localized-Text '回车关闭' 'Press Enter to close')
 }
}
