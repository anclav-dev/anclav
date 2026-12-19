/* Spanish for the guest image's download (`features/image/`, the
   `imageRelease` errors; part of `../es.ts`). */
export const esImage: Record<string, string> = {
  'The download was cancelled.': 'Se canceló la descarga.',
  'Download again': 'Descargar de nuevo',
  'Build locally': 'Compilar localmente',
  'Finish setup': 'Completar configuración',
  'The download was stopped; what arrived is kept for the next try.':
    'Se detuvo la descarga; lo recibido se conserva para el próximo intento.',
  'Downloaded straight from this computer, not through a profile’s exit.':
    'Se descarga directamente desde este equipo, no por la salida de un perfil.',
  'Updates': 'Actualizaciones',
  'Download {size}': 'Descargar {size}',
  'Check for updates': 'Buscar actualizaciones',
  // First-run setup checklist (`app/NoImageScreen.tsx`, `app/SetupChecklistRows.tsx`).
  'Set up anclav': 'Configurar anclav',
  'Set up once on this computer before starting your first private machine.':
    'Se configura una sola vez en este equipo antes de arrancar tu primera máquina privada.',
  'Checked automatically before installation. {direct}': 'Se verifica automáticamente antes de instalar. {direct}',
  'Retry checking for a release, or import a built image folder.':
    'Vuelve a comprobar si hay una versión publicada o importa una carpeta de imagen compilada.',
  'Unavailable': 'No disponible',
  'Manual import': 'Importación manual',
  'Downloading…': 'Descargando…',
  'Verifying…': 'Verificando…',
  'Installing…': 'Instalando…',
  'SSH hosts': 'Hosts SSH',
  'Lets external editors and terminal tools connect directly by profile name. Optional — change anytime in Settings.':
    'Permite que editores externos y herramientas de terminal se conecten directamente por nombre de perfil. Opcional: cámbialo cuando quieras en Ajustes.',
  'Import folder…': 'Importar carpeta…',
  'Import another folder…': 'Importar otra carpeta…',
  "No administrator password required · This computer's network settings are never modified.":
    'No requiere contraseña de administrador · Nunca se modifican los ajustes de red de este equipo.',
  // Camoufox browser release checker.
  'Checks GitHub Releases directly from this computer.': 'Comprueba GitHub Releases directamente desde este equipo.',
  'Up to date · {version}': 'Actualizado · {version}',
  'Update available': 'Actualización disponible',
  'View changelog': 'Ver cambios',
  'Current {current}': 'Actual {current}',
  'Latest': 'Última',
  'Pre-release': 'Pre-lanzamiento',
  'Published {date}': 'Publicado {date}',
  'No release notes provided.': 'No se incluyeron notas de la versión.',
  'A Linux arm64 asset is not attached to this release yet.': 'Esta versión aún no incluye un binario para Linux arm64.',
  'Check image update': 'Buscar actualización de imagen',
  'GitHub Releases rate limit reached. Try again in a few minutes.':
    'Se alcanzó el límite de peticiones de GitHub Releases. Inténtalo en unos minutos.',
  'A proxy or filter on this network blocked the request to GitHub Releases.':
    'Un proxy o un filtro de esta red bloqueó la solicitud a GitHub Releases.',
  'A proxy or security software on this network intercepts secure connections, so GitHub Releases could not be verified.':
    'Un proxy o un programa de seguridad de esta red intercepta las conexiones seguras, así que no se pudo verificar GitHub Releases.',
  'This computer finds its proxy through an automatic configuration, which anclav does not use. In Terminal, run: launchctl setenv ANCLAV_HOST_PROXY http://<proxy>:<port> with the address of your proxy, then quit and reopen anclav.':
    'Este equipo obtiene su proxy mediante una configuración automática que anclav no usa. En Terminal, ejecuta: launchctl setenv ANCLAV_HOST_PROXY http://<proxy>:<port> con la dirección de tu proxy y luego cierra y vuelve a abrir anclav.',
  'Checking GitHub Releases timed out. Try again later.':
    'Se agotó el tiempo de espera al consultar GitHub Releases. Inténtalo más tarde.',
  'Could not reach GitHub Releases from this computer. Check your internet connection.':
    'No se pudo contactar con GitHub Releases desde este equipo. Comprueba tu conexión a internet.',
  'GitHub Releases returned an unreadable response.':
    'GitHub Releases devolvió una respuesta ilegible.',
  'Download & install': 'Descargar e instalar',
  'Downloads directly from GitHub Releases on this computer, not through a profile’s exit.':
    'Se descarga directamente desde GitHub Releases en este equipo, sin pasar por la salida de un perfil.',
  'Download VM runtime': 'Descargar entorno de VM',
  'Install local runtime': 'Instalar entorno local',
  'VM runtime': 'Entorno de VM',
  'Local VM runtime ready': 'Entorno de VM local listo',
  'VM runtime installed and verified. You are ready to start.': 'Entorno de VM instalado y verificado. Todo está listo para empezar.',
  'VM runtime download': 'Descarga del entorno de VM',
  'A ready VM runtime is already on this computer ({path}). Install it in one click without downloading.': 'Ya hay un entorno de VM listo en este equipo ({path}). Instálalo en un clic sin descargar.',
  'Looking for the VM runtime…': 'Buscando el entorno de VM…',
  'The published VM runtime is for another version of anclav. Update the app, import a folder, or build it locally.': 'El entorno de VM publicado es para otra versión de anclav. Actualiza la app, importa una carpeta o compílalo localmente.',
  'No VM runtime is published yet. Import an existing runtime folder or build it locally.': 'Aún no hay ningún entorno de VM publicado. Importa una carpeta existente o compílalo localmente.',
  'VM runtime imported': 'Entorno de VM importado',
  'A newer VM runtime is published. {direct}': 'Hay un nuevo entorno de VM publicado. {direct}',
  'The VM runtime is up to date.': 'El entorno de VM está actualizado.',
  'No VM runtime is published yet: build it yourself and import it.': 'Aún no hay ningún entorno de VM publicado: compílalo tú mismo e impórtalo.',
  'The published VM runtime is for another version of anclav: update the app.': 'El entorno de VM publicado es para otra versión de anclav: actualiza la app.',
  'Newer VM runtimes are downloaded from this computer and checked before use.': 'Los entornos de VM nuevos se descargan desde este equipo y se verifican antes de usarlos.',
  'Downloading the VM runtime… {done} of {total}': 'Descargando el entorno de VM… {done} de {total}',
  'Checking the VM runtime…': 'Verificando el entorno de VM…',
  'Installing the VM runtime…': 'Instalando el entorno de VM…',
  'VM runtime installed': 'Entorno de VM instalado',
  'Your VM runtime is outdated. Update it before starting a machine.': 'Tu entorno de VM está desactualizado. Actualízalo antes de iniciar una máquina.',
  'No VM runtime installed yet. Finish setup before starting a machine.': 'Aún no hay un entorno de VM instalado. Completa la configuración antes de iniciar una máquina.',
  'Runtime': 'Entorno',
  'Every machine boots this VM runtime; its disk keeps what you install.': 'Cada máquina arranca este entorno de VM; su disco conserva lo que instales.',
  'No VM runtime yet': 'Aún no hay entorno de VM',
  'Machines need one to start: import the folder of a built VM runtime.': 'Las máquinas lo necesitan para arrancar: importa la carpeta de un entorno de VM compilado.',
  'Browser {version} is installed and will be used the next time a machine starts.': 'Navegador {version} instalado; se usará la próxima vez que inicie una máquina.',
  'Browser {version} is downloaded and will be used once a VM runtime with the Browser component is installed.': 'Navegador {version} descargado; se usará cuando instales un entorno de VM con el componente de navegador.',
  'Browser download': 'Descarga del Navegador',
  'No newer signed VM runtime is published yet. Build or import an updated runtime when ready.': 'Aún no hay un entorno de VM firmado más reciente. Compila o importa uno actualizado cuando esté listo.',
  'Browser updates are delivered inside signed VM runtimes. Checks GitHub Releases directly from this computer.': 'Las actualizaciones del navegador se entregan en entornos de VM firmados. Comprueba GitHub Releases directamente desde este equipo.',
  'The browser download was cancelled.': 'Se canceló la descarga del Navegador.',
  'No Browser component in the current VM runtime.': 'El entorno de VM actual no incluye el componente de navegador.',
  'Installing Browser {version}…': 'Instalando Navegador {version}…',
  'Downloading Browser {version}… {done} of {total}': 'Descargando Navegador {version}… {done} de {total}',
  'Downloading Browser {version}…': 'Descargando Navegador {version}…',
  'Create first profile': 'Crear primer perfil',
  'Automatic updates': 'Actualizaciones automáticas',
  'Check for app and system image updates on startup; download signed app updates in the background.':
    'Comprobar actualizaciones de la aplicación y de la imagen del sistema al iniciar; descargar actualizaciones firmadas de la aplicación en segundo plano.',
  'System image': 'Imagen del sistema',
  'System image is up to date': 'La imagen del sistema está actualizada',
  'New system image ready ({size}). Restart profiles after downloading to apply.':
    'Nueva imagen del sistema lista ({size}). Reinicia los perfiles tras descargarla para aplicarla.',
  'New system image ready. Restart profiles after downloading to apply.':
    'Nueva imagen del sistema lista. Reinicia los perfiles tras descargarla para aplicarla.',
  'Not installed locally': 'No instalada localmente',
  'System image update': 'Actualización de imagen del sistema',
  'Restart a profile after updating to apply the new image. Your files, cookies, and settings stay intact.':
    'Reinicia un perfil después de actualizar para aplicar la nueva imagen. Tus archivos, cookies y ajustes se mantienen intactos.',
  'Download image': 'Descargar imagen',
  'Downloading image': 'Descargando imagen',
  'Verifying image…': 'Verificando imagen…',
  'Installing image…': 'Instalando imagen…',
  'Image update failed': 'Error al actualizar la imagen',
  'System image updated. Restart a profile to apply it.':
    'Imagen del sistema actualizada. Reinicia un perfil para aplicarla.',

  // Profile system image update banner.
  'Update image': 'Actualizar imagen',
  'A newer system image is available': 'Hay una imagen del sistema más reciente disponible',
  'Downloading system image ({pct}%)': 'Descargando imagen del sistema ({pct}%)',
  'The update installs in the background. Restart running machines afterward to apply it.': 'La actualización se instala en segundo plano. Reinicia después las máquinas en ejecución para aplicarla.',
  'Download the latest VM runtime image, then restart this machine to apply it.': 'Descarga la última imagen del entorno de VM y luego reinicia esta máquina para aplicarla.',
}
