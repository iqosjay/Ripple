[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('server', 'client', 'remote')]
    [string] $Mode
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

function Find-RippleExecutable([string] $Name) {
    foreach ($folder in @($root, (Join-Path $root 'target\release'))) {
        $candidate = Join-Path $folder $Name
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return $candidate
        }
    }
    throw "Missing $Name. Use the Windows demo bundle or build the release workspace first."
}

function Get-RippleAddress {
    # Prefer a private LAN interface to make the same address reachable from Android.
    if ($env:RIPPLE_IP) {
        $parsed = [Net.IPAddress]::Parse($env:RIPPLE_IP)
        if ($parsed.AddressFamily -ne [Net.Sockets.AddressFamily]::InterNetwork -or
            $parsed.ToString() -ne $env:RIPPLE_IP -or $parsed.GetAddressBytes()[0] -notin (1..223)) {
            throw 'RIPPLE_IP must be a unicast IPv4 address.'
        }
        return $parsed.ToString()
    }
    $addresses = [Net.NetworkInformation.NetworkInterface]::GetAllNetworkInterfaces() |
        Where-Object { $_.OperationalStatus -eq 'Up' -and $_.NetworkInterfaceType -in @('Ethernet','Wireless80211') } |
        ForEach-Object {
            $props = $_.GetIPProperties()
            foreach ($entry in $props.UnicastAddresses) {
                $ip = $entry.Address.ToString()
                if ($ip -match '^(192\.168\.|10\.|172\.(1[6-9]|2[0-9]|3[01])\.)') {
                    [pscustomobject]@{ IP = $ip; Routed = [bool]$props.GatewayAddresses.Count }
                }
            }
        }
    $lan = $addresses | Sort-Object -Property Routed -Descending | Select-Object -First 1
    if ($lan) {
        return $lan.IP
    }
    return '127.0.0.1'
}

function Find-RippleOpenSSL {
    $git = Get-Command git.exe -ErrorAction SilentlyContinue
    if ($git) {
        $gitRoot = Split-Path -Parent (Split-Path -Parent $git.Source)
        foreach ($subpath in @('mingw64\bin\openssl.exe', 'usr\bin\openssl.exe')) {
            $file = Join-Path $gitRoot $subpath
            if (Test-Path -LiteralPath $file -PathType Leaf) {
                return $file
            }
        }
    }
    $command = Get-Command openssl.exe -ErrorAction SilentlyContinue
    if ($command) {
        return $command.Source
    }
    throw 'OpenSSL 3 or Git for Windows is required for initial certificate creation.'
}

function Invoke-RippleOpenSSL([string[]] $OpenSSLArgs) {
    & $openssl @OpenSSLArgs
    if ($LASTEXITCODE -ne 0) {
        throw 'Could not prepare the local demo certificates.'
    }
}

function Initialize-RippleIdentity([string] $Directory, [string] $Address) {
    $openssl = Find-RippleOpenSSL
    $ca = Join-Path $Directory 'ca.pem'
    $caKey = Join-Path $Directory 'ca.key'
    $certificate = Join-Path $Directory 'server.pem'
    $key = Join-Path $Directory 'server.key'
    $csr = Join-Path $Directory 'server.csr'
    $extensions = Join-Path $Directory 'server.ext'
    [void][IO.Directory]::CreateDirectory($Directory)
    # Keep the CA stable across restarts and network changes. Never reuse the public APK key.
    if (!(Test-Path -LiteralPath $ca) -and !(Test-Path -LiteralPath $caKey)) {
        Invoke-RippleOpenSSL @('req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1',
            '-noenc', '-sha256', '-days', '1825', '-subj', '/CN=Ripple Local Demo CA',
            '-addext', 'basicConstraints=critical,CA:true,pathlen:0', '-addext', 'keyUsage=critical,keyCertSign,cRLSign',
            '-keyout', $caKey, '-out', $ca)
    }
    if (!(Test-Path -LiteralPath $ca) -or !(Test-Path -LiteralPath $caKey)) {
        throw 'Incomplete local TLS identity. Restore both CA files before restarting.'
    }
    $renew = !(Test-Path -LiteralPath $certificate) -or !(Test-Path -LiteralPath $key)
    if (!$renew) {
        & $openssl x509 -in $certificate -noout -checkend 86400 | Out-Null
        $renew = $LASTEXITCODE -ne 0
        if (!$renew) {
            # A network change is expected. Let verification failures trigger reissuance.
            $previousPreference = $ErrorActionPreference
            try {
                $ErrorActionPreference = 'Continue'
                & $openssl verify -CAfile $ca -verify_ip $Address $certificate 2>$null | Out-Null
                $renew = $LASTEXITCODE -ne 0
            } finally {
                $ErrorActionPreference = $previousPreference
            }
        }
    }
    if ($renew) {
        Invoke-RippleOpenSSL @('req', '-new', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1',
            '-noenc', '-subj', '/CN=Ripple Demo Server', '-keyout', $key, '-out', $csr)
        $san = "IP:$Address"
        if ($Address -ne '127.0.0.1') {
            $san += ',IP:127.0.0.1'
        }
        [IO.File]::WriteAllLines($extensions, [string[]]@('basicConstraints=critical,CA:false',
            'keyUsage=critical,digitalSignature', 'extendedKeyUsage=serverAuth', "subjectAltName=$san"),
            [Text.UTF8Encoding]::new($false))
        Invoke-RippleOpenSSL @('x509', '-req', '-in', $csr, '-CA', $ca, '-CAkey', $caKey, '-CAcreateserial',
            '-days', '365', '-sha256', '-extfile', $extensions, '-out', $certificate)
    }
    Invoke-RippleOpenSSL @('verify', '-CAfile', $ca, '-purpose', 'sslserver', '-verify_ip', $Address, $certificate)
    Invoke-RippleOpenSSL @('x509', '-in', $ca, '-noout', '-sha256', '-fingerprint')
}

try {
    if ($Mode -eq 'remote') {
        # Keep the deployed endpoint and its public CA independent of local overrides.
        $endpoint = '139.155.144.91:7443'
        $ca = Join-Path $root 'Client_Android\app\src\main\res\raw\demo_ca.crt'
        if (!(Test-Path -LiteralPath $ca -PathType Leaf)) {
            $ca = Join-Path $PSScriptRoot 'demo_ca.crt'
        }
    } else {
        $port = if ($env:RIPPLE_PORT) { [int]$env:RIPPLE_PORT } else { 7443 }
        if ($port -lt 1 -or $port -gt 65535) {
            throw 'RIPPLE_PORT must be between 1 and 65535.'
        }
        $tls = Join-Path $root '.local\demo-tls'
        if ($env:RIPPLE_DEMO_ALLOW_PIPE -eq '1') {
            $tls = Join-Path $root '.local\smoke-tls'
        }
        $ca = Join-Path $tls 'ca.pem'
        $address = Get-RippleAddress
        $endpoint = '{0}:{1}' -f $address, $port
    }
    if ($Mode -eq 'server') {
        $binary = Find-RippleExecutable 'ripple-server.exe'
        Initialize-RippleIdentity $tls $address
        Write-Host "Ripple demo server: $endpoint"
        Write-Host "Public certificate for Android: $ca"
        Write-Host 'Launch the client in another window. Accounts: Alice (1001), Bob (1002).'
        Write-Host 'Keep this console open for sign-in codes. Do not share any .key file.'
        $storage = @()
        if ($env:RIPPLE_STORAGE -eq 'mysql') {
            if (!$env:RIPPLE_MYSQL_URL) {
                throw 'Set RIPPLE_MYSQL_URL in the server environment before starting MySQL mode.'
            }
            $media = if ($env:RIPPLE_MEDIA_DIR) { $env:RIPPLE_MEDIA_DIR } else { Join-Path $root '.local\mysql-media' }
            $storage = @('--mysql', '--media-dir', $media)
        } elseif ($env:RIPPLE_STORAGE -and $env:RIPPLE_STORAGE -ne 'memory') {
            throw 'RIPPLE_STORAGE must be memory or mysql.'
        }
        & $binary --bind $endpoint --cert (Join-Path $tls 'server.pem') --key (Join-Path $tls 'server.key') --demo @storage
    } else {
        $binary = Find-RippleExecutable 'ripple-cli.exe'
        if ($Mode -eq 'client' -and $env:RIPPLE_CA) {
            $ca = $env:RIPPLE_CA
        }
        if (!(Test-Path -LiteralPath $ca -PathType Leaf)) {
            if ($Mode -eq 'remote') {
                throw 'Missing demo_ca.crt. Restore the public CA for the hosted Ripple server.'
            }
            throw 'Start launch_server.cmd first to generate the local demo CA.'
        }
        $label = if ($Mode -eq 'remote') { 'Tencent Cloud' } else { 'Local' }
        Write-Host "Ripple ($label)"
        $user = $env:RIPPLE_DEMO_USER
        if ($user -eq 'probe') {
            & $binary probe --server $endpoint --ca $ca
            exit $LASTEXITCODE
        }
        if (!$user) {
            $user = if ($Mode -eq 'remote') {
                Read-Host 'Choose 1 for Alice, 2 for Bob or 3 for your email account'
            } else {
                Read-Host 'Choose 1 for Alice or 2 for Bob'
            }
        }
        if ($Mode -eq 'remote' -and $user.Trim() -in @('3', 'email')) {
            $mailCA = Join-Path $root 'Client_Android\app\src\main\res\raw\email_ca.crt'
            if (!(Test-Path -LiteralPath $mailCA -PathType Leaf)) {
                $mailCA = Join-Path $PSScriptRoot 'email_ca.crt'
            }
            & $binary login --server '139.155.144.91:7444' --ca $mailCA
            exit $LASTEXITCODE
        }
        switch ($user.Trim()) {
            { $_ -in @('1', 'Alice') } { $user = 'Alice'; break }
            { $_ -in @('2', 'Bob') }   { $user = 'Bob'; break }
            default { throw 'Expected Alice or Bob.' }
        }
        if ($Mode -eq 'remote') {
            Write-Host "Signing in as $user. Enter the fixed demo code within 75 seconds. No email will be sent."
        } else {
            Write-Host "Signing in as $user. Read the verification code in the local server window."
        }
        & $binary demo --server $endpoint --ca $ca --user $user
    }
    exit $LASTEXITCODE
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    exit 1
}
