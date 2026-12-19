/* Spanish for a server's page and its new profile (part of `../es.ts`):
   connection ways, swap, the server part's version, Direct VPS users. */
export const esServerPage: Record<string, string> = {
  'A proxy URL or host:port:user:pass; it is saved to your proxy list.':
    'Una URL de proxy o host:port:user:pass; se guarda en tu lista de proxies.',
  'A server can go through another of your servers that is reached without a further server, and not through itself.':
    'Un servidor puede pasar por otro de tus servidores que se alcance sin un servidor más, y no por sí mismo.',
  'A server is reached directly, through Tor, a proxy, a WireGuard tunnel, or another of your servers.':
    'Un servidor se alcanza directamente, por Tor, un proxy, un túnel WireGuard u otro de tus servidores.',
  'Add new…':
    'Añadir nuevo…',
  'Check for update':
    'Buscar actualización',
  'Choose a proxy':
    'Elige un proxy',
  'Choose a server':
    'Elige un servidor',
  'Could not turn swap off on «{name}».':
    'No se pudo desactivar el swap en «{name}».',
  'No other servers yet':
    'Aún no hay otros servidores',
  'Other servers are reached through this one ({servers}): change how they connect first.':
    'Otros servidores pasan por este ({servers}): cambia primero cómo se conectan.',
  'The app connects to your other server first and goes on from there: this server sees that server’s address.':
    'La app se conecta primero a tu otro servidor y sigue desde allí: este servidor ve la dirección de aquel.',
  'The app’s own Tor client: the server sees a Tor exit’s address. The first connection can take a minute.':
    'El cliente Tor propio de la app: el servidor ve la dirección de una salida de Tor. La primera conexión puede tardar un minuto.',
  'The server sees the proxy’s address, not this computer’s. Proxies come from your proxy list.':
    'El servidor ve la dirección del proxy, no la de este ordenador. Los proxies salen de tu lista de proxies.',
  'The server’s identity changed: compare it again.':
    'La identidad del servidor cambió: compárala de nuevo.',
  'This key has a passphrase, so the app cannot use it for this login. Pick another key or use the password.':
    'Esta clave tiene frase de contraseña, así que la app no puede usarla para este inicio de sesión. Elige otra clave o usa la contraseña.',
  'This profile runs directly on the server, without its own virtual machine: one profile per server.':
    'Este perfil se ejecuta directamente en el servidor, sin máquina virtual propia: un perfil por servidor.',
  'Through Tor':
    'Por Tor',
  'Through a proxy':
    'Por un proxy',
  'Through another server (SSH)':
    'Por otro servidor (SSH)',
  'Through server':
    'Por el servidor',
  'Turn swap off':
    'Desactivar swap',
  'Turn swap off on «{name}»?':
    '¿Desactivar el swap en «{name}»?',
  'Update to {v}':
    'Actualizar a {v}',
  'Version {v} is installed: it is the latest.':
    'Está instalada la versión {v}: es la más reciente.',
  'Version {v} is installed; {next} is available.':
    'Está instalada la versión {v}; hay disponible la {next}.',
  'has a passphrase: not usable here':
    'con frase de contraseña: no sirve aquí',
  'the other server':
    'el otro servidor',
  'typed in':
    'escrito a mano',
  '«{name}» logs in as root, so this profile will run as root on the server. A separate user is safer.':
    '«{name}» inicia sesión como root, así que este perfil se ejecutará como root en el servidor. Un usuario aparte es más seguro.',
  '«{name}» logs in as {user}, but a Direct VPS profile runs under a separate user. Create that user on the server, or pick another server.':
    '«{name}» inicia sesión como {user}, pero un perfil Direct VPS se ejecuta con un usuario aparte. Crea ese usuario en el servidor o elige otro servidor.',
  '«{name}» logs in without administrator rights, so the app cannot change this. Run the command under «More» on the server yourself.':
    '«{name}» inicia sesión sin permisos de administrador, así que la app no puede cambiar esto. Ejecuta tú mismo en el servidor el comando de «Más».',
  '«{name}» logs in without administrator rights, so the app cannot turn swap off. Run this on the server:':
    '«{name}» inicia sesión sin permisos de administrador, así que la app no puede desactivar el swap. Ejecuta esto en el servidor:',
  '«{name}» logs in without administrator rights, so the app cannot finish wiping the swap files. Run this on the server:':
    '«{name}» inicia sesión sin permisos de administrador, así que la app no puede terminar de borrar los archivos de swap. Ejecuta esto en el servidor:',
  'First through a proxy of your list, then to the exit':
    'Primero por un proxy de tu lista y luego a la salida',
  'On «{name}», {inSwap} MB is in swap and only {free} MB of memory is free: turning swap off now could stop programs there. Stop something on the server first, then try again.':
    'En «{name}» hay {inSwap} MB en swap y solo {free} MB de memoria libre: desactivar el swap ahora podría detener programas allí. Detén algo en el servidor y vuelve a intentarlo.',
  'Swap is off':
    'Swap desactivado',
  'The app checks that what is in swap fits in memory, turns swap off now and keeps it off after restarts: the swap lines in /etc/fstab are commented out (a dated copy is kept), and swap files are wiped and removed. What a swap partition held stays on the disk; the app shows how to wipe it.':
    'La app comprueba que lo que hay en swap cabe en memoria, desactiva el swap ahora y tras los reinicios: las líneas de swap de /etc/fstab se comentan (se guarda una copia con fecha) y los archivos de swap se borran de forma segura. Lo que había en una partición de swap queda en el disco; la app muestra cómo borrarlo.',
  'What was in swap is still on these partitions of the server’s disk. To wipe one (everything on it is erased), run on the server:':
    'Lo que había en swap sigue en estas particiones del disco del servidor. Para borrar una (se borra todo lo que contiene), ejecuta en el servidor:',
  'Not set: reaches nothing':
    'Sin definir: no llega a nada',
  'No way to reach this server is set, so the app reaches nothing there: pick one.':
    'No hay forma de llegar a este servidor, así que la app no llega a él: elige una.',
  '«{name}» is one of your servers and is reached only through its route: its key is not read from here.':
    '«{name}» es uno de tus servidores y solo se llega a él por su ruta: su clave no se lee desde aquí.',
  'Use «{name}»': 'Usar «{name}»',
  'Only a Direct VPS profile runs as root; this profile runs in a machine of its own, so its user cannot be root.':
    'Solo un perfil Direct VPS se ejecuta como root; este perfil se ejecuta en su propia máquina, así que su usuario no puede ser root.',
  'Swap files not wiped yet':
    'Archivos de swap sin borrar',
  'Turning swap off stopped before its files were wiped: what was in memory is still on the server’s disk.':
    'Apagar el swap se detuvo antes de borrar sus archivos: lo que había en memoria sigue en el disco del servidor.',
  'Finish wiping':
    'Terminar de borrar',

  // Remote connection progress stages.
  'Connecting over SSH…': 'Conectando por SSH…',
  'Connecting over SSH': 'Conectando por SSH',
  'Checking server part…': 'Comprobando componente de servidor…',
  'Loading profile state…': 'Cargando estado del perfil…',
  'Loading profile state': 'Cargando estado del perfil',
  'Starting environment…': 'Iniciando entorno…',
  'Forwarding local channels…': 'Reenviando canales locales…',
  'Connecting to remote server…': 'Conectando con el servidor remoto…',
}
