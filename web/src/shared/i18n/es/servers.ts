/* Spanish for the person's servers: Settings → Servers, «Add server», a new
   profile's location and the servers' errors (part of `../es.ts`). */
export const esServers: Record<string, string> = {
  'Servers': 'Servidores',
  'Beta': 'Beta',
  'Remote KVM servers are currently in Beta. All features remain active while remote management continues to mature.':
    'Los servidores KVM remotos están en fase Beta. Todas las funciones siguen activas mientras mejora la gestión remota.',
  'Add server': 'Añadir servidor',
  "Couldn't load the servers": 'No se pudieron cargar los servidores',
  'Loading the servers': 'Cargando servidores',
  'No servers yet. A profile made on a server runs there around the clock; the server needs Linux with KVM.':
    'Aún no hay servidores. Un perfil creado en un servidor corre allí las 24 horas; el servidor necesita Linux con KVM.',
  'State': 'Estado',
  'Login': 'Acceso',
  'Key «{name}» from ~/.ssh': 'Clave «{name}» de ~/.ssh',
  'A key kept in the Keychain; add its public half to the server’s ~/.ssh/authorized_keys:':
    'Clave guardada en el Llavero; añade su parte pública al archivo ~/.ssh/authorized_keys del servidor:',
  'Start machines again after a reboot': 'Iniciar máquinas tras un reinicio',
  'When the app reaches the server after it restarted, the machines that ran start again.':
    'Cuando la app vuelva a contactar con el servidor tras reiniciarse, las máquinas activas arrancarán de nuevo.',
  'Server «{name}» restarted — {n} machine was running.|Server «{name}» restarted — {n} machines were running.':
    'El servidor «{name}» se reinició — había {n} máquina en ejecución.|El servidor «{name}» se reinició — había {n} máquinas en ejecución.',
  'Start them': 'Iniciarlas',
  'Dismiss': 'Descartar',
  'Remove server': 'Eliminar servidor',
  'Machines would stop at logout': 'Las máquinas se detendrán al cerrar sesión',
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
  'Through a SOCKS5 proxy or Tor': 'Por proxy SOCKS5 o Tor',
  'Tor: 127.0.0.1:9150 (Tor Browser) or 127.0.0.1:9050.': 'Tor: 127.0.0.1:9150 (Tor Browser) o 127.0.0.1:9050.',
  'Through an HTTP proxy': 'Por proxy HTTP',
  'Through a WireGuard tunnel': 'Por un túnel WireGuard',
  'The server sees this computer’s address.': 'El servidor ve la dirección de este equipo.',
  'The server sees the WireGuard peer’s address, not this computer’s.':
    'El servidor ve la dirección del nodo WireGuard, no la de este equipo.',
  'The server will see the proxy’s or VPN’s address, not this computer’s.':
    'El servidor verá la dirección del proxy o VPN, no la de este equipo.',
  'Machines cannot run here': 'Aquí no pueden ejecutarse máquinas',
  'kernel {v}': 'kernel {v}',
  '{n} GB free': '{n} GB libres',
  'No connection through {route}': 'Sin conexión a través de {route}',
  'the proxy': 'el proxy',
  'the WireGuard tunnel': 'el túnel WireGuard',
  'The server does not let the app in': 'El servidor no permite el acceso a la app',
  'Not Linux': 'No es Linux',
  'Machines run on Linux servers only.': 'Las máquinas solo se ejecutan en servidores Linux.',
  'Another processor': 'Otro procesador',
  'Machines run on x86_64 and arm64 servers.': 'Las máquinas se ejecutan en servidores x86_64 y arm64.',
  'No KVM': 'Sin KVM',
  'The server has no /dev/kvm: a VPS without nested virtualization cannot run machines. Choose a dedicated server or a plan with KVM.':
    'El servidor no tiene /dev/kvm: un VPS sin virtualización anidada no puede ejecutar máquinas. Elige un servidor dedicado o un plan con KVM.',
  'KVM not allowed': 'KVM no permitido',
  'No systemd for the user': 'Sin systemd de usuario',
  'Little free space': 'Poco espacio libre',
  'Free at least 10 GB in the user’s home.': 'Libera al menos 10 GB en la carpeta personal del usuario.',
  'A Linux KVM server for isolated microVMs, or any standard Linux VPS (no KVM) for Direct VPS mode.':
    'Un servidor Linux con KVM para microVMs aisladas, o cualquier VPS Linux estándar (sin KVM) en modo Direct VPS.',
  'Host': 'Host',
  'Port': 'Puerto',
  'Key': 'Clave',
  'New key in the Keychain': 'Nueva clave en el Llavero',
  'Add this key to ~/.ssh/authorized_keys of {user} on the server, then check it:':
    'Añade esta clave a ~/.ssh/authorized_keys de {user} en el servidor y luego compruébalo:',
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
  'Server’s key': 'Clave del servidor',
  'Pinned at the first connection. On the server, ssh-keygen -lf on its host key prints the same.':
    'Fijada en la primera conexión. En el servidor, ssh-keygen -lf sobre su clave de host muestra lo mismo.',
  'This is not available on a server yet.': 'Esto aún no está disponible en un servidor.',
  'This server is not there any more.': 'Este servidor ya no existe.',
  'Machines cannot run on «{name}»: check the server first.': 'No pueden ejecutarse máquinas en «{name}»: comprueba el servidor primero.',
  'Profiles live on this server ({profiles}): delete them first.':
    'Hay perfiles en este servidor ({profiles}): elimínalos primero.',
  'The host is a name or an address: letters, digits, «.», «-» or «:».':
    'El host es un nombre o dirección: letras, dígitos, «.», «-» o «:».',
  'The user starts with a letter or «_» and has up to 32 lowercase letters, digits, «-» or «_».':
    'El usuario empieza por letra o «_» y tiene hasta 32 letras minúsculas, dígitos, «-» o «_».',
  'A server name is 1–40 characters.': 'El nombre del servidor debe tener entre 1 y 40 caracteres.',
  'Choose a key from the list.': 'Elige una clave de la lista.',
  'The port is a number from 1 to 65535.': 'El puerto es un número entre 1 y 65535.',
  'A server is reached directly or through an HTTP proxy, SOCKS5 proxy, or WireGuard tunnel.':
    'Se accede a un servidor directamente o mediante un proxy HTTP, un proxy SOCKS5 o un túnel WireGuard.',
  'Choose the WireGuard configuration file again.': 'Vuelve a elegir el archivo de configuración de WireGuard.',
  'Local disk encryption is not available on this computer.':
    'El cifrado de disco local no está disponible en este equipo.',
  'The disk encryption key is missing from the secret store.':
    'Falta la clave de cifrado de disco en el almacén de secretos.',
  'The encrypted disk container could not be opened or locked.':
    'No se pudo abrir ni bloquear el contenedor de disco cifrado.',
  'Server «{name}» does not have gocryptfs and FUSE available.':
    'El servidor «{name}» no tiene gocryptfs ni FUSE disponibles.',
  'Root login is not used for machines': 'El acceso como root no se usa para las máquinas',
  'anclav does not run machines as root. Create a dedicated anclav user without sudo, add it to kvm, enable lingering, copy this server’s key, and switch login to anclav.':
    'anclav no ejecuta máquinas como root. Crea un usuario anclav dedicado sin sudo, lo añade a kvm, activa lingering, copia la clave de este servidor y cambia el acceso a anclav.',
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
  '«{name}» does not support custom CPU identity (requires arm64 Linux 6.15+).':
    '«{name}» no admite identidad de CPU personalizada (requiere arm64 Linux 6.15+).',
  'Install server part': 'Instalar componente del servidor',
  'Add {user} to the kvm group, then log in again:': 'Añade a {user} al grupo kvm y vuelve a iniciar sesión:',
  'Machines run as the user’s services. Enable lingering for {user}:': 'Las máquinas se ejecutan como servicios de usuario. Activa lingering para {user}:',
  '«Install» turns lingering on; if the server refuses, run for {user}:': '«Instalar» activa lingering; si el servidor lo rechaza, ejecuta para {user}:',
  'Connect a remote server': 'Conectar un servidor remoto',
  'No local VM runtime installed. Remote servers work without it.':
    'No hay entorno de VM local instalado. Los servidores remotos funcionan sin él.',
  'No VM runtime installed yet. Finish setup or connect a remote server.':
    'Aún no hay entorno de VM instalado. Completa la configuración o conecta un servidor remoto.',
  'KVM · MicroVMs': 'KVM · MicroVMs',
  'Direct VPS': 'Direct VPS',
  'Direct VPS · 1 profile': 'Direct VPS · 1 perfil',
  'Direct VPS network · Host Vault proxy': 'Red Direct VPS · Proxy Vault en el host',
  'Server': 'Servidor',
  '1 profile per VPS': '1 perfil por VPS',
  'Host hardware': 'Hardware del host',
  'Uses VPS CPU, RAM, and disk directly. MicroVM resource sizing and microVM disk encryption require KVM.':
    'Usa directamente la CPU, RAM y disco del VPS. El ajuste de recursos y cifrado de disco de microVM requieren KVM.',
  'Direct VPS network': 'Red Direct VPS',
  'VPS address': 'Dirección del VPS',
  'Outbound traffic uses the VPS network directly (no smoltcp fail-closed virtual NIC).':
    'El tráfico saliente usa la red del VPS directamente (sin NIC virtual fail-closed smoltcp).',
  'Host Vault proxy': 'Proxy Vault en el host',
  'API keys stay strictly in host RAM and are injected over an authenticated SSH reverse tunnel.':
    'Las claves API permanecen en la RAM del host y se inyectan mediante un túnel SSH inverso autenticado.',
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
  'Direct VPS mode (no /dev/kvm)': 'Modo Direct VPS (sin /dev/kvm)',
  'Direct VPS mode (Advanced)': 'Modo Direct VPS (Avanzado)',
  'Run 1 profile directly on this server without a KVM microVM.':
    'Ejecutar 1 perfil directamente en este servidor sin una microVM KVM.',
  'Remote servers support full KVM microVMs or Direct VPS mode (1 profile per standard Linux VPS without /dev/kvm).':
    'Los servidores remotos admiten microVMs KVM completas o modo Direct VPS (1 perfil por VPS Linux estándar sin /dev/kvm).',
  'No servers yet. Connect a Linux KVM server for multiple isolated microVMs, or any Linux VPS without KVM for Direct VPS mode (1 profile per VPS).':
    'Aún no hay servidores. Conecta un servidor Linux KVM para varias microVMs aisladas o cualquier VPS Linux sin KVM en modo Direct VPS (1 perfil por VPS).',
  '1 VPS = 1 profile. Active: VPS isolation, .git/hooks quarantine, host Vault proxy & Request journal, Terminal, Files, Projects, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Unavailable: multi-profile microVMs, VM sizing/encryption, fail-closed smoltcp exit & hardware Device Identity.':
    '1 VPS = 1 perfil. Activo: aislamiento del VPS, cuarentena de .git/hooks, proxy Vault en el host y registro de solicitudes, Terminal, Archivos, Proyectos, Puertos, Procesos, Bóveda, agentes IA y navegador Camoufox en espacio de usuario. No disponible: varias microVMs, tamaño/cifrado de VM, salida smoltcp fail-closed e identidad de dispositivo por hardware.',
  'Direct VPS mode (1 profile per VPS): runs directly on the server with host Vault proxy & Request journal, .git/hooks quarantine, Terminal, Files, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Uses the VPS network directly; microVM sizing, disk encryption & hardware Device Identity require KVM.':
    'Modo Direct VPS (1 perfil por VPS): se ejecuta directamente en el servidor con proxy Vault en el host y registro de solicitudes, cuarentena de .git/hooks, Terminal, Archivos, Puertos, Procesos, Bóveda, agentes IA y navegador Camoufox en espacio de usuario. Usa la red del VPS directamente; tamaño de microVM, cifrado de disco e identidad de dispositivo por hardware requieren KVM.',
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
  'Search saved proxies…': 'Buscar proxies guardados…',
  'No matching proxies': 'Sin proxies coincidentes',
}
