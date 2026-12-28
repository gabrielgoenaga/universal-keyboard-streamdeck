<#
.SYNOPSIS
    Restaura un teclado USB que usa WinUSB al driver HID estándar de Windows.

.DESCRIPTION
    Ejecutar como Administrador. Elimina la instancia WinUSB del VID/PID/interfaz indicados
    y solicita a Windows que vuelva a detectar el dispositivo para reinstalar HidUsb.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\Restaurar_teclado.ps1 -Vid 2A7A -Pid 6A23 -Interface 0
    powershell -ExecutionPolicy Bypass -File scripts\Restaurar_teclado.ps1 -Vid 2A7A -Pid 6A23 -WhatIf
#>
[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^[0-9A-Fa-f]{4}$')]
    [string]$Vid,

    [Parameter(Mandatory = $true)]
    [ValidatePattern('^[0-9A-Fa-f]{4}$')]
    [string]$Pid,

    [Parameter(Mandatory = $false)]
    [int]$Interface = 0
)

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator
)
if (-not $isAdmin) {
    Write-Error "Este script requiere permisos de Administrador."
    exit 1
}

$vidUp = $Vid.ToUpper()
$pidUp = $Pid.ToUpper()
$miStr = $Interface.ToString("D2")
$pattern = "USB\VID_${vidUp}&PID_${pidUp}&MI_${miStr}*"

Write-Host "Buscando $pattern ..." -ForegroundColor Cyan
$devices = Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -like $pattern -and $_.Service -eq 'WinUSB' }

if (-not $devices) {
    Write-Host "No se encontró ninguna interfaz WinUSB coincidente con $pattern." -ForegroundColor Yellow
    exit 0
}

foreach ($dev in $devices) {
    if ($PSCmdlet.ShouldProcess($dev.InstanceId, "Eliminar driver WinUSB y restaurar HID")) {
        pnputil /remove-device "$($dev.InstanceId)"
    }
}

if ($PSCmdlet.ShouldProcess("Sistema", "Buscar cambios de hardware")) {
    pnputil /scan-devices
    Write-Host "Listo. Si el teclado no responde, desconéctalo y vuelve a conectarlo." -ForegroundColor Green
}
