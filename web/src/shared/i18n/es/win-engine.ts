export const esWinEngine: Record<string, string> = {
  'WSL2 is not installed': 'WSL2 no está instalado',
  'WSL2 is required on Windows. Run this command in PowerShell (Administrator), restart Windows, then re-check.':
    'Se requiere WSL2 en Windows. Ejecuta este comando en PowerShell (Administrador), reinicia Windows y vuelve a comprobar.',
  'Restart and enable virtualization in BIOS': 'Reinicia y activa la virtualización en la BIOS',
  'The Windows hypervisor is not running because CPU virtualization (VT-x / AMD-V) appears disabled in BIOS/UEFI. Enable it in firmware settings, boot Windows, then re-check.':
    'El hipervisor de Windows no se está ejecutando porque la virtualización de CPU (VT-x / AMD-V) parece desactivada en BIOS/UEFI. Actívala en el firmware, inicia Windows y vuelve a comprobar.',
  'Restart Windows to finish WSL2 setup': 'Reinicia Windows para terminar la configuración de WSL2',
  'Virtual Machine Platform is enabled, but the Windows hypervisor is not active yet. Restart Windows once, or run this command in PowerShell (Administrator) and restart, then re-check.':
    'La Plataforma de máquina virtual está habilitada, pero el hipervisor de Windows aún no está activo. Reinicia Windows una vez, o ejecuta este comando en PowerShell (Administrador) y reinicia, luego vuelve a comprobar.',
  'WSL2 update required': 'Actualización de WSL2 requerida',
  'Installed WSL ({version}) is too old for local microVMs. Run the update command in PowerShell, then re-check.':
    'El WSL instalado ({version}) es demasiado antiguo para microVM locales. Ejecuta el comando de actualización en PowerShell y vuelve a comprobar.',
  'Legacy WSL1 was detected. Update to modern WSL2 in PowerShell, then re-check.':
    'Se detectó WSL1 heredado. Actualiza a WSL2 moderno en PowerShell y vuelve a comprobar.',
  'Local WSL2 engine not initialized': 'Motor local WSL2 no inicializado',
  'The local WSL2 engine is not initialized yet. Click Retry setup to import it.':
    'El motor local WSL2 aún no está inicializado. Haz clic en Reintentar configuración para importarlo.',
  'WSL2 engine failed ({stage})': 'Error del motor WSL2 ({stage})',
  'WSL2 engine error': 'Error del motor WSL2',
  'Could not start the local WSL2 engine. Click Retry setup to try again.':
    'No se pudo iniciar el motor local WSL2. Haz clic en Reintentar configuración para intentarlo de nuevo.',
  'WSL2 Windows interop must be blocked': 'La interoperabilidad de Windows en WSL2 debe bloquearse',
  'WSL2 Windows interop is enabled in anclav-engine, allowing Linux processes to launch Windows binaries. Set enabled=false under [interop] in /etc/wsl.conf, run "wsl --shutdown", then re-check. Warning: never run "wsl --unregister anclav-engine" unless you have exported your profile bundles and recovery key — it permanently deletes all local profiles, VM disks, and vault.enc.':
    'La interoperabilidad con Windows está habilitada en anclav-engine, lo que permite a los procesos de Linux ejecutar binarios de Windows. Configura enabled=false bajo [interop] en /etc/wsl.conf, ejecuta "wsl --shutdown" y vuelve a comprobar. Advertencia: nunca ejecutes "wsl --unregister anclav-engine" sin haber exportado tus paquetes de perfil y la clave de recuperación: elimina permanentemente todos los perfiles locales, discos de VM y vault.enc.',
  'anclav is locked': 'anclav está bloqueado',
  'All machines were stopped and the vault key was cleared from WSL2 memory. Click Unlock to reconnect.':
    'Todas las máquinas se detuvieron y la clave de la bóveda se borró de la memoria de WSL2. Haz clic en Desbloquear para reconectar.',
  'WSL2 engine disconnected': 'Motor WSL2 desconectado',
  'Connection to the WSL2 engine was interrupted. anclav is reconnecting automatically, or click Retry to reconnect now.':
    'Se interrumpió la conexión con el motor WSL2. anclav está reconectando automáticamente, o haz clic en Reintentar para reconectar ahora.',
  'Starting WSL2 engine…': 'Iniciando motor WSL2…',
  'First-time setup or WSL2 startup can take up to 30 seconds.':
    'La configuración inicial o el inicio de WSL2 puede tardar hasta 30 segundos.',
  'FUSE device unavailable in WSL2': 'Dispositivo FUSE no disponible en WSL2',
  'Local microVMs are ready, but /dev/fuse is missing in WSL2 so FUSE mounts may be limited. Updating WSL2 usually restores /dev/fuse.':
    'Las microVM locales están listas, pero falta /dev/fuse en WSL2, por lo que los montajes FUSE pueden estar limitados. Actualizar WSL2 suele restaurar /dev/fuse.',
  'Remote servers only on Windows 10': 'Solo servidores remotos en Windows 10',
  'Local microVMs require Windows 11 (x64, build 22000+) for nested KVM; detected build {build}. Remote servers work fully on Windows 10.':
    'Las microVM locales requieren Windows 11 (x64, compilación 22000+) para KVM anidado; compilación detectada {build}. Los servidores remotos funcionan por completo en Windows 10.',
  'Remote servers only on {arch}': 'Solo servidores remotos en {arch}',
  'Local nested KVM microVMs require x64 Windows 11. Remote servers work fully on this device.':
    'Las microVM locales con KVM anidado requieren Windows 11 x64. Los servidores remotos funcionan por completo en este dispositivo.',
  'Hardware virtualization disabled in BIOS': 'Virtualización de hardware desactivada en la BIOS',
  'VT-x / AMD-V is turned off in BIOS/UEFI firmware. Enable virtualization in BIOS for local microVMs; remote servers work now.':
    'VT-x / AMD-V está desactivada en el firmware BIOS/UEFI. Activa la virtualización en la BIOS para microVM locales; los servidores remotos ya funcionan.',
  'Nested virtualization disabled in .wslconfig': 'Virtualización anidada desactivada en .wslconfig',
  'Press Win+R and run the command below to edit .wslconfig, remove nestedVirtualization=false (or set it to true) under [wsl2], run "wsl --shutdown", then re-check. Remote servers work now.':
    'Pulsa Win+R y ejecuta el comando siguiente para editar .wslconfig, elimina nestedVirtualization=false (o configúralo en true) bajo [wsl2], ejecuta "wsl --shutdown" y vuelve a comprobar. Los servidores remotos ya funcionan.',
  'AMD nested KVM blocked by Core Isolation': 'KVM anidado en AMD bloqueado por Aislamiento del núcleo',
  'Windows Core Isolation (Memory Integrity / VBS) is blocking nested AMD-V in WSL2. Turn off Memory Integrity in Windows Security and restart for local microVMs; remote servers work now.':
    'El Aislamiento del núcleo de Windows (Integridad de memoria / VBS) bloquea AMD-V anidado en WSL2. Desactiva la Integridad de memoria en Seguridad de Windows y reinicia para microVM locales; los servidores remotos ya funcionan.',
  'Permission denied on /dev/kvm': 'Permiso denegado en /dev/kvm',
  '/dev/kvm exists in WSL2 but is not writable by anclav. Shut down WSL2 and re-check so permissions re-initialize; remote servers work now.':
    '/dev/kvm existe en WSL2 pero anclav no tiene permisos de escritura. Detén WSL2 y vuelve a comprobar para restablecer los permisos; los servidores remotos ya funcionan.',
  'Nested KVM unavailable': 'KVM anidado no disponible',
  'Nested KVM (/dev/kvm) is unavailable. Enable virtualization (VT-x/SVM) in BIOS or nested virtualization on your host for local microVMs; remote servers work now.':
    'KVM anidado (/dev/kvm) no está disponible. Activa la virtualización (VT-x/SVM) en la BIOS o la virtualización anidada en el host para microVM locales; los servidores remotos ya funcionan.',
  'Retry setup': 'Reintentar configuración',
  'System check details': 'Detalles de comprobación del sistema',
  'Hide system check details': 'Ocultar detalles de comprobación',
  'Windows OS': 'SO Windows',
  'Build {build}': 'Compilación {build}',
  'Windows hypervisor': 'Hipervisor de Windows',
  'Not running': 'No se ejecuta',
  'BIOS virtualization': 'Virtualización BIOS',
  'Disabled (VT-x / AMD-V)': 'Desactivada (VT-x / AMD-V)',
  'Core Isolation (VBS)': 'Aislamiento del núcleo (VBS)',
  'WSL2 kernel': 'Kernel WSL2',
  'Nested CPU virt': 'Virt. anidada de CPU',
  'Read/write': 'Lectura/escritura',
  'Permission denied': 'Permiso denegado',
  'Missing': 'Ausente',
  'Windows interop': 'Interop de Windows',
  'Exposed': 'Expuesta',
  'Update required': 'Actualización requerida',
  'Restart required': 'Reinicio requerido',
  'Not imported': 'No importado',
  'Error ({stage})': 'Error ({stage})',
  'Error': 'Error',
  'Disconnected': 'Desconectado',
  'Local microVMs require Windows 11 x64 with nested KVM; remote servers work normally.':
    'Las microVM locales requieren Windows 11 x64 con KVM anidado; los servidores remotos funcionan con normalidad.',
  'The WSL2 engine must be ready and unlocked before creating local or remote profiles. Follow the status banner above, then try again.':
    'El motor WSL2 debe estar listo y desbloqueado antes de crear perfiles locales o remotos. Sigue el aviso superior e inténtalo de nuevo.',
  '{n} local machine is running. Quitting anclav on Windows stops local WSL2 machines — close the window to the system tray to keep it running. Open terminals and browser views will close.|{n} local machines are running. Quitting anclav on Windows stops local WSL2 machines — close the window to the system tray to keep them running. Open terminals and browser views will close.':
    'Hay {n} máquina local en ejecución. Salir de anclav en Windows detiene las máquinas locales de WSL2: cierra la ventana a la bandeja del sistema para mantenerla en ejecución. Los terminales y vistas de navegador abiertos se cerrarán.|Hay {n} máquinas locales en ejecución. Salir de anclav en Windows detiene las máquinas locales de WSL2: cierra la ventana a la bandeja del sistema para mantenerlas en ejecución. Los terminales y vistas de navegador abiertos se cerrarán.',
  'Stop machines & quit': 'Detener máquinas y salir',
  'Quit anyway': 'Salir de todos modos',
  'Windows DPAPI': 'Windows DPAPI',
  'anclav protects a single master key with Windows DPAPI for your Windows account. All proxy passwords, server keys, and API keys are encrypted locally with it.':
    'anclav protege una sola clave maestra con Windows DPAPI para tu cuenta de Windows. Todas las contraseñas de proxy, claves de servidor y claves de API se cifran localmente con ella.',
  'Your Secret Store is encrypted locally with one master key protected by Windows DPAPI — switch to 1Password or Bitwarden anytime in Settings.':
    'Tu Almacén de secretos se cifra localmente con una sola clave maestra protegida por Windows DPAPI; puedes cambiar a 1Password o Bitwarden en cualquier momento en Configuración.',
  'Switched master key storage to Windows DPAPI': 'Almacenamiento de la clave maestra cambiado a Windows DPAPI',
  'How to fix': 'Cómo solucionarlo',
  'Managed automatically by Windows DPAPI (no keyfile on disk).':
    'Se gestiona automáticamente con Windows DPAPI (sin archivo de clave en disco).',
}
