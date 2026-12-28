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
  'Included ({size})': 'Incluido ({size})',
  'Original name': 'Nombre original',
  'Exported': 'Exportado',
  '{cores} cores · {memory} · {disk} disk': '{cores} núcleos · {memory} · disco {disk}',
  'Saved credentials': 'Credenciales guardadas',
  'Machine disk': 'Disco de la máquina',
  'Always creates a new profile without overwriting existing ones.': 'Siempre crea un perfil nuevo sin sobrescribir los existentes.',
}
