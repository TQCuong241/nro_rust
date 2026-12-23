param([string]$ConfigPath = $env:NRO_CONFIG_PATH)

$ErrorActionPreference = 'Stop'
try {
    $explicitPath = -not [string]::IsNullOrWhiteSpace($ConfigPath)
    if (-not $explicitPath) {
        $ConfigPath = Join-Path $PSScriptRoot 'config.json'
    }
    if (-not (Test-Path -LiteralPath $ConfigPath -PathType Leaf)) {
        if ($explicitPath) { throw "Config file does not exist: $ConfigPath" }
        return
    }
    $config = Get-Content -LiteralPath $ConfigPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $values = [ordered]@{}
    if ($null -ne $config.ip) {
        $gameHost = $config.ip
        if ($gameHost -isnot [string] -or $gameHost.Length -gt 253 -or
            $gameHost -notmatch '^[a-zA-Z0-9](?:[a-zA-Z0-9.-]*[a-zA-Z0-9])?$') {
            throw 'ip must contain an IPv4 address or DNS hostname, without protocol or port.'
        }
        foreach ($label in $gameHost.Split('.')) {
            if ($label.Length -lt 1 -or $label.Length -gt 63 -or
                $label -notmatch '^[a-zA-Z0-9](?:[a-zA-Z0-9-]*[a-zA-Z0-9])?$') {
                throw 'ip contains an invalid hostname label.'
            }
        }
        $values.NRO_ADVERTISED_HOST = $gameHost
    }
    if ($null -ne $config.bind_ip) {
        $bindAddress = [System.Net.IPAddress]::Parse([string]$config.bind_ip)
        if ($bindAddress.AddressFamily -ne [System.Net.Sockets.AddressFamily]::InterNetwork) {
            throw 'bind_ip must be an IPv4 address.'
        }
        $values.NRO_BIND_HOST = $bindAddress.ToString()
    }
    if ($null -ne $config.game_port) {
        if (($config.game_port -isnot [int] -and $config.game_port -isnot [long]) -or
            $config.game_port -lt 1 -or $config.game_port -gt 65535) {
            throw 'game_port must be an integer between 1 and 65535.'
        }
        $values.NRO_BIND_PORT = [string]$config.game_port
    }
    if ($null -ne $config.account_web_bind) {
        $endpoint = [regex]::Match([string]$config.account_web_bind, '^(\[[0-9a-fA-F:.]+\]|[0-9.]+):([0-9]+)$')
        if (-not $endpoint.Success) { throw 'account_web_bind must contain an IP address and port.' }
        $null = [System.Net.IPAddress]::Parse($endpoint.Groups[1].Value.Trim('[', ']'))
        $webPort = [int]$endpoint.Groups[2].Value
        if ($webPort -lt 1 -or $webPort -gt 65535) { throw 'account_web_bind port must be between 1 and 65535.' }
        $values.NRO_ACCOUNT_WEB_BIND_ADDR = [string]$config.account_web_bind
    }
    foreach ($entry in $values.GetEnumerator()) {
        Write-Output ($entry.Key + '=' + $entry.Value)
    }
} catch {
    Write-Output 'NRO_CONFIG_ERROR=1'
    [Console]::Error.WriteLine('Invalid config.json: ' + $_.Exception.Message)
    exit 1
}
