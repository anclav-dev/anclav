/* Spanish for what the computer really gives the machines: a profile's
   Resources tab, its usage, idle machines, old images. */
export const esResources: Record<string, string> = {
  // Old guest images (Settings → Guest image).
  'Delete old images': 'Eliminar imágenes antiguas',
  'Delete old images automatically': 'Eliminar imágenes antiguas automáticamente',
  'After an import, images no machine and no profile needs are deleted.':
    'Tras una importación, se eliminan las imágenes que no necesita ninguna máquina ni perfil.',
  'Old images': 'Imágenes antiguas',
  'Freed {size}': 'Liberado: {size}',
  'Resources': 'Recursos',
  // Machines nobody uses (Settings → Machines, a row's state).
  'Stopped while unused': 'Detenida por inactividad',
  'Machines': 'Máquinas',
  'Stop unused machines': 'Detener máquinas sin uso',
  'With no terminal, ssh session, browser, install or sync, a machine stops by itself.':
    'Sin terminal, sesión ssh, navegador, instalación ni sincronización, la máquina se detiene sola.',
  'Stop after': 'Detener tras',
  '{n} minute|{n} minutes': '{n} minuto|{n} minutos',
  'Give memory back': 'Devolver memoria',
  'After a few minutes unused a machine returns the memory it holds for nothing; the next browser start takes a moment longer.':
    'Tras unos minutos sin uso, la máquina devuelve la memoria que retiene sin usar; el siguiente arranque del navegador tarda un instante más.',
  // What machines and the app use now.
  '{memory} · CPU {cpu} %': '{memory} · CPU {cpu} %',
  'Uses now': 'Uso actual',
  'What the machine takes of this computer’s memory and processor right now.':
    'Lo que ocupa la máquina ahora mismo de la memoria y el procesador de este equipo.',
  'The app {app} · machines {machines}': 'La app {app} · máquinas {machines}',
  // The rows that choose cores, memory and disk.
  'The machine may take the whole processor.': 'La máquina puede usar todo el procesador.',
  'More than this computer can give without slowing down.':
    'Más de lo que este equipo puede ceder sin ralentizarse.',
  'More than this computer has free on its disk: if the machine fills it, the space runs out.':
    'Más del espacio libre en el disco de este equipo: si la máquina lo llena, te quedarás sin espacio.',
  'Custom value…': 'Valor personalizado…',
  'Enter a number.': 'Introduce un número.',
  'Enter a whole number.': 'Introduce un número entero.',
  'Enter a number above zero.': 'Introduce un número mayor que cero.',
  'Write the unit as MB or GB.': 'Escribe la unidad como MB o GB.',
  'From {min} to {max}': 'De {min} a {max}',
  'At least {min}': 'Al menos {min}',
  'At most {max}': 'Como máximo {max}',
  'Unit: {unit}': 'Unidad: {unit}',
  'cores': 'núcleos',
  'GB': 'GB',
  'MB': 'MB',
  'A real limit: cores of this computer the machine may use.':
    'Límite real: núcleos de este equipo que puede usar la máquina.',
  'A real limit: the most of this computer’s memory the machine may take.':
    'Límite real: máximo de memoria de este equipo que puede ocupar la máquina.',
  'Host: {host} free · Recommended: {recommended}': 'Equipo: {host} libre · Recomendado: {recommended}',
  'Use recommended': 'Usar recomendado',
  'Recommended: {specs}': 'Recomendado: {specs}',
  // In-place local disk encryption (Resources → Environment encryption).
  'Protect this profile’s disk with AES-256 encryption on this computer.':
    'Protege el disco de este perfil con cifrado AES-256 en este equipo.',
  'Encrypt environment…': 'Cifrar entorno…',
  'Enable when creating a server profile.': 'Actívalo al crear un perfil de servidor.',
  'All files, apps, and browser data in «{name}» are preserved inside an AES-256 encrypted container on this computer.':
    'Todos los archivos, aplicaciones y datos del navegador de «{name}» se conservan dentro de un contenedor cifrado AES-256 en este equipo.',
  'The encryption key is stored automatically in anclav’s vault — no extra password to remember.':
    'La clave de cifrado se guarda automáticamente en la bóveda de anclav, sin contraseñas adicionales que recordar.',
  'One-way conversion; if interrupted, your existing disk stays untouched.':
    'Conversión irreversible; si se interrumpe, tu disco existente queda intacto.',
  'Any existing unencrypted snapshots for this profile will be removed after encryption completes.':
    'Las instantáneas sin cifrar existentes de este perfil se eliminarán una vez completado el cifrado.',
  'Currently using {size} on disk.': 'Actualmente usa {size} en disco.',
  'Encrypting…': 'Cifrando…',
  'Environment encrypted': 'Entorno cifrado',
  'Environment encrypted, but some unencrypted leftovers could not be removed. Check the profile folder.':
    'Entorno cifrado, pero no se pudieron eliminar algunos restos sin cifrar. Revisa la carpeta del perfil.',
  // APFS CoW disk snapshots (Resources → Snapshots).
  'Snapshots': 'Instantáneas',
  'New snapshot': 'Nueva instantánea',
  'Instant copy-on-write backup of this profile’s disk.': 'Copia instantánea copy-on-write del disco de este perfil.',
  'Snapshot label': 'Etiqueta de la instantánea',
  'Taking…': 'Creando…',
  'Take snapshot': 'Crear instantánea',
  'Loading snapshots': 'Cargando instantáneas',
  'No snapshots yet. Take a snapshot before risky changes to roll back in one click.':
    'Aún no hay instantáneas. Crea una antes de hacer cambios arriesgados para revertir en un clic.',
  'Restoring…': 'Restaurando…',
  'Restore': 'Restaurar',
  'Delete snapshot': 'Eliminar instantánea',
  'Restore snapshot?': '¿Restaurar instantánea?',
  'Restore snapshot {name}? Current disk changes since then will be replaced.':
    '¿Restaurar la instantánea «{name}»? Se reemplazarán los cambios actuales del disco desde entonces.',
  'Delete snapshot?': '¿Eliminar instantánea?',
  'Delete snapshot «{name}»? This cannot be undone.': '¿Eliminar la instantánea «{name}»? Esta acción no se puede deshacer.',
  'Snapshot created': 'Instantánea creada',
  'Snapshot restored': 'Instantánea restaurada',
  'Snapshot deleted': 'Instantánea eliminada',
  'This snapshot is not there any more.': 'Esta instantánea ya no existe.',
  'This snapshot identifier is not valid.': 'Este identificador de instantánea no es válido.',
  'Give the snapshot a label or leave it blank.': 'Asigna una etiqueta a la instantánea o déjala en blanco.',
  'A snapshot label is at most {max} characters.': 'La etiqueta de una instantánea tiene como máximo {max} caracteres.',
  'A snapshot label cannot hold control characters.': 'La etiqueta de una instantánea no puede contener caracteres de control.',
  'A profile can keep at most {max} snapshots.': 'Un perfil puede conservar como máximo {max} instantáneas.',
  'Start the machine once to initialize its disk before creating a snapshot.':
    'Inicia la máquina una vez para inicializar su disco antes de crear una instantánea.',
  'This snapshot does not match the profile’s current encryption setting.':
    'Esta instantánea no coincide con la configuración de cifrado actual del perfil.',
  'The encrypted container is still mounted. Stop the machine and try again.':
    'El contenedor cifrado sigue montado. Detén la máquina e inténtalo de nuevo.',
  'Snapshots are only available for local profiles.': 'Las instantáneas solo están disponibles para perfiles locales.',
  'Encryption setting changed since this snapshot.': 'La configuración de cifrado cambió desde esta instantánea.',
  'Stop & encrypt': 'Detener y cifrar',
  'Wait for the machine to finish changing state.': 'Espera a que la máquina termine de cambiar de estado.',
  'Stops this machine cleanly and converts its disk to an AES-256 encrypted container.': 'Detiene esta máquina de forma segura y convierte su disco en un contenedor cifrado AES-256.',
  'Stops the machine briefly, takes an instant copy-on-write backup, and starts it again.': 'Detiene brevemente la máquina, crea una copia instantánea copy-on-write y vuelve a iniciarla.',
  'Stop & take snapshot': 'Detener y crear instantánea',
  'Stop & restore': 'Detener y restaurar',
  'Stop the machine and restore snapshot {name}? Current disk changes since then will be replaced.': '¿Detener la máquina y restaurar la instantánea {name}? Los cambios actuales en el disco se reemplazarán.',
  'Timed out waiting for the machine to stop.': 'Se agotó el tiempo de espera para que la máquina se detenga.',
}
