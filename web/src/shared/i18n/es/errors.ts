/* Spanish for the core's failures (`shared/core-errors.ts`; part of `../es.ts`). */
export const esErrors: Record<string, string> = {
  'Something went wrong.': 'Algo salió mal.',
  'Something went wrong inside the app.': 'Algo salió mal dentro de la aplicación.',
  'This profile is not there any more.': 'Este perfil ya no existe.',
  'A profile named «{name}» exists already.': 'Ya existe un perfil llamado «{name}».',
  'Give the profile a name.': 'Dale un nombre al perfil.',
  'A profile name is at most {max} characters.': 'El nombre de perfil puede tener como máximo {max} caracteres.',
  'A profile name cannot hold line breaks or other control characters.':
    'El nombre de perfil no puede contener saltos de línea ni otros caracteres de control.',
  'Up to 63 lowercase letters, digits and «-», not first or last.':
    'Hasta 63 letras minúsculas, dígitos y «-», sin empezar ni terminar por «-».',
  'Up to 32 lowercase letters, digits, «-» and «_», starting with a letter.':
    'Hasta 32 letras minúsculas, dígitos, «-» y «_», empezando por una letra.',
  '«{name}» is a system account: choose another name.': '«{name}» es una cuenta del sistema: elige otro nombre.',
  'Not a time zone, such as Europe/Berlin or UTC.': 'No es una zona horaria válida, como Europe/Berlin o UTC.',
  'Not a language setting, such as en_US.UTF-8.': 'No es una configuración de idioma válida, como en_US.UTF-8.',
  'Cores must be between 1 and {max}.': 'Los núcleos deben estar entre 1 y {max}.',
  'Memory must be between {min} and {max}.': 'La memoria debe estar entre {min} y {max}.',
  'The disk must be between {min} and {max}.': 'El disco debe estar entre {min} y {max}.',
  'The disk is {have} and cannot shrink to {want}: what was written to it stays.':
    'El disco es de {have} y no puede reducirse a {want}: lo escrito en él permanece.',
  'This CPU model is not in the list.': 'Este modelo de CPU no está en la lista.',
  'Implementer 0x61 is Apple: the machine would show who made this computer.':
    'El fabricante 0x61 es Apple: la máquina revelaría quién fabricó este equipo.',
  'The machine is running: stop it first.': 'La máquina está en ejecución: detenla primero.',
  'The machine is stopped: start it first.': 'La máquina está detenida: iníciala primero.',
  'The machine did not answer in time.': 'La máquina no respondió a tiempo.',
  'The machine is already starting or stopping.': 'La máquina ya está arrancando o deteniéndose.',
  'The machine takes this change only when it starts again. Nothing was changed.': 'La máquina aplica este cambio solo al volver a iniciarse. No se cambió nada.',
  'The machine was started by an older version of anclav: it can do this once it starts again (on a server, once its server part is updated in Settings → Integrations → Remote servers).':
    'La máquina la inició una versión anterior de anclav: podrá hacerlo cuando vuelva a arrancar (en un servidor, cuando su parte de servidor esté actualizada en Ajustes → Integraciones → Servidores remotos).',
  'This machine was started by an older version of anclav. Restart it to open the browser.':
    'Esta máquina fue iniciada por una versión anterior de anclav. Reiníciala para abrir el navegador.',
  'The browser is not installed in this profile: install it in its Browser tab.':
    'El navegador no está instalado en este perfil: instálalo en su pestaña Navegador.',
  'The machine started without the browser: restart it to use the browser.':
    'La máquina arrancó sin navegador: reiníciala para usar el navegador.',
  'The part of anclav that runs machines is missing ({path}). Install anclav again.':
    'Falta el componente de anclav que ejecuta máquinas ({path}). Reinstala anclav.',
  'A part of anclav that ssh needs is missing ({path}). Install anclav again.':
    'Falta un componente de anclav necesario para ssh ({path}). Reinstala anclav.',
  'The machine did not start.': 'La máquina no pudo arrancar.',
  'The last sync of {projects} did not finish: its newest changes are only on the machine’s disk. Start and stop the machine to sync them.':
    'La última sincronización de {projects} no terminó: sus cambios más recientes solo están en el disco de la máquina. Inicia y detén la máquina para sincronizarlos.',
  'anclav cannot tell whether this profile’s last project sync finished: its disk is encrypted and locked. Start the machine and stop it to sync, then delete it. To delete it anyway, run «anclav rm {id} --force» in a terminal: changes not yet synced to this computer are lost.':
    'anclav no puede saber si terminó la última sincronización de proyectos de este perfil: su disco está cifrado y bloqueado. Inicia la máquina y detenla para sincronizar y luego elimínalo. Para eliminarlo de todos modos, ejecuta «anclav rm {id} --force» en una terminal: se pierden los cambios que aún no se sincronizaron con este equipo.',
  'This data was changed by a newer anclav (data format {format}; this one knows up to {own}), so nothing was changed. Update anclav. To go back to this version on purpose, run «anclav doctor --downgrade-data» in a terminal: what only the newer version knows is then lost.':
    'Una versión más reciente de anclav cambió estos datos (formato de datos {format}; esta conoce hasta {own}), así que no se cambió nada. Actualiza anclav. Para volver a esta versión a propósito, ejecuta «anclav doctor --downgrade-data» en una terminal: se perderá lo que solo conoce la versión más reciente.',
  'anclav cannot read its settings file ({file}), so machines are not started and their routes are not checked. Fix the file (a copy is kept beside it), or update anclav if a newer version wrote it. Removing it instead turns the global entry hop and every other setting back to the defaults.':
    'anclav no puede leer su archivo de ajustes ({file}), así que no inicia máquinas ni comprueba sus rutas. Corrige el archivo (se guardó una copia a su lado) o actualiza anclav si lo escribió una versión más reciente. Si en cambio lo eliminas, el salto de entrada global y todos los demás ajustes vuelven a sus valores predeterminados.',
  'Another anclav is moving your secrets or changing how they are kept. Try again when it finishes.':
    'Otro proceso de anclav está moviendo tus secretos o cambiando cómo se guardan. Vuelve a intentarlo cuando termine.',
  'Some profile folders cannot be read ({folders}), so nothing was removed.':
    'No se pueden leer algunas carpetas de perfiles ({folders}), así que no se eliminó nada.',
  'There is no project «{name}» any more.': 'El proyecto «{name}» ya no existe.',
  'A project name is 1–64 letters, digits, «.», «_» or «-», not starting with «.».':
    'Un nombre de proyecto tiene 1–64 letras, dígitos, «.», «_» o «-», sin empezar por «.».',
  'The project’s folder must be a full path.': 'La carpeta del proyecto debe ser una ruta completa.',
  '«{path}» is not there any more.': '«{path}» ya no existe.',
  '«{path}» is not a folder.': '«{path}» no es una carpeta.',
  'A name to skip is a name, *.ext or prefix*, without «/».': 'Un nombre a omitir debe ser un nombre, *.ext o prefijo*, sin «/».',
  'The profile has a project named «{name}» already.': 'El perfil ya tiene un proyecto llamado «{name}».',
  '{folder} is inside the folder of project «{project}», or holds it.':
    '{folder} está dentro de la carpeta del proyecto «{project}» o la contiene.',
  '{folder} holds your whole home folder: choose a folder inside it.':
    '{folder} contiene toda tu carpeta personal: elige una carpeta dentro de ella.',
  'A project cannot be inside anclav’s own data or hold it.':
    'Un proyecto no puede estar dentro de los datos propios de anclav ni contenerlos.',
  '{folder} holds keys or the system’s data: choose another folder.':
    '{folder} contiene claves o datos del sistema: elige otra carpeta.',
  'Choose the folder again.': 'Vuelve a elegir la carpeta.',
  '«{path}» is not a file of the project.': '«{path}» no es un archivo del proyecto.',
  'Finder could not show it.': 'Finder no pudo mostrarlo.',
  'File Explorer could not show it.': 'El Explorador de archivos no pudo mostrarlo.',
  'The file manager could not show it.': 'El gestor de archivos no pudo mostrarlo.',
  'No «*.» needed: {host} blocks every name under it already.': 'No hace falta «*.»: {host} ya bloquea todos los nombres bajo él.',
  'Type a host name of two parts or more, such as telemetry.example.com.':
    'Escribe un nombre de host de dos o más partes, como telemetry.example.com.',
  '{host} is too broad to block: it is a public suffix or holds a coding tool’s own service. Name the telemetry host itself.':
    '{host} es demasiado amplio para bloquearlo: es un sufijo público o aloja un servicio propio de una herramienta. Indica el host de telemetría exacto.',
  'An environment variable is NAME=value in plain characters.':
    'Una variable de entorno debe tener el formato NOMBRE=valor con caracteres simples.',
  '{host} is blocked by the {preset} preset: turn the preset off to allow it.':
    '{host} está bloqueado por el preajuste {preset}: desactívalo para permitirlo.',
  '{host} is not on the block list.': '{host} no está en la lista de bloqueo.',
  'Type the proxy’s address as host:port.': 'Escribe la dirección del proxy como host:puerto.',
  'The proxy’s host must be a host name or an IP address.': 'El host del proxy debe ser un nombre de host o una dirección IP.',
  'The proxy’s port must be between 1 and 65535.': 'El puerto del proxy debe estar entre 1 y 65535.',
  'The user and password must be 1–255 characters without control characters.':
    'El usuario y la contraseña deben tener entre 1 y 255 caracteres sin caracteres de control.',
  'Type the password for this user.': 'Escribe la contraseña para este usuario.',
  'Paste a proxy line: there is nothing to read.': 'Pega una línea de proxy: no hay nada que leer.',
  'Paste one line: the text has several.': 'Pega una sola línea: el texto tiene varias.',
  'The proxy type must be http://, socks5://, socks5h:// or socks://.':
    'El tipo de proxy debe ser http://, socks5://, socks5h:// o socks://.',
  'https:// proxies are not supported: use http:// or socks5://.':
    'Los proxies https:// no son compatibles: usa http:// o socks5://.',
  'The line has no port: add it as host:port.': 'La línea no tiene puerto: añádelo como host:puerto.',
  'A % in the user or password needs two hex digits after it; a % itself is %25.':
    'Un % en el usuario o la contraseña requiere dos dígitos hexadecimales detrás; un % literal se escribe %25.',
  'The line is not like host:port, user:pass@host:port or host:port:user:pass.':
    'La línea no coincide con host:puerto, usuario:contraseña@host:puerto ni host:puerto:usuario:contraseña.',
  'The password was given twice.': 'La contraseña se especificó dos veces.',
  'The exit’s password or keys are missing from the secret store: set the exit again.':
    'Faltan la contraseña o las claves de la salida en el almacén de secretos: configura la salida de nuevo.',
  'This WireGuard file cannot be used: {problem}': 'Este archivo WireGuard no se puede usar: {problem}',
  'This screen size is not one the browser offers.': 'Este tamaño de pantalla no está entre los que ofrece el navegador.',
  'A page to open must be an http or https address.': 'La página a abrir debe ser una dirección http o https.',
  'The browser’s screen is closed.': 'La pantalla del navegador está cerrada.',
  'An API key is 8–512 letters, digits and «_ - . : /», on one line.':
    'Una clave de API tiene entre 8 y 512 letras, dígitos y «_ - . : /», en una sola línea.',
  '{harness} reads no API key: it can only sign in.': '{harness} no usa clave de API: solo permite iniciar sesión.',
  '{harness} is not installed in this profile.': '{harness} no está instalado en este perfil.',
  'The terminal has ended.': 'La terminal ha finalizado.',
  'Terminal did not open.': 'La terminal no se abrió.',
  'The clipboard could not be read.': 'No se pudo leer el portapapeles.',
  'Keep the log at least a day.': 'Conserva el registro al menos un día.',
  'The machine has no way out to the network.': 'La máquina no tiene salida a la red.',
  'The machine could not be set up.': 'No se pudo preparar la máquina.',
  'The machine’s network stopped: nothing it sends gets out. Restart the machine.':
    'La red de la máquina se detuvo: nada de lo que envía sale. Reinicia la máquina.',
  'The part of anclav that runs the machine stopped unexpectedly. Restart the machine.':
    'El componente de anclav que ejecuta la máquina se detuvo inesperadamente. Reinicia la máquina.',
  'The system in the machine did not answer as it started. Restart the machine.':
    'El sistema dentro de la máquina no respondió al arrancar. Reinicia la máquina.',
  'The system in the machine could not start what anclav needs. Restart the machine.':
    'El sistema dentro de la máquina no pudo iniciar lo que anclav necesita. Reinicia la máquina.',
  'The machine stopped as it started.': 'La máquina se detuvo al arrancar.',
  'anclav could not read how this machine stands.': 'anclav no pudo comprobar el estado de esta máquina.',
  'The project is larger than its limit of {limit} GB.': 'El proyecto supera su límite de {limit} GB.',
  'This computer’s disk is nearly full: the sync waits for space.':
    'El disco de este equipo está casi lleno: la sincronización espera espacio libre.',
  '«{path}» changed differently on both sides: settle it with git on one side.':
    '«{path}» cambió de forma distinta en ambos lados: resuélvelo con git en uno de los lados.',
  'The sync cannot reach the machine; it tries again.': 'La sincronización no puede contactar con la máquina; volverá a intentarlo.',
  'The sync with the machine broke off; it tries again.': 'La sincronización con la máquina se interrumpió; volverá a intentarlo.',
  'The sync stopped working. Restart the machine.': 'La sincronización dejó de funcionar. Reinicia la máquina.',
  'The project folder on this computer is missing or empty: nothing is synced, and nothing in the machine is deleted, until it is back.':
    'La carpeta del proyecto en este equipo no está o está vacía: no se sincroniza nada ni se borra nada en la máquina hasta que vuelva.',
  'Another folder, without most of the project’s files, is where the project folder was on this computer: nothing is synced, and nothing in the machine is deleted, until the project folder is back.':
    'Donde estaba la carpeta del proyecto en este equipo hay otra carpeta, sin la mayoría de los archivos del proyecto: no se sincroniza nada ni se borra nada en la máquina hasta que vuelva la carpeta del proyecto.',
  '«{path}» from this computer is not in the machine yet, so the git objects it replaces are kept there until it is.':
    '«{path}» de este equipo aún no está en la máquina, así que los objetos de git que sustituye se quedan allí hasta que llegue.',
  '«{path}» from the machine is not on this computer yet, so the git objects it replaces are kept here until it is.':
    '«{path}» de la máquina aún no está en este equipo, así que los objetos de git que sustituye se quedan aquí hasta que llegue.',
  '{n} file deleted on this computer is not deleted in the machine yet: so much at once may be a folder not fully there. If it stays deleted for 10 minutes, the machine follows.|{n} files deleted on this computer are not deleted in the machine yet: so many at once may be a folder not fully there. If they stay deleted for 10 minutes, the machine follows.':
    '{n} archivo borrado en este equipo aún no se borró en la máquina: tanto a la vez puede ser una carpeta que no se ve entera. Si sigue borrado 10 minutos, la máquina hará lo mismo.|{n} archivos borrados en este equipo aún no se borraron en la máquina: tantos a la vez pueden ser una carpeta que no se ve entera. Si siguen borrados 10 minutos, la máquina hará lo mismo.',
  '{n} file the machine deleted is not deleted on this computer yet: so much at once may be a project being cloned again. If it stays deleted for 10 minutes, this computer follows, keeping a copy in the project’s recovery folder.|{n} files the machine deleted are not deleted on this computer yet: so many at once may be a project being cloned again. If they stay deleted for 10 minutes, this computer follows, keeping copies in the project’s recovery folder.':
    '{n} archivo que borró la máquina aún no se borró en este equipo: tanto a la vez puede ser un proyecto que se clona de nuevo. Si sigue borrado 10 minutos, este equipo hará lo mismo y guardará una copia en la carpeta de recuperación del proyecto.|{n} archivos que borró la máquina aún no se borraron en este equipo: tantos a la vez pueden ser un proyecto que se clona de nuevo. Si siguen borrados 10 minutos, este equipo hará lo mismo y guardará copias en la carpeta de recuperación del proyecto.',
  '«{path}» could not be synced: the machine’s disk is full. It is tried again later.':
    '«{path}» no se pudo sincronizar: el disco de la máquina está lleno. Se volverá a intentar más tarde.',
  '«{path}» could not be synced: this computer’s disk is full. It is tried again later.':
    '«{path}» no se pudo sincronizar: el disco de este equipo está lleno. Se volverá a intentar más tarde.',
  '«{path}» could not be synced: its name is too long for the machine. Rename it on this computer.':
    '«{path}» no se pudo sincronizar: su nombre es demasiado largo para la máquina. Cámbiale el nombre en este equipo.',
  '«{path}» could not be synced: its name is too long for this computer. Rename it in the machine.':
    '«{path}» no se pudo sincronizar: su nombre es demasiado largo para este equipo. Cámbiale el nombre en la máquina.',
  '«{path}» could not be synced: the machine may not write there.':
    '«{path}» no se pudo sincronizar: la máquina no puede escribir ahí.',
  '«{path}» could not be synced: this computer does not allow writing there.':
    '«{path}» no se pudo sincronizar: este equipo no permite escribir ahí.',
  '«{path}» was not deleted or replaced on this computer: the copies kept of what the machine changed in the last day are full. Look at them in the project’s recovery folder.':
    '«{path}» no se borró ni se sustituyó en este equipo: las copias de lo que la máquina cambió en el último día están llenas. Revísalas en la carpeta de recuperación del proyecto.',
  '«{path}» was not deleted or replaced on this computer: it is larger than the copies kept of what the machine changes may be, so it could not be kept. If that is what you meant, delete or replace it on this computer yourself.':
    '«{path}» no se borró ni se sustituyó en este equipo: es más grande de lo que pueden ocupar las copias de lo que cambia la máquina, así que no se pudo guardar. Si es lo que querías, bórralo o sustitúyelo tú en este equipo.',
  '«{path}» could not be synced; it is tried again later.':
    '«{path}» no se pudo sincronizar; se volverá a intentar más tarde.',
  'Your account on this computer could not be read, so nothing is synced.':
    'No se pudo leer tu cuenta en este equipo, así que no se sincroniza nada.',
  'A name is 1–32 lower-case letters, digits and «-», starting with a letter.':
    'El nombre debe tener entre 1 y 32 letras minúsculas, dígitos y «-», empezando por una letra.',
  'The address must be https, without a login, query or fragment.': 'La dirección debe ser https, sin credenciales, consulta ni fragmento.',
  'This address is on this computer or its network: choose that place.':
    'Esta dirección está en este equipo o en su red: elige esa ubicación.',
  'Plain http only to a server on this computer or in its network, with its port.':
    'HTTP sin cifrar solo para servidores en este equipo o en su red, indicando su puerto.',
  'The address is not where the chosen place says.': 'La dirección no coincide con la ubicación elegida.',
  'A model id is letters, digits and «. _ : / @ + -».': 'Un ID de modelo puede llevar letras, dígitos y «. _ : / @ + -».',
  'Too many models for one endpoint.': 'Demasiados modelos para un mismo endpoint.',
  'Too many endpoints in this profile.': 'Demasiados endpoints en este perfil.',
  'The profile already has an endpoint with this name.': 'El perfil ya tiene un endpoint con este nombre.',
  'Another server of this computer or its network uses this port.': 'Otro servidor de este equipo o de su red ya usa este puerto.',
  'Claude Code speaks only the Anthropic API.': 'Claude Code solo funciona con la API de Anthropic.',
  'A header name uses letters, digits and «-»; its value must be plain ASCII.': 'El nombre del encabezado usa letras, dígitos y «-»; su valor debe ser ASCII plano.',
  'Too many custom headers for one endpoint.': 'Demasiados encabezados personalizados para un solo punto final.',
  'The endpoint answered with something that is not a model list.': 'El endpoint devolvió una respuesta que no es una lista de modelos.',
  'No such endpoint.': 'Ese endpoint no existe.',
  'Claude Code uses this endpoint: switch it to Anthropic first.':
    'Claude Code está usando este endpoint: cámbialo primero a Anthropic.',
  'A name is capital letters, digits and «_», starting with a letter.':
    'El nombre debe llevar letras mayúsculas, dígitos y «_», empezando por una letra.',
  'This variable belongs to the system: choose another name.': 'Esta variable pertenece al sistema: elige otro nombre.',
  'This variable is set by a provider’s or an endpoint’s key.': 'Esta variable la define la clave de un proveedor o de un endpoint.',
  'A value is visible characters on one line, without spaces.': 'El valor debe contener caracteres visibles en una sola línea, sin espacios.',
  'This folder is not there any more.': 'Esta carpeta ya no existe.',
  'A folder named «{name}» exists already.': 'Ya existe una carpeta llamada «{name}».',
  'Give the folder a name.': 'Dale un nombre a la carpeta.',
  'A folder name is at most {max} characters.': 'El nombre de carpeta puede tener como máximo {max} caracteres.',
  'A folder name cannot hold line breaks or other control characters.':
    'El nombre de carpeta no puede contener saltos de línea ni otros caracteres de control.',
  'Choose one of the folder colours.': 'Elige uno de los colores de carpeta.',
  'You can keep at most {max} folders.': 'Puedes tener como máximo {max} carpetas.',
  'This template is not there any more.': 'Esta plantilla ya no existe.',
  'A template named «{name}» exists already.': 'Ya existe una plantilla llamada «{name}».',
  'Give the template a name.': 'Dale un nombre a la plantilla.',
  'A template name is at most {max} characters.': 'El nombre de plantilla puede tener como máximo {max} caracteres.',
  'A template name cannot hold line breaks or other control characters.':
    'El nombre de plantilla no puede contener saltos de línea ni otros caracteres de control.',
  'You can keep at most {max} templates.': 'Puedes guardar como máximo {max} plantillas.',
  'The pinned IP must be a valid IPv4 or IPv6 address.': 'La IP fijada debe ser una dirección IPv4 o IPv6 válida.',
  'The pinned country must be a two-letter country code.': 'El país fijado debe ser un código de país de dos letras.',
  'The computer bridge trust digest must be 64 lowercase hexadecimal characters.': 'El resumen de confianza del puente al equipo debe tener 64 caracteres hexadecimales en minúsculas.',
  'Build scripts changed since the last scan. Review the updated scripts and approve again.': 'Los scripts de compilación cambiaron desde el último análisis. Revisa los scripts actualizados y apruébalos de nuevo.',
  '«{tool}» is not a program name.': '«{tool}» no es un nombre de programa.',
  'The target address must be an http or https address.': 'La dirección de destino debe ser una dirección http o https.',
  'Too many cookies in the session transfer.': 'Demasiadas cookies en la transferencia de sesión.',
  'The session transfer payload is too large.': 'El tamaño de la transferencia de sesión es demasiado grande.',
  'The session transfer contains an invalid cookie.': 'La transferencia de sesión contiene una cookie no válida.',
  'The profile’s browser did not close in time for cookie import.': 'El navegador del perfil no se cerró a tiempo para importar las cookies.',
  'A Chrome extension ID must be 32 lowercase letters from a to p.': 'El ID de extensión de Chrome debe tener 32 letras minúsculas de la a a la p.',
  'A Firefox add-on ID must be name@domain or a UUID in curly braces.': 'El ID del complemento de Firefox debe tener formato name@domain o un UUID entre llaves.',
  'A WireGuard exit cannot be chained over a TCP entry hop.': 'Una salida WireGuard no puede encadenarse sobre un salto de entrada TCP.',
  'A WireGuard exit cannot be chained over a WireGuard entry hop.': 'Una salida WireGuard no puede encadenarse sobre un salto de entrada WireGuard.',
  'An SSH server entry hop is not available for remote profiles.': 'El salto de entrada por servidor SSH no está disponible para perfiles remotos.',
  'A server identifier must be 16 lowercase hexadecimal characters.':
    'El identificador del servidor debe tener 16 caracteres hexadecimales en minúsculas.',
  'The SSH public key must be a single line starting with ssh-ed25519.':
    'La clave pública SSH debe ser una sola línea que comience por ssh-ed25519.',
  'Could not prepare «{name}» for the server part.':
    'No se pudo preparar «{name}» para instalar el componente de servidor.',
  'Could not upload the server part to «{name}».':
    'No se pudo subir el componente de servidor a «{name}».',
  'Could not unpack the server part on «{name}».':
    'No se pudo descomprimir el componente de servidor en «{name}».',
  'Could not install the server part on «{name}».':
    'No se pudo instalar el componente de servidor en «{name}».',
  'Could not remove the server part from «{name}».':
    'No se pudo eliminar el componente de servidor de «{name}».',
  'Could not create the anclav user on «{name}».':
    'No se pudo crear el usuario anclav en «{name}».',
  'The project contains a symlink pointing outside the project folder. Remove or replace it, then try again.':
    'El proyecto contiene un enlace simbólico que apunta fuera de la carpeta del proyecto. Elimínalo o reemplázalo e inténtalo de nuevo.',
  'The project contains a hard-linked file, which cannot be approved for the computer bridge. Replace it with a regular copy, then try again.':
    'El proyecto contiene un archivo con enlace duro que no se puede aprobar para el puente al equipo. Reemplázalo por una copia normal e inténtalo de nuevo.',
  'The project contains a special file such as a socket or device node. Remove it from the project folder, then try again.':
    'El proyecto contiene un archivo especial, como un socket o un nodo de dispositivo. Elimínalo de la carpeta del proyecto e inténtalo de nuevo.',
  'The project folder path is not valid for the computer bridge. Re-add the project folder and try again.':
    'La ruta de la carpeta del proyecto no es válida para el puente al equipo. Vuelve a añadir la carpeta del proyecto e inténtalo de nuevo.',
  'The project’s build scripts could not be read. Check that the project folder exists and is accessible, then try again.':
    'No se pudieron leer los scripts de compilación del proyecto. Comprueba que la carpeta del proyecto existe y es accesible e inténtalo de nuevo.',
  'This external app is not supported.': 'Esta aplicación externa no es compatible.',
  '{name} is not installed on this computer.': '{name} no está instalada en este equipo.',
  'The folder path inside the machine is not valid.': 'La ruta de la carpeta dentro de la máquina no es válida.',
  'Move anclav.app to Applications before connecting external apps over SSH.':
    'Mueve anclav.app a la carpeta Aplicaciones antes de conectar aplicaciones externas por SSH.',
  'Move the anclav AppImage to a folder of your own before connecting other apps.':
    'Mueve el AppImage de anclav a una carpeta tuya antes de conectar otras aplicaciones.',
  'Start anclav from its AppImage file before connecting other apps.':
    'Inicia anclav desde su archivo AppImage antes de conectar otras aplicaciones.',
  'anclav could not write its launcher in its data folder. Make sure the folder can be written, then restart anclav.':
    'anclav no pudo escribir su lanzador en su carpeta de datos. Comprueba que se puede escribir en la carpeta y luego reinicia anclav.',
  'Could not open {name}.': 'No se pudo abrir {name}.',
  'Could not open the external app.': 'No se pudo abrir la aplicación externa.',
  'A Hardware ID is a 32-bit hex value whose architecture digit is f, such as 0x413fd0c1.': 'Un ID de hardware es un valor hexadecimal de 32 bits cuyo dígito de arquitectura es f, como 0x413fd0c1.',
  'There is no VM runtime yet: import one in Settings → Machines.': 'Aún no hay ningún entorno de VM: importa uno en Configuración → Máquinas.',
  'The VM runtime was built for another version of anclav: import the new one in Settings → Machines.': 'El entorno de VM se compiló para otra versión de anclav: importa el nuevo en Configuración → Máquinas.',
  'This machine’s VM runtime has no Browser component: import the new VM runtime in Settings → Machines, then restart the machine.': 'El entorno de VM de esta máquina no tiene el componente de navegador: importa el nuevo entorno de VM en Configuración → Máquinas y reinicia la máquina.',
  'The downloaded VM runtime failed its check and was not used. Try again later.': 'El entorno de VM descargado no superó la verificación y no se usó. Inténtalo de nuevo más tarde.',
  'Not enough free disk space for the VM runtime: {need} needed, {free} free.': 'No hay suficiente espacio libre en disco para el entorno de VM: se necesitan {need}, hay {free} libres.',
  'Browser releases could not be found on GitHub.': 'No se encontraron lanzamientos del Navegador en GitHub.',
  'The browser download exceeded the allowed size limit.': 'La descarga del Navegador superó el límite de tamaño permitido.',
  'The downloaded browser package failed its checksum check and was not used.': 'El paquete descargado del Navegador no superó la verificación de suma de comprobación y no se usó.',
  'The downloaded browser file is not a valid archive.': 'El archivo descargado del Navegador no es un archivo comprimido válido.',
  'This name belongs to a provider or an AI agent: choose another.': 'Este nombre pertenece a un proveedor o a un agente de IA: elige otro.',
  '{folder} holds files already: choose another place.': '{folder} ya contiene archivos: elige otro lugar.',
}
