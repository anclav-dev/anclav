/* Encrypted `.anclav` profile export & import strings — Spanish (`es.ts`). */
export const esBundle: Record<string, string> = {
  // Bundle errors (`bundle-words.ts`).
  'Passphrase must be at least {min} characters.': 'La frase de contraseña debe tener al menos {min} caracteres.',
  'Passphrase is too long.': 'La frase de contraseña es demasiado larga.',
  'This file is not a valid anclav profile package.': 'Este archivo no es un paquete de perfil de anclav válido.',
  'This profile package was created by a newer version of anclav.': 'Este paquete de perfil fue creado por una versión más nueva de anclav.',
  'Wrong passphrase or damaged profile package.': 'Frase de contraseña incorrecta o paquete de perfil dañado.',
  'This profile package exceeds the allowed size limit.': 'Este paquete de perfil supera el límite de tamaño permitido.',
  'Symbolic links cannot be used for profile packages.': 'No se pueden usar enlaces simbólicos para paquetes de perfil.',
  'Machine disk export is only available for profiles on this computer.': 'La exportación del disco de la máquina solo está disponible para perfiles en este ordenador.',
  'Machine disk export is not supported for encrypted profiles.': 'La exportación del disco de la máquina no es compatible con perfiles cifrados.',
  'Choose the profile package file again.': 'Vuelve a elegir el archivo del paquete de perfil.',

  // Machine events (`event-words.ts`).
  'Profile exported with disk': 'Perfil exportado con disco',
  'Profile exported': 'Perfil exportado',
  'Profile imported with disk': 'Perfil importado con disco',
  'Profile imported': 'Perfil importado',

  // Export dialog.
  'Export…': 'Exportar…',
  'Export profile': 'Exportar perfil',
  'Exported «{name}» ({size})': 'Exportado «{name}» ({size})',
  'Exporting…': 'Exportando…',
  'Choose location & export': 'Elegir ubicación y exportar',
  'Exports an encrypted .anclav package with this profile’s settings, network exit, modules and device identity. Project paths on this computer are excluded.':
    'Exporta un paquete .anclav cifrado con la configuración, salida de red, módulos e identidad de dispositivo de este perfil. Se excluyen las rutas de proyectos de este ordenador.',
  'Only available for profiles on this computer.': 'Solo disponible para perfiles en este ordenador.',
  'Stop the machine first to include its disk safely.': 'Detén la máquina primero para incluir su disco de forma segura.',
  'No disk image has been created for this profile yet.': 'Aún no se ha creado ninguna imagen de disco para este perfil.',
  'Use v1 for older versions of anclav': 'Usar v1 para versiones anteriores de anclav',
  'Older versions of anclav cannot open v2 packages.': 'Las versiones anteriores de anclav no pueden abrir paquetes v2.',
  'Exporting in v1 can take longer and produce a larger file.': 'La exportación en v1 puede tardar más y generar un archivo más grande.',
  'Older versions may still reject disks over 64 GiB.': 'Las versiones anteriores pueden rechazar discos de más de 64 GiB incluso en v1.',
  'Disk capacity exceeds {limit} GiB. You can export the profile without the disk.': 'La capacidad del disco supera los {limit} GiB. Puedes exportar el perfil sin el disco.',
  '{size} on disk (compressed inside the package).': '{size} en disco (comprimido dentro del paquete).',
  'Include saved credentials and proxy auth': 'Incluir credenciales guardadas y autenticación del proxy',
  'Proxy passwords, WireGuard keys, provider API keys, secret variables, and Profile Vault logins & 2FA codes.':
    'Contraseñas de proxy, claves de WireGuard, claves API de proveedores, variables secretas y accesos y códigos 2FA de la bóveda del perfil.',
  'Include machine disk and browser data': 'Incluir disco de la máquina y datos del navegador',
  'At least {min} characters. Needed to unlock this package on import.':
    'Al menos {min} caracteres. Se necesitará para desbloquear este paquete al importar.',
  'Passphrases do not match.': 'Las frases de contraseña no coinciden.',
  'Passphrase': 'Frase de contraseña',
  'Show the passphrase': 'Mostrar la frase de contraseña',
  'Hide the passphrase': 'Ocultar la frase de contraseña',
  'Confirm passphrase': 'Confirmar frase de contraseña',

  // Import dialog.
  'Imported «{name}»': 'Importado «{name}»',
  'Import profile': 'Importar perfil',
  'Review the unlocked package before creating a new profile.': 'Revisa el paquete desbloqueado antes de crear un nuevo perfil.',
  'Choose an encrypted .anclav package and enter its passphrase.': 'Elige un paquete .anclav cifrado e introduce su frase de contraseña.',
  'Back': 'Atrás',
  'Importing…': 'Importando…',
  'Unlocking…': 'Desbloqueando…',
  'Unlock package': 'Desbloquear paquete',
  'Package file': 'Archivo del paquete',
  'No file selected': 'Ningún archivo seleccionado',
  'Change…': 'Cambiar…',
  'Choose file…': 'Elegir archivo…',
  'Included ({n} item)|Included ({n} items)': 'Incluido ({n} elemento)|Incluido ({n} elementos)',
  'Not included': 'No incluido',
  '{capacity} capacity · {allocated} on the source disk': 'Capacidad de {capacity} · {allocated} ocupados en el disco de origen',
  'I trust this package and want to unpack the large disk. This may take a long time.': 'Confío en este paquete y quiero descomprimir el disco grande. Puede tardar bastante.',
  'Not enough free space to import the machine disk. Free up space and try again.': 'No hay espacio suficiente para importar el disco de la máquina. Libera espacio y vuelve a intentarlo.',
  'The disk is larger than expected. Reopen the package and check its capacity.': 'El disco es más grande de lo previsto. Vuelve a abrir el paquete y comprueba su capacidad.',
  'Original name': 'Nombre original',
  'Exported': 'Exportado',
  '{cores} cores · {memory} · {disk} disk': '{cores} núcleos · {memory} · disco {disk}',
  'Saved credentials': 'Credenciales guardadas',
  'Machine disk': 'Disco de la máquina',
  'Always creates a new profile without overwriting existing ones.': 'Siempre crea un perfil nuevo sin sobrescribir los existentes.',
  'This full disk was exported on {source} and cannot boot on {target}. Re-export in User data only mode for cross-OS transfer.':
    'Este disco completo se exportó en {source} y no puede arrancar en {target}. Vuelve a exportar en modo «Solo datos de usuario» para transferir entre sistemas.',
  'Close the browser in this profile before exporting user data.': 'Cierra el navegador en este perfil antes de exportar los datos de usuario.',
  'This disk was not shut down cleanly. Start the machine first to export user data.': 'Este disco no se apagó limpiamente. Inicia la máquina primero para exportar los datos de usuario.',
  'Start the machine first to export its user data.': 'Inicia la máquina primero para exportar sus datos de usuario.',
  'This profile has no user data to export yet.': 'Este perfil aún no tiene datos de usuario para exportar.',
  'For transferring to a computer with the same architecture. Includes OS, apps, browser and files · {size} on disk.':
    'Para transferir a un equipo con la misma arquitectura. Incluye sistema, apps, navegador y archivos · {size} en disco.',
  'For transferring between different operating systems (macOS ↔ Windows ↔ Linux). Moves browser profile, cookies, files and accounts without the OS disk.':
    'Para transferir entre distintos sistemas operativos (macOS ↔ Windows ↔ Linux). Lleva el perfil del navegador, cookies, archivos y cuentas sin el disco del sistema.',
  'Close the browser in this profile first so cookies and history are saved cleanly.':
    'Cierra primero el navegador de este perfil para guardar las cookies y el historial de forma segura.',
  'No user data has been created for this profile yet.': 'Aún no se han creado datos de usuario para este perfil.',
  'What to include': 'Qué incluir',
  'Full profile (with machine disk)': 'Perfil completo (con disco de la máquina)',
  'User data only (for other OS)': 'Solo datos de usuario (para otro SO)',
  'Cross-OS': 'Multi-SO',
  'Settings only': 'Solo configuración',
  'Profile configuration, network exit, modules and keys. Creates a fresh machine on import.':
    'Configuración del perfil, salida de red, módulos y claves. Crea una máquina nueva al importar.',
  'Included ({size}) · restores on first start (works on any OS)':
    'Incluidos ({size}) · se restauran al primer inicio (compatible con cualquier SO)',
  'User data': 'Datos de usuario',
  'User data holds every account’s folder, also those a copy does not take: those go at its first start.':
    'Los datos de usuario incluyen las carpetas de todas las cuentas, también las que una copia no conserva: se eliminan en el primer inicio.',
  'Profile exported with user data': 'Perfil exportado con datos de usuario',
  'Profile imported with user data': 'Perfil importado con datos de usuario',
}
