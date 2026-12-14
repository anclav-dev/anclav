/* Russian for the person's servers: Settings → Servers, «Add server», a new
   profile's location and the servers' errors (part of `../ru.ts`). */
export const ruServers: Record<string, string> = {
  'Servers': 'Серверы',
  'Beta': 'Бета',
  'Remote KVM servers are currently in Beta. All features remain active while remote management continues to mature.':
    'Удалённые KVM-серверы находятся в бете. Все функции доступны, а удалённое управление продолжает развиваться.',
  'Add server': 'Добавить сервер',
  "Couldn't load the servers": 'Не удалось загрузить серверы',
  'Loading the servers': 'Загрузка серверов',
  'No servers yet. A profile made on a server runs there around the clock; the server needs Linux with KVM.':
    'Серверов пока нет. Профиль на сервере работает там круглосуточно; нужен Linux с KVM.',
  'State': 'Состояние',
  'Login': 'Вход',
  'Key «{name}» from ~/.ssh': 'Ключ «{name}» из ~/.ssh',
  'A key kept in the Keychain; add its public half to the server’s ~/.ssh/authorized_keys:':
    'Ключ хранится в связке ключей; добавьте его открытую часть в ~/.ssh/authorized_keys на сервере:',
  'Start machines again after a reboot': 'Автозапуск машин после перезагрузки',
  'When the app reaches the server after it restarted, the machines that ran start again.':
    'Когда приложение снова достучится до перезагруженного сервера, работавшие машины запустятся снова.',
  'Server «{name}» restarted — {n} machine was running.|Server «{name}» restarted — {n} machines were running.':
    'Сервер «{name}» перезагрузился — работала {n} машина.|Сервер «{name}» перезагрузился — работали {n} машины.|Сервер «{name}» перезагрузился — работало {n} машин.',
  'Start them': 'Запустить их',
  'Dismiss': 'Скрыть',
  'Remove server': 'Удалить сервер',
  'Machines would stop at logout': 'Машины остановятся при выходе',
  'Swap is on': 'Включён swap',
  'The machines’ memory, with their keys, may be written to the server’s disk: turn swap off.':
    'Память машин вместе с ключами может попасть на диск сервера: выключите swap.',
  'Server part': 'Серверная часть',
  'Checking the server…': 'Проверка сервера…',
  'Uploading: {n}%': 'Загрузка: {n}%',
  'Uploading…': 'Загрузка…',
  'Unpacking…': 'Распаковка…',
  'Removing…': 'Удаление…',
  'Version {v} is installed.': 'Установлена версия {v}.',
  'Not installed: machines need it to run on this server.': 'Не установлена: без неё машины не запустятся на этом сервере.',
  'Remove from the server': 'Удалить с сервера',
  'Uninstall the server part from «{name}»?': 'Удалить серверную часть с «{name}»?',
  'anclav’s programs and the machines’ service go from the server; the profiles’ folders stay.':
    'С сервера уйдут программы anclav и служба машин; папки профилей останутся.',
  'This build of anclav has no server part for {arch} servers.': 'В этой сборке anclav нет серверной части для серверов {arch}.',
  'Remove server «{name}»?': 'Удалить сервер «{name}»?',
  'The app forgets the server and its key. Nothing on the server is changed.':
    'Приложение забудет сервер и его ключ. На самом сервере ничего не изменится.',
  'Connection': 'Подключение',
  'Directly': 'Напрямую',
  'Through a SOCKS5 proxy or Tor': 'Через SOCKS5-прокси или Tor',
  'Tor: 127.0.0.1:9150 (Tor Browser) or 127.0.0.1:9050.': 'Tor: 127.0.0.1:9150 (Tor Browser) или 127.0.0.1:9050.',
  'Through an HTTP proxy': 'Через HTTP-прокси',
  'Through a WireGuard tunnel': 'Через туннель WireGuard',
  'The server sees this computer’s address.': 'Сервер видит адрес этого компьютера.',
  'The server sees the WireGuard peer’s address, not this computer’s.':
    'Сервер видит адрес узла WireGuard, а не этого компьютера.',
  'The server will see the proxy’s or VPN’s address, not this computer’s.':
    'Сервер увидит адрес прокси или VPN, а не этого компьютера.',
  'Machines cannot run here': 'Машины здесь не запустятся',
  'kernel {v}': 'ядро {v}',
  '{n} GB free': 'свободно {n} ГБ',
  'No connection through {route}': 'Нет связи через {route}',
  'the proxy': 'прокси',
  'the WireGuard tunnel': 'туннель WireGuard',
  'The server does not let the app in': 'Сервер не пускает приложение',
  'Not Linux': 'Не Linux',
  'Machines run on Linux servers only.': 'Машины запускаются только на серверах с Linux.',
  'Another processor': 'Другой процессор',
  'Machines run on x86_64 and arm64 servers.': 'Машины запускаются на серверах x86_64 и arm64.',
  'No KVM': 'Нет KVM',
  'The server has no /dev/kvm: a VPS without nested virtualization cannot run machines. Choose a dedicated server or a plan with KVM.':
    'На сервере нет /dev/kvm: VPS без вложенной виртуализации не может запускать машины. Нужен выделенный сервер или тариф с KVM.',
  'KVM not allowed': 'KVM недоступен',
  'No systemd for the user': 'Нет systemd для пользователя',
  'Little free space': 'Мало места',
  'Free at least 10 GB in the user’s home.': 'Освободите хотя бы 10 ГБ в домашней папке пользователя.',
  'A Linux server with KVM where profiles’ machines can run around the clock.':
    'Сервер с Linux и KVM, где машины профилей работают круглосуточно.',
  'Host': 'Адрес сервера',
  'Port': 'Порт',
  'Key': 'Ключ',
  'New key in the Keychain': 'Новый ключ в связке ключей',
  'Add this key to ~/.ssh/authorized_keys of {user} on the server, then check it:':
    'Добавьте этот ключ в ~/.ssh/authorized_keys пользователя {user} на сервере и нажмите «Проверить»:',
  'Location': 'Где работает',
  'Encrypt disk': 'Шифровать диск',
  'Disk encryption': 'Шифрование диска',
  'AES-256 encrypted container on this computer; key kept in the vault.':
    'Зашифрованный контейнер AES-256 на этом компьютере; ключ хранится в хранилище.',
  "Encrypts this profile's disk on the server with gocryptfs; the key stays in this computer's secret store.":
    'Шифрует диск этого профиля на сервере через gocryptfs; ключ хранится в хранилище секретов этого компьютера.',
  'Encrypted': 'Зашифрован',
  'Connected': 'На связи',
  'Server not reachable since {time}: the machine keeps running': 'Сервер недоступен с {time}: машина работает дальше',
  'Server’s key': 'Ключ сервера',
  'Pinned at the first connection. On the server, ssh-keygen -lf on its host key prints the same.':
    'Запомнен при первом подключении. На сервере ssh-keygen -lf для его ключа покажет то же самое.',
  'This is not available on a server yet.': 'Пока недоступно на сервере.',
  'This server is not there any more.': 'Этого сервера больше нет.',
  'Machines cannot run on «{name}»: check the server first.': 'На «{name}» машины не запустятся: сначала проверьте сервер.',
  'Profiles live on this server ({profiles}): delete them first.':
    'На этом сервере есть профили ({profiles}): сначала удалите их.',
  'The host is a name or an address: letters, digits, «.», «-» or «:».':
    'Адрес сервера — имя или IP: буквы, цифры, «.», «-» или «:».',
  'The user starts with a letter or «_» and has up to 32 lowercase letters, digits, «-» or «_».':
    'Имя пользователя начинается с буквы или «_», до 32 строчных букв, цифр, «-» или «_».',
  'A server name is 1–40 characters.': 'Имя сервера — от 1 до 40 символов.',
  'Choose a key from the list.': 'Выберите ключ из списка.',
  'The port is a number from 1 to 65535.': 'Порт — число от 1 до 65535.',
  'A server is reached directly or through an HTTP proxy, SOCKS5 proxy, or WireGuard tunnel.':
    'К серверу подключаются напрямую, через HTTP- или SOCKS5-прокси либо через туннель WireGuard.',
  'Choose the WireGuard configuration file again.': 'Выберите файл конфигурации WireGuard ещё раз.',
  'Local disk encryption is not available on this computer.':
    'Локальное шифрование диска недоступно на этом компьютере.',
  'The disk encryption key is missing from the secret store.':
    'Ключ шифрования диска отсутствует в хранилище секретов.',
  'The encrypted disk container could not be opened or locked.':
    'Не удалось открыть или заблокировать зашифрованный контейнер диска.',
  'Server «{name}» does not have gocryptfs and FUSE available.':
    'На сервере «{name}» недоступны gocryptfs и FUSE.',
  'Root login is not used for machines': 'Вход под root не используется для машин',
  'anclav does not run machines as root. Create a dedicated anclav user without sudo, add it to kvm, enable lingering, copy this server’s key, and switch login to anclav.':
    'anclav не запускает машины от имени root. Создать отдельного пользователя anclav без sudo, добавить в группу kvm, включить lingering, скопировать ключ этого сервера и переключить вход на anclav.',
  'Create anclav user': 'Создать пользователя anclav',
  'Hosted profiles': 'Профили на сервере',
  'Delete the profiles on this server before removing it.': 'Удалите профили на этом сервере перед его удалением.',
  'On {server}': 'На {server}',
  "Sites see the server's IP address and its provider.": 'Сайты видят IP-адрес сервера и его провайдера.',
  'Found on this computer': 'Найдены на этом компьютере',
  'Refresh discovered servers': 'Обновить найденные серверы',
  'Discovered servers pages': 'Страницы найденных серверов',
  'CPU persona spoofing unavailable (requires arm64 Linux 6.15+).':
    'Подмена CPU-профиля недоступна (нужен arm64 Linux 6.15+).',
  '«{name}» does not support CPU persona spoofing (requires arm64 Linux 6.15+).':
    'Сервер «{name}» не поддерживает подмену CPU-профиля (нужен arm64 Linux 6.15+).',
  'Install server part': 'Установить серверную часть',
  'Add {user} to the kvm group, then log in again:': 'Добавьте {user} в группу kvm, затем войдите заново:',
  'Machines run as the user’s services. Enable lingering for {user}:': 'Машины работают как пользовательские службы. Включите lingering для {user}:',
  '«Install» turns lingering on; if the server refuses, run for {user}:': '«Установить» включает lingering; если сервер откажет, выполните для {user}:',
}
