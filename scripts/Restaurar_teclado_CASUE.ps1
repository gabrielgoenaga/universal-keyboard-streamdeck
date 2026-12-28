#Requires -RunAsAdministrator
<#
.SYNOPSIS
    Devuelve el teclado secundario CASUE USB KB (VID_2A7A&PID_6A23) al driver HID normal de Windows.

.DESCRIPTION
    La app Stream Deck Casero usa el CASUE a través del driver WinUSB de Microsoft.
    Este script elimina la instancia WinUSB de la interfaz de teclado (MI_00) y pide a
    Windows que vuelva a detectar el dispositivo, con lo que se reinstala el driver HID
    de teclado estándar. No afecta al teclado principal ni al mouse.

    Cierra Stream Deck Casero antes de ejecutarlo.
#>
[CmdletBinding()]
param(
    [switch]$WhatIf
)

$ErrorActionPreference = 'Stop'
$targetPattern = 'USB\VID_2A7A&PID_6A23&MI_00*'

Write-Host "Buscando la interfaz de teclado del CASUE en WinUSB..." -ForegroundColor Cyan
$devices = @(Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | Where-Object {
    $_.InstanceId -like $targetPattern
})

if (-not $devices) {
    Write-Host "No se encontró ninguna interfaz MI_00 del CASUE presente." -ForegroundColor Yellow
    Write-Host "Si ya es un teclado HID normal, no hay nada que restaurar." -ForegroundColor Yellow
    exit 0
}

foreach ($d in $devices) {
    Write-Host ("  {0} | Clase: {1} | Servicio: {2} | {3}" -f $d.Status, $d.Class, $d.Service, $d.InstanceId)
}

if ($devices | Where-Object { $_.Class -ne 'USBDevice' -and $_.Service -ne 'WinUSB' -and $_.Service -ne 'libusbK' -and $_.Service -ne 'libusb0' }) {
    Write-Host "La interfaz no parece estar en WinUSB/libusb; no se modificará." -ForegroundColor Yellow
    exit 0
}

if ($WhatIf) {
    foreach ($d in $devices) {
        Write-Host ("[WhatIf] Se eliminaría: {0}" -f $d.InstanceId)
    }
    Write-Host "[WhatIf] Después se ejecutaría: pnputil /scan-devices"
    exit 0
}

foreach ($d in $devices) {
    Write-Host ("Eliminando instancia WinUSB: {0}" -f $d.InstanceId) -ForegroundColor Yellow
    & pnputil.exe /remove-device "$($d.InstanceId)"
    if ($LASTEXITCODE -ne 0) {
        Write-Warning "pnputil devolvió el código $LASTEXITCODE al eliminar la instancia."
    }
}

Start-Sleep -Seconds 2
Write-Host "Pidiendo a Windows que detecte de nuevo el dispositivo..." -ForegroundColor Cyan
& pnputil.exe /scan-devices
Start-Sleep -Seconds 3

Write-Host "Estado actual de las interfaces del CASUE:" -ForegroundColor Green
Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | Where-Object {
    $_.InstanceId -like '*VID_2A7A&PID_6A23*'
} | Sort-Object InstanceId | Format-Table -AutoSize Status, Class, FriendlyName, InstanceId

Write-Host "Si el teclado no aparece como 'Teclados' (HID Keyboard Device), desconéctalo y vuelve a conectarlo." -ForegroundColor Cyan
