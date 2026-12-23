$ErrorActionPreference = 'Stop'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Right-click allow_nro_wifi.bat and choose Run as administrator.'
}

$settings = @{}
& (Join-Path $PSScriptRoot 'load_config.ps1') | ForEach-Object {
    $key, $value = $_ -split '=', 2
    $settings[$key] = $value
}
if ($settings.ContainsKey('NRO_CONFIG_ERROR')) { throw 'Fix config.json first.' }
$gameHost = $env:NRO_ADVERTISED_HOST
if (-not $gameHost) { $gameHost = $settings.NRO_ADVERTISED_HOST }
$localAddress = Get-NetIPAddress -AddressFamily IPv4 -IPAddress $gameHost |
    Where-Object { $_.InterfaceAlias -eq 'Wi-Fi' } | Select-Object -First 1
if (-not $localAddress) { throw 'config.json ip must match the current local Wi-Fi IPv4 address.' }
$gamePort = $env:NRO_BIND_PORT
if (-not $gamePort) { $gamePort = $settings.NRO_BIND_PORT }
if (-not $gamePort) { $gamePort = 14445 }
$webBind = $env:NRO_ACCOUNT_WEB_BIND_ADDR
if (-not $webBind) { $webBind = $settings.NRO_ACCOUNT_WEB_BIND_ADDR }
if (-not $webBind) { $webBind = '0.0.0.0:80' }
$webPort = [int]($webBind.Split(':')[-1])
$rules = @(
    @{ Name = 'NRO-WiFi-Game'; Port = [int]$gamePort; Executable = 'nro-server.exe' },
    @{ Name = 'NRO-WiFi-Web'; Port = $webPort; Executable = 'account_web.exe' }
)
foreach ($rule in $rules) {
    $parameters = @{
        Name = $rule.Name; DisplayName = $rule.Name; Direction = 'Inbound'
        Action = 'Allow'; Enabled = 'True'; Profile = 'Any'; Protocol = 'TCP'
        InterfaceAlias = $localAddress.InterfaceAlias; LocalPort = $rule.Port
        LocalAddress = $localAddress.IPAddress; RemoteAddress = 'LocalSubnet'
        Program = Join-Path $PSScriptRoot ('target\release\' + $rule.Executable)
        EdgeTraversalPolicy = 'Block'
    }
    if (Get-NetFirewallRule -Name $rule.Name -ErrorAction SilentlyContinue) {
        Set-NetFirewallRule @parameters | Out-Null
    } else {
        New-NetFirewallRule @parameters | Out-Null
    }
}
Write-Host 'Wi-Fi firewall rules are ready. Admin port 8080 stays private.'
Write-Host "Phone website: http://${gameHost}:${webPort}/"
Write-Host "Game address: ${gameHost}:${gamePort}"
