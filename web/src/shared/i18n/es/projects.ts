/* Spanish for a profile's projects (part of `../es.ts`). */
export const esProjects: Record<string, string> = {
  'Projects': 'Proyectos',
  '{n} project|{n} projects': '{n} proyecto|{n} proyectos',
  'Add project': 'Añadir proyecto',
  'Loading projects': 'Cargando proyectos',
  'No projects yet.': 'Aún no hay proyectos.',
  'Not syncing': 'Sin sincronizar',
  'Syncing {n}': 'Sincronizando {n}',
  'Synced': 'Sincronizado',
  '{count} conflict|{count} conflicts': '{count} conflicto|{count} conflictos',
  '{count} file|{count} files': '{count} archivo|{count} archivos',
  '{n} held back|{n} held back': '{n} retenido|{n} retenidos',
  '{n} not synced|{n} not synced': '{n} sin sincronizar|{n} sin sincronizar',
  'More for {name}': 'Más opciones para {name}',
  'Copy path {path}': 'Copiar ruta {path}',
  'Copied {path}': 'Copiada: {path}',
  'Show in Finder': 'Mostrar en Finder',
  'Remove…': 'Quitar…',
  'In the machine': 'En la máquina',
  'Ignored': 'Ignorados',
  'Build outputs and system files only': 'Solo artefactos de compilación y archivos del sistema',
  'Syncs while the machine runs.': 'Se sincroniza mientras la máquina está en ejecución.',
  'Both sides were edited: the newer version stays, the other is kept beside it.':
    'Se editaron ambos lados: permanece la versión más reciente y la otra se conserva junto a ella.',
  '{n} file held back|{n} files held back': '{n} archivo retenido|{n} archivos retenidos',
  '{n} to review|{n} to review': '{n} por revisar|{n} por revisar',
  '{n} file to review|{n} files to review': '{n} archivo por revisar|{n} archivos por revisar',
  'Review': 'Revisar',
  'The machine changed this file, and tools on this computer run it by themselves. It reaches this computer only if you accept this version.':
    'La máquina modificó este archivo y las herramientas de este equipo lo ejecutan automáticamente. Solo llegará a este equipo si aceptas esta versión.',
  'Loading the machine’s version': 'Cargando la versión de la máquina',
  'Accept': 'Aceptar',
  'Not text, or too long to show here: review it with anclav project diff.':
    'No es texto o es demasiado largo para mostrarlo aquí: revísalo con anclav project diff.',
  'The same as the file on this computer.': 'Igual que el archivo en este equipo.',
  '{n} path is not synced: unreadable, or a link out of the project.|{n} paths are not synced: unreadable, or links out of the project.':
    '{n} ruta no se sincroniza: no es legible o enlaza fuera del proyecto.|{n} rutas no se sincronizan: no son legibles o enlazan fuera del proyecto.',
  'The machine changed {n} file that comes from this computer only (editor settings): it was put back.|The machine changed {n} files that come from this computer only (editor settings): they were put back.':
    'La máquina modificó {n} archivo que proviene solo de este equipo (ajustes del editor): se restauró.|La máquina modificó {n} archivos que provienen solo de este equipo (ajustes del editor): se restauraron.',
  'Stop syncing «{name}»?': '¿Dejar de sincronizar «{name}»?',
  'Remove project': 'Quitar proyecto',
  'Nothing is deleted: the folder on this computer and ~/work/{name} in the machine stay as they are.':
    'No se borra nada: la carpeta en este equipo y ~/work/{name} en la máquina se quedan tal cual.',
  'Kept in sync with ~/work/{name} in the machine while it runs.':
    'Se mantiene sincronizado con ~/work/{name} en la máquina mientras está en ejecución.',
  'Name in the machine': 'Nombre en la máquina',
  'This name is visible inside the machine.': 'Este nombre es visible dentro de la máquina.',
  'Show all {n}': 'Mostrar los {n}',
  'Also skip': 'Omitir también',
  'Also skip…': 'Omitir también…',
  'Parent folder': 'Carpeta superior',
  'Show hidden folders': 'Mostrar carpetas ocultas',
  'Hide hidden folders': 'Ocultar carpetas ocultas',
  'Choose in Finder…': 'Elegir en Finder…',
  'Folder path or filter': 'Ruta de carpeta o filtro',
  'Quick folders': 'Carpetas rápidas',
  'Path breadcrumbs': 'Ruta de carpeta',
  'Loading folders': 'Cargando carpetas',
  'No folders match «{query}».': 'Ninguna carpeta coincide con «{query}».',
  'No subfolders here.': 'No hay subcarpetas aquí.',
  'Showing the first 500 folders. Type a path above to open another.':
    'Mostrando las primeras 500 carpetas. Escribe una ruta arriba para abrir otra.',
  'Names, *.ext or prefix*, separated by spaces. Build outputs and system files are skipped anyway.':
    'Nombres, *.ext o prefijo*, separados por espacios. Los artefactos de compilación y archivos del sistema se omiten de todas formas.',
  'The machine': 'La máquina',
  'The machine changed a file that tools on this computer run by themselves. It waits until you accept it.|The machine changed files that tools on this computer run by themselves. Each waits until you accept it.':
    'La máquina modificó un archivo que las herramientas de este equipo ejecutan automáticamente. Espera hasta que lo aceptes.|La máquina modificó archivos que las herramientas de este equipo ejecutan automáticamente. Cada uno espera hasta que lo aceptes.',
  "It names this computer's home folder, so it stays on this computer.|They name this computer's home folder, so they stay on this computer.":
    'Contiene la carpeta personal de este equipo, así que permanece en este equipo.|Contienen la carpeta personal de este equipo, así que permanecen en este equipo.',
  '{n} file kept in the machine|{n} files kept in the machine': '{n} archivo conservado en la máquina|{n} archivos conservados en la máquina',
  'The machine has its own version of a file only this computer gives (git settings, hooks): it is not taken.|The machine has its own versions of files only this computer gives (git settings, hooks): they are not taken.':
    'La máquina tiene su propia versión de un archivo que solo aporta este equipo (ajustes de git, hooks): no se toma.|La máquina tiene sus propias versiones de archivos que solo aporta este equipo (ajustes de git, hooks): no se toman.',
  'Host build bridge': 'Puente de compilación local',
  'Refresh build scripts': 'Actualizar scripts de compilación',
  'Run builds on this computer': 'Ejecutar compilaciones en este equipo',
  'Run Xcode and build tools on this computer in an offline sandbox or directly in synced projects.':
    'Ejecuta Xcode y herramientas de compilación en este equipo en un entorno aislado sin conexión o directamente en proyectos sincronizados.',
  'Copy command': 'Copiar comando',
  'Copied command': 'Comando copiado',
  'Changing this setting takes effect the next time the machine starts.':
    'El cambio en este ajuste surtirá efecto la próxima vez que inicie la máquina.',
  'Loading build script status': 'Cargando estado de los scripts de compilación',
  'Attach a project above to run sandboxed host builds.':
    'Conecta un proyecto arriba para ejecutar compilaciones aisladas en este equipo.',
  'No build scripts': 'Sin scripts de compilación',
  'Approved': 'Aprobado',
  'Approval required': 'Aprobación requerida',
  'Folder unreadable': 'Carpeta ilegible',
  'Approve': 'Aprobar',
  'Revoke': 'Revocar',
  '+{n} more': '+{n} más',
  'Restricted': 'Restringido',
  'Full': 'Completo',
  'Full mode runs cargo, swift, xcodebuild, xcrun, codesign, open, npm, and pnpm directly on this computer in your synced project folder without the offline sandbox or script approval. Commands have unrestricted access to this computer’s network, filesystem, and Keychain. Only enable it on trusted profiles.':
    'El modo completo ejecuta cargo, swift, xcodebuild, xcrun, codesign, open, npm y pnpm directamente en este equipo dentro de la carpeta sincronizada del proyecto sin el entorno aislado sin conexión ni aprobación de scripts. Los comandos tienen acceso sin restricciones a la red, el sistema de archivos y el Llavero de este equipo. Actívalo solo en perfiles de confianza.',
  'Transparent commands available inside the machine: xcodebuild, xcrun, swift, codesign, and open (plus cargo, npm, and pnpm via host-build). Commands run directly on this computer without the offline sandbox, with unrestricted access to this computer’s network, filesystem, and Keychain.':
    'Comandos transparentes disponibles dentro de la máquina: xcodebuild, xcrun, swift, codesign y open (además de cargo, npm y pnpm mediante host-build). Se ejecutan directamente en este equipo sin el entorno aislado sin conexión, con acceso sin restricciones a la red, el sistema de archivos y el Llavero de este equipo.',
  'Host build bridge changed to {mode}': 'Puente de compilación cambiado a {mode}',
  'Host build bridge changed to {mode}: applies after a restart':
    'Puente de compilación cambiado a {mode}: se aplica tras reiniciar',
  'Host access: Full': 'Acceso al host: completo',
  'Host access mode': 'Modo de acceso al host',
  'Enable full host access?': '¿Activar el acceso completo al host?',
  'Enable full access': 'Activar acceso completo',
}
