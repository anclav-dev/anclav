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
  'Stops machines automatically after inactivity. Tracks real network, CPU, terminal and SSH I/O, file sync, and installs — idle open terminals or background IDE connections do not keep a machine awake.':
    'Detiene las máquinas automáticamente tras un periodo de inactividad. Detecta tráfico real de red, CPU, actividad de terminal y SSH, sincronización de archivos e instalaciones; un terminal abierto sin uso o una conexión IDE en segundo plano no impiden que se detenga.',
  'Auto-stop': 'Detención automática',
  'Idle status': 'Estado de inactividad',
  'Keep awake': 'Mantener activa',
  'Keep awake enabled': 'Mantener activa activado',
  'Idle timer starts when running': 'El temporizador empieza al iniciar la máquina',
  'Prevent this machine from stopping automatically while idle.':
    'Evita que esta máquina se detenga automáticamente por inactividad.',
  'Automatic stop does not apply to Direct VPS machines.':
    'La detención automática no se aplica a máquinas Direct VPS.',
  'Auto-stop ready': 'Detención automática lista',
  'Auto-stop off': 'Detención automática desactivada',
  'Idle': 'Inactiva',
  'Stops in {time}': 'Se detiene en {time}',
  'Snoozed · stops in {time}': 'Pospuesta · se detiene en {time}',
  'Stopping in {time}': 'Deteniendo en {time}',
  'Stopping soon': 'Se detendrá pronto',
  'Active\u0004idle': 'Activa',
  'Active · {reason}': 'Activa · {reason}',
  'network traffic': 'tráfico de red',
  'CPU {n}%': 'CPU {n}%',
  'CPU load': 'uso de CPU',
  'SSH activity': 'actividad SSH',
  'terminal input': 'entrada en terminal',
  'browser activity': 'actividad del navegador',
  'file sync': 'sincronización de archivos',
  'installing': 'instalando',
  'port traffic': 'tráfico de puertos',
  'host build': 'compilación en el equipo',
  'snoozed': 'pospuesta',
  '{n}s': '{n}s',
  '{n}m': '{n}m',
  '{n}h': '{n}h',
  '{h}h {m}m': '{h}h {m}m',
  '<1m': '<1m',
  '+30 min': '+30 min',
  'Auto-stop warning': 'Aviso de detención automática',
  'No activity detected. Extend the timer or keep this machine awake.':
    'No se detecta actividad. Amplía el temporizador o mantén esta máquina activa.',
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
  // Browser sleep, inactive tab discard & laptop power (ADR 0033 Stage 2).
  'Sleep idle browser': 'Suspender navegador inactivo',
  'Closes the profile browser after its window is closed for the chosen time. Tabs restore next time; works on Direct VPS too.':
    'Cierra el navegador del perfil tras el tiempo elegido después de cerrar su ventana. Las pestañas se restauran al abrirlo de nuevo; también funciona en Direct VPS.',
  'Sleep browser after': 'Suspender navegador tras',
  'Unload inactive tabs': 'Descargar pestañas inactivas',
  'Unloads background tabs to save memory. Skips pinned, audible, and active call tabs; sleeping tabs show a subtle dashed ring.':
    'Descarga las pestañas en segundo plano para ahorrar memoria. Omite pestañas fijadas, con audio y llamadas activas; las suspendidas muestran un anillo discontinuo sutil.',
  'Unload tabs after': 'Descargar pestañas tras',
  'Power': 'Energía',
  'Shorter idle timeout on battery': 'Tiempo de inactividad más corto con batería',
  'Uses a shorter idle timeout for local machines when this computer runs on battery.':
    'Usa un tiempo de inactividad más corto para las máquinas locales cuando este equipo funciona con batería.',
  'Turn on Stop unused machines above to use a shorter battery timeout.':
    'Activa «Detener máquinas sin uso» arriba para usar un tiempo más corto con batería.',
  'Stop on battery after': 'Detener con batería tras',
  'Stop local machines on low battery': 'Detener máquinas locales con batería baja',
  'Stops local machines without Keep awake when unplugged; remote servers are never affected.':
    'Detiene las máquinas locales sin «Mantener activa» cuando está desconectado; los servidores remotos nunca se ven afectados.',
  'Below {n}%': 'Por debajo del {n}%',
  // Host resource pressure sidebar notice (ADR 0033 Stage 3).
  'High memory usage': 'Alto uso de memoria',
  'High CPU load': 'Alta carga de CPU',
  'High system load': 'Alta carga del sistema',
  'Only {free} free on this computer’s disk. Free up space or stop unused machines to avoid write errors.':
    'Solo quedan {free} libres en el disco de este equipo. Libera espacio o detén máquinas sin uso para evitar errores de escritura.',
  'This computer’s disk is nearly full. Free up space or stop unused machines to avoid write errors.':
    'El disco de este equipo está casi lleno. Libera espacio o detén máquinas sin uso para evitar errores de escritura.',
  'This computer is running low on memory. Stop a heavy machine to free RAM.':
    'Este equipo se está quedando sin memoria. Detén una máquina pesada para liberar RAM.',
  'This computer’s processor is under sustained heavy load. Stop a busy machine to restore responsiveness.':
    'El procesador de este equipo tiene una carga alta sostenida. Detén una máquina ocupada para recuperar fluidez.',
  'This computer is under heavy load ({free} free on disk). Stop an unused machine to relieve pressure.':
    'Este equipo tiene una carga alta ({free} libres en disco). Detén una máquina sin uso para aliviarla.',
  'This computer is under heavy system load. Stop an unused machine to relieve pressure.':
    'Este equipo tiene una carga alta del sistema. Detén una máquina sin uso para aliviarla.',
  'Dismiss notice': 'Ocultar aviso',
  'Until it clears': 'Hasta que pase',
  'For 1 hour': 'Durante 1 hora',
  'Until tomorrow': 'Hasta mañana',
}
