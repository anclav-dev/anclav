/* Spanish for the person's servers: Settings → Servers, «Add server», a new
   profile's location and the servers' errors (part of `../es.ts`). */
export const esServers: Record<string, string> = {
  'Servers': 'Servidores',
  'Beta': 'Beta',
  'Add server': 'Añadir servidor',
  "Couldn't load the servers": 'No se pudieron cargar los servidores',
  'Loading the servers': 'Cargando servidores',
  'State': 'Estado',
  'Login': 'Acceso',
  'Key «{name}» from {sshDir}': 'Clave «{name}» de {sshDir}',
  'Start machines again after a reboot': 'Iniciar máquinas tras un reinicio',
  'When the app reaches the server after it restarted, the machines that ran start again.':
    'Cuando la app vuelva a contactar con el servidor tras reiniciarse, las máquinas activas arrancarán de nuevo.',
  'Server «{name}» restarted — {n} machine was running.|Server «{name}» restarted — {n} machines were running.':
    'El servidor «{name}» se reinició — había {n} máquina en ejecución.|El servidor «{name}» se reinició — había {n} máquinas en ejecución.',
  'Start them': 'Iniciarlas',
  'Dismiss': 'Descartar',
  'Remove server': 'Eliminar servidor',
  'Swap is on': 'Swap activado',
  'The machines’ memory, with their keys, may be written to the server’s disk: turn swap off.':
    'La memoria de las máquinas, junto con sus claves, podría escribirse en el disco del servidor: desactiva swap.',
  'Server part': 'Componente de servidor',
  'Checking the server…': 'Comprobando servidor…',
  'Uploading: {n}%': 'Subiendo: {n}%',
  'Uploading…': 'Subiendo…',
  'Unpacking…': 'Descomprimiendo…',
  'Removing…': 'Eliminando…',
  'Version {v} is installed.': 'Versión {v} instalada.',
  'Not installed: machines need it to run on this server.': 'No instalado: las máquinas lo necesitan para ejecutarse en este servidor.',
  'Remove from the server': 'Eliminar del servidor',
  'Uninstall the server part from «{name}»?': '¿Desinstalar el componente de servidor de «{name}»?',
  'anclav’s programs and the machines’ service go from the server; the profiles’ folders stay.':
    'Se eliminarán del servidor los programas de anclav y el servicio de máquinas; las carpetas de perfiles se conservan.',
  'This build of anclav has no server part for {arch} servers.': 'Esta compilación de anclav no incluye componente de servidor para {arch}.',
  'Remove server «{name}»?': '¿Eliminar el servidor «{name}»?',
  'The app forgets the server and its key. Nothing on the server is changed.':
    'La app olvidará el servidor y su clave. No se modifica nada en el servidor.',
  'Connection': 'Conexión',
  'Directly': 'Directa',
  'Through a WireGuard tunnel': 'Por un túnel WireGuard',
  'The server sees this computer’s address.': 'El servidor ve la dirección de este equipo.',
  'The server sees the WireGuard peer’s address, not this computer’s.':
    'El servidor ve la dirección del nodo WireGuard, no la de este equipo.',
  'kernel {v}': 'kernel {v}',
  '{size} free': '{size} libres',
  'No connection through {route}': 'Sin conexión a través de {route}',
  'the proxy': 'el proxy',
  'the WireGuard tunnel': 'el túnel WireGuard',
  'The server does not let the app in': 'El servidor no permite el acceso a la app',
  'Not Linux': 'No es Linux',
  'Machines run on Linux servers only.': 'Las máquinas solo se ejecutan en servidores Linux.',
  'Another processor': 'Otro procesador',
  'Machines run on x86_64 and arm64 servers.': 'Las máquinas se ejecutan en servidores x86_64 y arm64.',
  'No systemd for the user': 'Sin systemd de usuario',
  'Little free space': 'Poco espacio libre',
  'Free at least 10 GB in the user’s home.': 'Libera al menos 10 GB en la carpeta personal del usuario.',
  'A Linux KVM server for isolated microVMs, or any standard Linux VPS (no KVM) for Direct VPS mode.':
    'Un servidor Linux con KVM para microVMs aisladas, o cualquier VPS Linux estándar (sin KVM) en modo Direct VPS.',
  'Host': 'Host',
  'Port': 'Puerto',
  'Key': 'Clave',
  'New key in {store}': 'Nueva clave en {store}',
  'Location': 'Ubicación',
  'Encrypt environment': 'Cifrar entorno',
  'Environment encryption': 'Cifrado del entorno',
  'AES-256 encrypted container on this computer; key kept in the vault.':
    'Contenedor cifrado AES-256 en este equipo; la clave se guarda en la bóveda.',
  "Encrypts this profile's disk on the server with gocryptfs; the key stays in this computer's secret store.":
    'Cifra el disco de este perfil en el servidor con gocryptfs; la clave permanece en el almacén de secretos de este equipo.',
  'Encrypted': 'Cifrado',
  'Connected': 'Conectado',
  'Server not reachable since {time}: the machine keeps running': 'Servidor inalcanzable desde {time}: la máquina sigue en ejecución',
  'This is not available on a server yet.': 'Esto aún no está disponible en un servidor.',
  'This server is not there any more.': 'Este servidor ya no existe.',
  'Machines cannot run on «{name}»: check the server first.': 'No pueden ejecutarse máquinas en «{name}»: comprueba el servidor primero.',
  '«{name}» cannot make a user for tunnels only (its login is neither root nor allowed sudo without a password), so it is an exit only for profiles on this computer.':
    '«{name}» no puede crear un usuario solo para túneles (su inicio de sesión no es root ni tiene sudo sin contraseña), así que solo sirve de salida para perfiles en este ordenador.',
  'Its server could not remove this profile. If the server is gone for good, «anclav rm {id} --forget-here» removes it from this computer only; what it kept on the server stays there.':
    'Su servidor no pudo eliminar este perfil. Si el servidor ya no existe, «anclav rm {id} --forget-here» lo elimina solo de este ordenador; lo que guardaba en el servidor se queda allí.',
  'Profiles live on this server ({profiles}): delete them first.':
    'Hay perfiles en este servidor ({profiles}): elimínalos primero.',
  'This server is the default entry hop: choose another default entry first.':
    'Este servidor es el salto de entrada predeterminado: elige primero otro salto de entrada predeterminado.',
  'Profiles use this server as their entry hop ({profiles}): choose another entry for them first.':
    'Hay perfiles que usan este servidor como salto de entrada ({profiles}): elige primero otro para ellos.',
  'The host is a name or an address: letters, digits, «.», «-» or «:».':
    'El host es un nombre o dirección: letras, dígitos, «.», «-» o «:».',
  'The user starts with a letter or «_» and has up to 32 lowercase letters, digits, «-» or «_».':
    'El usuario empieza por letra o «_» y tiene hasta 32 letras minúsculas, dígitos, «-» o «_».',
  'A server name is 1–40 characters.': 'El nombre del servidor debe tener entre 1 y 40 caracteres.',
  'Choose a key from the list.': 'Elige una clave de la lista.',
  'The port is a number from 1 to 65535.': 'El puerto es un número entre 1 y 65535.',
  'Choose the WireGuard configuration file again.': 'Vuelve a elegir el archivo de configuración de WireGuard.',
  'Local disk encryption is not available on this computer.':
    'El cifrado de disco local no está disponible en este equipo.',
  'The disk encryption key is missing from the secret store.':
    'Falta la clave de cifrado de disco en el almacén de secretos.',
  'The encrypted disk container could not be opened or locked.':
    'No se pudo abrir ni bloquear el contenedor de disco cifrado.',
  'Server «{name}» does not have gocryptfs and FUSE available.':
    'El servidor «{name}» no tiene gocryptfs ni FUSE disponibles.',
  'Create anclav user': 'Crear usuario anclav',
  'Hosted profiles': 'Perfiles alojados',
  'Delete the profiles on this server before removing it.': 'Elimina los perfiles de este servidor antes de quitarlo.',
  'On {server}': 'En {server}',
  "Sites see the server's IP address and its provider.": 'Los sitios ven la dirección IP del servidor y su proveedor.',
  'Found on this computer': 'Encontrados en este equipo',
  'Refresh discovered servers': 'Actualizar servidores encontrados',
  'Discovered servers pages': 'Páginas de servidores encontrados',
  'Custom CPU identity unavailable (requires arm64 Linux 6.15+).':
    'Identidad de CPU personalizada no disponible (requiere arm64 Linux 6.15+).',
  '«{name}» has a newer server part ({installed}) than this app ({app}): update anclav.':
    '«{name}» tiene una parte de servidor más nueva ({installed}) que esta app ({app}): actualiza anclav.',
  '«{name}» has the server part {installed}, this app carries {app}: update the server part in Settings → Integrations → Remote servers, then start the machine.':
    '«{name}» tiene la parte de servidor {installed} y esta app trae {app}: actualiza la parte de servidor en Ajustes → Integraciones → Servidores remotos y luego inicia la máquina.',
  '«{name}» does not support custom CPU identity (requires arm64 Linux 6.15+).':
    '«{name}» no admite identidad de CPU personalizada (requiere arm64 Linux 6.15+).',
  'Install server part': 'Instalar componente del servidor',
  'Add {user} to the kvm group, then log in again:': 'Añade a {user} al grupo kvm y vuelve a iniciar sesión:',
  'Machines run as the user’s services. Enable lingering for {user}:': 'Las máquinas se ejecutan como servicios de usuario. Activa lingering para {user}:',
  'Connect a remote server': 'Conectar un servidor remoto',
  'No local VM runtime installed. Remote servers work without it.':
    'No hay entorno de VM local instalado. Los servidores remotos funcionan sin él.',
  'No VM runtime installed yet. Finish setup or connect a remote server.':
    'Aún no hay entorno de VM instalado. Completa la configuración o conecta un servidor remoto.',
  'Direct VPS': 'Direct VPS',
  'Direct VPS · 1 profile': 'Direct VPS · 1 perfil',
  '1 profile per VPS': '1 perfil por VPS',
  'Server hardware': 'Hardware del servidor',
  'Uses VPS CPU, RAM, and disk directly. MicroVM resource sizing and microVM disk encryption require KVM.':
    'Usa directamente la CPU, RAM y disco del VPS. El ajuste de recursos y cifrado de disco de microVM requieren KVM.',
  'Direct VPS network': 'Red Direct VPS',
  'VPS address': 'Dirección del VPS',
  'Outbound traffic uses the VPS network directly (no smoltcp fail-closed virtual NIC).':
    'El tráfico saliente usa la red del VPS directamente (sin NIC virtual fail-closed smoltcp).',
  'Vault proxy on this computer': 'Proxy Vault en este equipo',
  'API keys stay only in this computer’s memory and are passed in over an authenticated SSH reverse tunnel.':
    'Las claves API permanecen solo en la memoria de este ordenador y se pasan mediante un túnel SSH inverso autenticado.',
  'Bridge listening TCP servers on the VPS to 127.0.0.1 on this computer over SSH.':
    'Redirige servidores TCP en escucha del VPS a 127.0.0.1 en este equipo mediante SSH.',
  'Open Ports': 'Abrir Puertos',
  'Per-VM WireGuard, SOCKS5, and Tor fail-closed exits require a KVM microVM.':
    'Las salidas fail-closed por VM (WireGuard, SOCKS5 y Tor) requieren una microVM KVM.',
  'One-way SSH tunnel (this computer 127.0.0.1 → VPS loopback). The VPS still cannot reach this computer or its network.':
    'Túnel SSH unidireccional (127.0.0.1 de este equipo → loopback del VPS). El VPS no puede acceder a este equipo ni a su red.',
  'Requires microVM (KVM)': 'Requiere microVM (KVM)',
  'Direct VPS mode: browser traffic exits directly through the VPS network (no smoltcp fail-closed exit). Hardware MIDR_EL1 and Font ISO mounts require a KVM microVM.':
    'Modo Direct VPS: el tráfico del navegador sale directamente por la red del VPS (sin salida fail-closed smoltcp). MIDR_EL1 de hardware y Font ISO requieren una microVM KVM.',
  'Direct VPS mode (Advanced)': 'Modo Direct VPS (Avanzado)',
  'Run 1 profile directly on this server without a KVM microVM.':
    'Ejecutar 1 perfil directamente en este servidor sin una microVM KVM.',
  'Direct VPS mode (1 profile per VPS): runs directly on the server with Vault proxy on this computer & Request journal, .git/hooks quarantine, Terminal, Files, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Uses the VPS network directly; microVM sizing, disk encryption & hardware Device Identity require KVM.':
    'Modo Direct VPS (1 perfil por VPS): se ejecuta directamente en el servidor con proxy Vault en este equipo y registro de solicitudes, cuarentena de .git/hooks, Terminal, Archivos, Puertos, Procesos, Bóveda, agentes IA y navegador Camoufox en espacio de usuario. Usa la red del VPS directamente; tamaño de microVM, cifrado de disco e identidad de dispositivo por hardware requieren KVM.',
  '«{name}» runs in Direct VPS mode and already hosts «{existing}» (1 profile per VPS).':
    '«{name}» funciona en modo Direct VPS y ya aloja «{existing}» (1 perfil por VPS).',
  '{feature} is not available in Direct VPS mode.':
    '{feature} no está disponible en modo Direct VPS.',
  'Connected as root': 'Conectado como root',
  'Machines can run as root, or you can create a dedicated non-root anclav user without sudo.':
    'Las máquinas pueden ejecutarse como root, o puedes crear un usuario dedicado anclav sin sudo.',
  'Edit server': 'Editar servidor',
  'Keep current key': 'Mantener la clave actual',
  'Changing host, port, user, or key resets the connection check.':
    'Cambiar el host, puerto, usuario o clave restablece la comprobación de conexión.',
  'No ready servers yet': 'Aún no hay servidores listos',
  'Delete the profiles on this server before changing its address or login.':
    'Elimina los perfiles de este servidor antes de cambiar su dirección o inicio de sesión.',
  'Add server…': 'Añadir servidor…',
  'Requires KVM microVM (unavailable in Direct VPS mode).':
    'Requiere una microVM KVM (no disponible en modo Direct VPS).',
  'Requires gocryptfs on this server.': 'Requiere gocryptfs en este servidor.',
  'Could not add the app’s key on «{name}».':
    'No se pudo añadir la clave de la app en «{name}».',
  'The server did not accept this password.':
    'El servidor no aceptó esta contraseña.',
  '«{name}» does not accept passwords. Add the app’s key to ~/.ssh/authorized_keys on the server yourself.':
    '«{name}» no acepta contraseñas. Añade tú la clave de la app a ~/.ssh/authorized_keys en el servidor.',
  '«{name}» shows a different identity than at the first connection, so the app does not log in. If the server was reinstalled, remove it and add it again.':
    '«{name}» muestra una identidad distinta a la de la primera conexión, así que la app no entra. Si reinstalaste el servidor, quítalo y añádelo de nuevo.',
  'Nothing answers at the address of «{name}». Check the host and the port.':
    'Nada responde en la dirección de «{name}». Revisa el host y el puerto.',
  'Could not reach «{name}» through its proxy or tunnel.':
    'No se pudo llegar a «{name}» a través de su proxy o túnel.',
  'The key was added, but «{name}» still does not accept it. Its SSH settings may read keys from another place.':
    'La clave se añadió, pero «{name}» sigue sin aceptarla. Puede que su SSH lea las claves de otro sitio.',
  'Enter the password on one line.':
    'Escribe la contraseña en una sola línea.',
  'Could not log in to «{name}» to add the app’s key.':
    'No se pudo entrar en «{name}» para añadir la clave de la app.',
  'The server does not accept the app’s key yet':
    'El servidor aún no acepta la clave de la app',
  'The server accepts keys only, and not the app’s key yet':
    'El servidor solo acepta claves y aún no tiene la de la app',
  'The server’s identity changed since the first connection':
    'La identidad del servidor cambió desde la primera conexión',
  'Nothing answers at this address and port':
    'Nada responde en esta dirección y puerto',
  'Add the app’s key to the server':
    'Añadir la clave de la app al servidor',
  'Password of {user} on {host}':
    'Contraseña de {user} en {host}',
  'Used for this one login only, never saved.':
    'Solo se usa para este inicio de sesión y no se guarda.',
  'Add key':
    'Añadir clave',
  'The server accepts keys only. Add this key to ~/.ssh/authorized_keys of {user} on the server, then check it:':
    'El servidor solo acepta claves. Añade esta clave a ~/.ssh/authorized_keys de {user} en el servidor y compruébalo:',
  'The server accepts keys only. Add {path} to ~/.ssh/authorized_keys of {user} on the server, then check it.':
    'El servidor solo acepta claves. Añade {path} a ~/.ssh/authorized_keys de {user} en el servidor y compruébalo.',
  'A key kept in {store}; the app adds it to the server itself. Its public half:':
    'Una clave guardada en {store}; la app la añade al servidor por sí misma. Su parte pública:',
  'Copy the fingerprint':
    'Copiar la huella',
  'Compare it with your hosting provider’s console, or run on the server:':
    'Compárela con la consola de su proveedor de hosting, o ejecute en el servidor:',
  'Copy the command':
    'Copiar el comando',
  'The app has not reached this server yet: check it first.':
    'La app aún no ha contactado este servidor: compruébelo primero.',
  'Is this your server?':
    '¿Es su servidor?',
  'Confirmed: this is your server':
    'Confirmado: es su servidor',
  'This is my server':
    'Es mi servidor',
  'The server does not accept the app’s key yet. The app can log in once and add it.':
    'El servidor aún no acepta la clave de la app. La app puede iniciar sesión una vez y añadirla.',
  'Log in once with':
    'Iniciar sesión una vez con',
  'My SSH key':
    'Mi clave SSH',
  'Logging in to {host} and adding the key…':
    'Iniciando sesión en {host} y añadiendo la clave…',
  'Key pair in {sshDir}':
    'Par de claves en {sshDir}',
  'No key pairs in {sshDir}':
    'No hay pares de claves en {sshDir}',
  'Loading…':
    'Cargando…',
  'Only this key is offered; your SSH agent is not used.':
    'Solo se ofrece esta clave; no se usa su agente SSH.',
  'System, fixes, the app’s part, login keys and the server’s identity':
    'Sistema, soluciones, la parte de la app, claves de acceso e identidad del servidor',
  'Copy the public key':
    'Copiar la clave pública',
  'Server’s identity':
    'Identidad del servidor',
  'Its host key, pinned at the first connection: the app talks only to the server that has it.':
    'Su clave de host, fijada en la primera conexión: la app solo habla con el servidor que la tiene.',
  'What the server said':
    'Lo que dijo el servidor',
  'On a server with virtualization each profile runs as its own virtual machine; on any other Linux server one profile runs directly (Direct VPS mode).':
    'En un servidor con virtualización cada perfil se ejecuta en su propia máquina virtual; en cualquier otro servidor Linux se ejecuta un perfil directamente (modo Direct VPS).',
  'No servers yet. Add a Linux server you rent: with virtualization it runs several profiles, each in its own virtual machine; without it, one profile.':
    'Aún no hay servidores. Añada un servidor Linux que alquile: con virtualización ejecuta varios perfiles, cada uno en su máquina virtual; sin ella, un perfil.',
  'Add the key':
    'Añadir la clave',
  'No hardware virtualization (KVM)':
    'Sin virtualización por hardware (KVM)',
  'The server has no /dev/kvm, so profiles cannot run as separate virtual machines here; they run in Direct VPS mode instead. For virtual machines, choose a plan with KVM.':
    'El servidor no tiene /dev/kvm, así que los perfiles no pueden ejecutarse aquí como máquinas virtuales separadas; se ejecutan en modo Direct VPS. Para máquinas virtuales, elija un plan con KVM.',
  'The server has no /dev/kvm: profiles cannot run as separate virtual machines here. Choose a dedicated server or a plan with KVM.':
    'El servidor no tiene /dev/kvm: los perfiles no pueden ejecutarse aquí como máquinas virtuales separadas. Elija un servidor dedicado o un plan con KVM.',
  'Virtualization not allowed for {user}':
    'Virtualización no permitida para {user}',
  'The server has KVM, but {user} may not use it. Add {user} to the kvm group, then log in again:':
    'El servidor tiene KVM, pero {user} no puede usarlo. Añada {user} al grupo kvm y vuelva a iniciar sesión:',
  'Machines would stop when you log out':
    'Las máquinas se detendrían al cerrar la sesión',
  'Installing the app’s part turns this off (Linux calls it «lingering»). If the server refuses, run for {user}:':
    'Instalar la parte de la app lo resuelve (Linux lo llama «lingering»). Si el servidor se niega, ejecute para {user}:',
  'Add it once with the server’s password or your SSH key.':
    'Añádala una vez con la contraseña del servidor o con su clave SSH.',
  'Add it once with your SSH key.':
    'Añádala una vez con su clave SSH.',
  'If the server was reinstalled, remove it and add it again.':
    'Si el servidor se reinstaló, elimínelo y añádalo de nuevo.',
  'Each profile runs here as its own virtual machine.':
    'Aquí cada perfil se ejecuta en su propia máquina virtual.',
  'This server has no virtualization, so a profile runs directly on it (Direct VPS mode): one profile per server.':
    'Este servidor no tiene virtualización, así que un perfil se ejecuta directamente en él (modo Direct VPS): un perfil por servidor.',
  'Profiles cannot run on this server':
    'Los perfiles no pueden ejecutarse en este servidor',
  'What to change is under «More».':
    'Qué cambiar está en «Más».',
  'Install the app’s part on the server to run profiles here':
    'Instale la parte de la app en el servidor para ejecutar perfiles aquí',
  'Almost ready':
    'Casi listo',
  'Ready in Direct VPS mode':
    'Listo en modo Direct VPS',
  'Profiles cannot run here':
    'Los perfiles no pueden ejecutarse aquí',
  'Part not installed':
    'Parte no instalada',
  'Ready · Direct VPS':
    'Listo · Direct VPS',
  'Confirm that this is your server first: nothing was sent to it.':
    'Primero confirme que es su servidor: no se le envió nada.',
  '«{name}» did not accept this key.':
    '«{name}» no aceptó esta clave.',

  // Remote server updates and profile badges.
  'This server has a newer server part ({installed}) than this app ({app}): update anclav.': 'Este servidor tiene una parte de servidor más nueva ({installed}) que esta app ({app}): actualiza anclav.',
  'This server has the server part {installed}, this app carries {app}: update the server part in Settings → Integrations → Remote servers, then start the machine.': 'Este servidor tiene la parte de servidor {installed} y esta app trae {app}: actualiza la parte de servidor en Ajustes → Integraciones → Servidores remotos y luego inicia la máquina.',
  'Remote server': 'Servidor remoto',
  'Remote profile': 'Perfil remoto',
  'Disk space used on the server hosting this profile': 'Espacio en disco usado en el servidor que aloja este perfil',
  'Direct VPS · check server to read disk': 'Direct VPS · comprueba el servidor para leer el disco',
  'Update server': 'Actualizar servidor',
  'Open servers': 'Abrir servidores',
  'Updating…': 'Actualizando…',
  'Check every server for a newer server part': 'Comprobar todos los servidores en busca de un componente de servidor más reciente',
  'Server part {v} is available.': 'El componente de servidor {v} está disponible.',
  'Server part updated.': 'Componente de servidor actualizado.',
  'Server part updated. Restarting machine…': 'Componente de servidor actualizado. Reiniciando máquina…',
  'Update server part and restart machine?': '¿Actualizar componente de servidor y reiniciar la máquina?',
  'Update & restart': 'Actualizar y reiniciar',
  'This updates the server part to {version} and restarts {name} automatically right after.': 'Esto actualiza el componente de servidor a {version} y reinicia {name} automáticamente justo después.',
  'The running terminal and active task will stop.': 'La terminal en ejecución y la tarea activa se detendrán.',
  'The running terminal will stop.': 'La terminal en ejecución se detendrá.',
  'The active task will stop.': 'La tarea activa se detendrá.',
  'Server part update available ({version})': 'Actualización del componente de servidor disponible ({version})',
  'Installed: {installed}. Update before restarting this machine.': 'Instalado: {installed}. Actualiza antes de reiniciar esta máquina.',
  'Update the server part to match this version of anclav.': 'Actualiza el componente de servidor para que coincida con esta versión de anclav.',
  'Could not reach any server to check for updates.': 'No se pudo conectar con ningún servidor para buscar actualizaciones.',
  'Checked reachable servers: all up to date ({n} unreachable).': 'Servidores accesibles comprobados: todos actualizados ({n} inaccesibles).',
  'All servers are up to date.': 'Todos los servidores están actualizados.',
  '{n} server update available.|{n} server updates available.': '{n} actualización de servidor disponible.|{n} actualizaciones de servidor disponibles.',
  'Server pages': 'Páginas de servidores',
}
