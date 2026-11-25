function ConvertTo-RedactedText {
    <#
    .SYNOPSIS
        Removes credential-shaped text from a message before it is written to a record or a
        diagnostic stream (FR-016).
    .DESCRIPTION
        Error messages from Azure calls are copied into vm-result reasons. They should never hold
        a credential, but this removes the shapes that would matter if one did: a bearer token,
        a JWT (eyJ...), and URL query strings such as SAS signatures (sig=...).
    #>
    [CmdletBinding()]
    [OutputType([string])]
    param(
        [Parameter(Mandatory)]
        [AllowEmptyString()]
        [AllowNull()]
        [string]$Text
    )

    if ([string]::IsNullOrEmpty($Text)) {
        return $Text
    }
    $Text = [regex]::Replace($Text, '(?i)\bbearer\s+[^\s"'',;]+', '[redacted]')
    $Text = [regex]::Replace($Text, '(?i)\bbearer\b', '[redacted]')
    $Text = [regex]::Replace($Text, 'eyJ[A-Za-z0-9_\-]*(?:\.[A-Za-z0-9_\-]*){0,2}', '[redacted]')
    $Text = [regex]::Replace($Text, '(?i)(https?://[^\s?#"'']+)\?[^\s"'']*', '$1?[redacted]')
    [regex]::Replace($Text, '(?i)\bsig=[^&\s"'']*', '[redacted]')
}
