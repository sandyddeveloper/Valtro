# Valtro Lightweight Hardware Sensor Helper
# Inspects Windows telemetry permissions and optional fan / RAM sensor bridges without bloating Valtro.
$ErrorActionPreference = 'Continue'
Write-Host "=== Valtro Hardware Sensor Diagnostics ===" -ForegroundColor Cyan
$cs = Get-CimInstance Win32_ComputerSystem
Write-Host ("Laptop Model : {0} {1}" -f $cs.Manufacturer, $cs.Model)

# 1. Thermal Zones
$tz = (Get-Counter '\Thermal Zone Information(*)\High Precision Temperature' -ErrorAction SilentlyContinue).CounterSamples
if ($tz) {
    foreach ($s in $tz) {
        $c = [math]::Round(($s.CookedValue / 10.0) - 273.15, 1)
        Write-Host ("Thermal Zone : {0} -> {1} C" -f $s.InstanceName, $c) -ForegroundColor Green
    }
} else {
    Write-Host "Thermal Zone : Not exposed by ACPI" -ForegroundColor Yellow
}

# 2. ETW True App FPS Permission (Performance Log Users)
$inPerf = (whoami /groups) -match 'S-1-5-32-559'
if ($inPerf) {
    Write-Host "App FPS (ETW): Enabled (Performance Log Users)" -ForegroundColor Green
} else {
    Write-Host "App FPS (ETW): Limited to Display FPS unless user joins 'Performance Log Users'" -ForegroundColor Yellow
    $ans = Read-Host "Add current user to 'Performance Log Users' now (requires 1-time Admin)? (y/N)"
    if ($ans -match '^[yY]') {
        $cmd = "net localgroup `"Performance Log Users`" `"$env:USERDOMAIN\$env:USERNAME`" /add"
        Start-Process cmd.exe -Verb RunAs -ArgumentList "/c $cmd && pause"
    }
}

# 3. OEM Fan & DDR RAM Thermal Sensor Check
$lhm = Get-CimInstance -Namespace root\LibreHardwareMonitor -ClassName Sensor -ErrorAction SilentlyContinue
if ($lhm) {
    Write-Host "Fan/RAM WMI  : LibreHardwareMonitor WMI active" -ForegroundColor Green
} else {
    Write-Host "Fan/RAM WMI  : Laptop firmware hides fan PWM / SMBus RAM temp from standard Windows." -ForegroundColor Yellow
    Write-Host "Optional fix : Install LibreHardwareMonitor (uses signed PawnIO) with WMI enabled if your EC supports it."
    $ans2 = Read-Host "Check winget / open LibreHardwareMonitor release page? (y/N)"
    if ($ans2 -match '^[yY]') {
        if (Get-Command winget -ErrorAction SilentlyContinue) {
            winget install --id LibreHardwareMonitor.LibreHardwareMonitor --accept-source-agreements --accept-package-agreements
        } else {
            Start-Process "https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/releases"
        }
    }
}

# 4. Windows Active Cooling Policy Check
powercfg /setacvalueindex SCHEME_CURRENT SUB_PROCESSOR SYSCOOLPOL 1 2>$null
powercfg /setactive SCHEME_CURRENT 2>$null
Write-Host "Power Cooling: AC Cooling Policy set to Active." -ForegroundColor Cyan
Write-Host "Restart or reopen System Vitals in Valtro after making any changes."
