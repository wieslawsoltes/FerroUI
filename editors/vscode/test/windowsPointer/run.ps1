param([Parameter(Mandatory)][int] $CodeProcessId)

$ErrorActionPreference = 'Stop'
Add-Type -Path (Join-Path $PSScriptRoot 'Input.cs')
$code = Get-Process -Id $CodeProcessId
$null = (New-Object -ComObject WScript.Shell).AppActivate($CodeProcessId)
$code.Refresh()
$pointer = [InstalledWindowPointer]::new($code.MainWindowHandle)
try {
    [Console]::WriteLine('{"ok":true}')
    while ($null -ne ($line = [Console]::ReadLine())) {
        try {
            $request = ConvertFrom-Json -InputObject $line
            switch ($request.action) {
                'move' { $pointer.Move($request.x, $request.y) }
                'down' { $pointer.Down() }
                'up' { $pointer.Up() }
                'key' { $pointer.Press([string]$request.key) }
                default { throw 'Unknown pointer action.' }
            }
            [Console]::WriteLine('{"ok":true}')
        }
        catch {
            [Console]::WriteLine((@{ error = $_.Exception.GetBaseException().Message } | ConvertTo-Json -Compress))
        }
    }
}
finally {
    $pointer.Dispose()
}
