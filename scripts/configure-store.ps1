# Run locally with PowerShell 7 on Windows. Secrets never appear in command line arguments.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('local','ci','load','partner')][string]$Mode,
    [string]$Bucket = 'xdzip-assets'
)
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'This credential helper requires PowerShell 7 on Windows.' }
$root = Join-Path $PSScriptRoot '../build'
$local = Join-Path $root 'store-r2.local.clixml'
$repo = 'xiaodaozhi/xdzip'
if ($Mode -eq 'local') {
    if ($Bucket -cnotmatch '^[a-z0-9][a-z0-9-]{1,61}[a-z0-9]$') { throw 'Invalid bucket' }
    $account = Read-Host 'R2 Account ID'
    $key = Read-Host 'R2 Object Read & Write Access Key ID'
    $secret = Read-Host 'R2 Object Read & Write Secret Access Key' -AsSecureString
    if ($account -cnotmatch '^[0-9a-f]{32}$' -or !$key -or !$secret.Length) { throw 'Invalid R2 credentials' }
    New-Item -ItemType Directory -Force -Path $root | Out-Null
    [pscredential]::new("$account/$Bucket/$key", $secret) | Export-Clixml -LiteralPath $local
    Write-Output 'Saved for the current Windows user.'
}
if ($Mode -in 'local','load','ci') {
    $r2 = Import-Clixml -LiteralPath $local
    $account, $Bucket, $key = $r2.UserName.Split('/')
    if ($Mode -ne 'ci') {
        $env:R2_ACCOUNT_ID = $account
        $env:R2_BUCKET = $Bucket
        $env:R2_ACCESS_KEY_ID = $key
        $env:R2_SECRET_ACCESS_KEY = $r2.GetNetworkCredential().Password
    }
}
if ($Mode -in 'partner','ci') {
    $partner = Import-Clixml -LiteralPath (Join-Path $root 'store-api.local.clixml')
    $tenant, $client = $partner.UserName.Split('/')
    if (!$tenant -or !$client -or !$partner.Password.Length) { throw 'Invalid local Partner Center credential' }
    if ($Mode -eq 'partner') {
        $env:PARTNER_CENTER_TENANT_ID = $tenant
        $env:PARTNER_CENTER_CLIENT_ID = $client
        $env:PARTNER_CENTER_CLIENT_SECRET = $partner.GetNetworkCredential().Password
        return
    }
    $reader = Read-Host 'CI Object Read only Access Key ID'
    $password = Read-Host 'CI Object Read only Secret Access Key' -AsSecureString
    if (!$reader -or $reader -eq $key -or !$password.Length) { throw 'Use a distinct read-only credential' }
    $rules = gh api "repos/$repo/environments/microsoft-store/deployment-branch-policies" | ConvertFrom-Json
    if ($LASTEXITCODE -or $rules.total_count -ne 1 -or $rules.branch_policies[0].type -ne 'branch' -or
        $rules.branch_policies[0].name -cne 'main') { throw 'Expected a main-only microsoft-store environment' }
    $envInfo = gh api "repos/$repo/environments/microsoft-store" | ConvertFrom-Json
    if ($LASTEXITCODE -or !$envInfo.deployment_branch_policy.custom_branch_policies) { throw 'Missing main branch gate' }
    $values = @{
        R2_ACCOUNT_ID = $account
        R2_ACCESS_KEY_ID = $reader
        R2_SECRET_ACCESS_KEY = [pscredential]::new($reader, $password).GetNetworkCredential().Password
        PARTNER_CENTER_TENANT_ID = $tenant
        PARTNER_CENTER_CLIENT_ID = $client
        PARTNER_CENTER_CLIENT_SECRET = $partner.GetNetworkCredential().Password
    }
    foreach ($name in $values.Keys) {
        $values[$name] | gh secret set $name --env microsoft-store --repo $repo
        if ($LASTEXITCODE) { throw "Failed to set $name" }
    }
    gh variable set R2_BUCKET --env microsoft-store --repo $repo --body $Bucket
    if ($LASTEXITCODE) { throw 'Failed to configure the bucket' }
    gh variable set XDZIP_STORE_MONITOR --repo $repo --body true
    if ($LASTEXITCODE) { throw 'Failed to enable scheduled verification' }
    Write-Output 'Configured Store CI. Run plan before enabling publication.'
}
