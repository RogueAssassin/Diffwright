# Authenticode-signs one file with a certificate from the Windows certificate store.
#   DW_SIGN_THUMBPRINT  thumbprint of a code-signing certificate (required)
#   DW_TIMESTAMP_URL    RFC 3161 / Authenticode timestamp server (optional)
param([Parameter(Mandatory = $true)][string]$Path)
$ErrorActionPreference = 'Stop'

$thumb = $env:DW_SIGN_THUMBPRINT
$cert = Get-ChildItem Cert:\CurrentUser\My, Cert:\LocalMachine\My -CodeSigningCert |
    Where-Object { $_.Thumbprint -eq $thumb -and $_.HasPrivateKey } | Select-Object -First 1
if (-not $cert) { throw "No code-signing certificate with a private key and thumbprint $thumb." }

$server = if ($env:DW_TIMESTAMP_URL) { $env:DW_TIMESTAMP_URL } else { 'http://timestamp.digicert.com' }
$result = Set-AuthenticodeSignature -FilePath $Path -Certificate $cert -HashAlgorithm SHA256 -TimestampServer $server

# A self-signed certificate reports "not trusted" on machines that don't have it installed,
# so check that the signature and timestamp were applied rather than that this PC trusts them.
if (-not $result.SignerCertificate -or $result.Status -in 'NotSigned', 'HashMismatch') {
    throw "Signing failed for ${Path}: $($result.StatusMessage)"
}
if (-not $result.TimeStamperCertificate) { throw "No timestamp on $Path (server $server)." }
Write-Host "Signed $Path ($($result.Status))"
