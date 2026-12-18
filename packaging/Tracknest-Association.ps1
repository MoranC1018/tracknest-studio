# Tracknest Studio | Optional Windows registration for the current user.
# Usage from a permanent, extracted folder with Tracknest.exe.
#   .\Tracknest-Association.ps1 -Register
#   .\Tracknest-Association.ps1 -Unregister
# Without an argument this displays registration state only.
[CmdletBinding(DefaultParameterSetName='Inspect', SupportsShouldProcess)]
param(
  [Parameter(ParameterSetName='Register', Mandatory)][switch] $Register,
  [Parameter(ParameterSetName='Unregister', Mandatory)][switch] $Unregister
)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'Tracknest.exe'
$verb = '"' + $exe + '" "%1"'
$id = 'Tracknest.Project'
$classes = 'Software\Classes'
$cap = 'Software\Tracknest\Capabilities'
$user = [Microsoft.Win32.Registry]::CurrentUser
$values = @(
  @("$classes\$id", '', 'Tracknest Project'),
  @("$classes\$id\DefaultIcon", '', ('"' + $exe + '",0')),
  @("$classes\$id\shell\open\command", '', $verb),
  @("$classes\Applications\Tracknest.exe", 'FriendlyAppName', 'Tracknest'),
  @("$classes\Applications\Tracknest.exe\shell\open\command", '', $verb),
  @("$classes\Applications\Tracknest.exe\SupportedTypes", '.nest', ''),
  @("$classes\.nest\OpenWithProgids", $id, ''),
  @($cap, 'ApplicationName', 'Tracknest'),
  @($cap, 'ApplicationDescription', 'Edit local multitrack music projects'),
  @($cap, 'ApplicationIcon', ('"' + $exe + '",0')),
  @("$cap\FileAssociations", '.nest', $id),
  @('Software\RegisteredApplications', 'Tracknest', $cap)
)
function Read-TracknestRegistrationValue([string]$KeyName, [string]$Name) {
  $key = $user.OpenSubKey($KeyName)
  if ($null -eq $key) { return $null }
  try { return $key.GetValue($Name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) }
  finally { $key.Dispose() }
}
$existing = Read-TracknestRegistrationValue "$classes\$id\shell\open\command" ''
$choice = Read-TracknestRegistrationValue 'Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.nest\UserChoice' 'ProgId'
if ($Register) {
  if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Extract Tracknest.exe next to this script before registering.' }
  foreach ($item in $values) {
    $before = Read-TracknestRegistrationValue $item[0] $item[1]
    if ($null -ne $before -and $before -cne $item[2]) {
      throw "Conflicting registration at $($item[0]). No change made. Unregister the previous copy first."
    }
  }
  if ($PSCmdlet.ShouldProcess("Tracknest at $exe", 'Offer as an Open With choice for .nest for this Windows account')) {
    foreach ($item in $values) {
      $key = $user.CreateSubKey($item[0], $true)
      try { $key.SetValue($item[1], $item[2], [Microsoft.Win32.RegistryValueKind]::String) }
      finally { $key.Dispose() }
    }
    Write-Output 'Registered. To select the default, open Settings > Apps > Default apps and search for .nest.'
  }
}
if ($Unregister) {
  if ($existing -cne $verb) { throw 'The registered command belongs to a different copy or is missing. No change made.' }
  if ($PSCmdlet.ShouldProcess("Tracknest at $exe", 'Remove the matching per-user registration')) {
    foreach ($item in $values) {
      $key = $user.OpenSubKey($item[0], $true)
      if ($null -ne $key) {
        try {
          if ($key.GetValue($item[1], $null) -ceq $item[2]) { $key.DeleteValue($item[1], $false) }
        } finally { $key.Dispose() }
      }
    }
    # Remove only empty, product-owned keys. Never delete the shared extension or its defaults.
    foreach ($base in @("$classes\$id", "$classes\Applications\Tracknest.exe", $cap)) {
      foreach ($suffix in @('\shell\open\command','\shell\open','\shell','\DefaultIcon','\SupportedTypes','\FileAssociations','')) {
        $path = $base + $suffix
        $key = $user.OpenSubKey($path)
        if ($null -eq $key) { continue }
        try { $empty = ($key.ValueCount -eq 0 -and $key.SubKeyCount -eq 0) }
        finally { $key.Dispose() }
        if ($empty) { $user.DeleteSubKey($path, $false) }
      }
    }
    Write-Output 'Removed the matching Tracknest registration. Windows controls your default selection.'
  }
}
[pscustomobject]@{
  Application = $exe
  Handler = Read-TracknestRegistrationValue "$classes\$id\shell\open\command" ''
  Registered = ((Read-TracknestRegistrationValue "$classes\$id\shell\open\command" '') -ceq $verb)
  DefaultChoice = $choice
}
