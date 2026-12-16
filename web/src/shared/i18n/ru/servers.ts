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
  'A Linux KVM server for isolated microVMs, or any standard Linux VPS (no KVM) for Direct VPS mode.':
    'Linux-сервер с KVM для изолированных микро-ВМ или любой обычный Linux VPS (без KVM) в режиме Direct VPS.',
  'Host': 'Адрес сервера',
  'Port': 'Порт',
  'Key': 'Ключ',
  'New key in the Keychain': 'Новый ключ в связке ключей',
  'Add this key to ~/.ssh/authorized_keys of {user} on the server, then check it:':
    'Добавьте этот ключ в ~/.ssh/authorized_keys пользователя {user} на сервере и нажмите «Проверить»:',
  'Location': 'Где работает',
  'Encrypt environment': 'Шифровать среду',
  'Environment encryption': 'Шифрование среды',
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
  'Custom CPU identity unavailable (requires arm64 Linux 6.15+).':
    'Кастомная идентификация CPU недоступна (нужен arm64 Linux 6.15+).',
  '«{name}» does not support custom CPU identity (requires arm64 Linux 6.15+).':
    'Сервер «{name}» не поддерживает кастомную идентификацию CPU (нужен arm64 Linux 6.15+).',
  'Install server part': 'Установить серверную часть',
  'Add {user} to the kvm group, then log in again:': 'Добавьте {user} в группу kvm, затем войдите заново:',
  'Machines run as the user’s services. Enable lingering for {user}:': 'Машины работают как пользовательские службы. Включите lingering для {user}:',
  '«Install» turns lingering on; if the server refuses, run for {user}:': '«Установить» включает lingering; если сервер откажет, выполните для {user}:',
  'Connect a remote server': 'Подключить удалённый сервер',
  'No local VM runtime installed. Remote servers work without it.':
    'Локальный образ VM не установлен. Удалённые серверы работают без него.',
  'No VM runtime installed yet. Finish setup or connect a remote server.':
    'Образ VM ещё не установлен. Завершите настройку или подключите удалённый сервер.',
  'KVM · MicroVMs': 'KVM · Микро-VM',
  'Direct VPS': 'Direct VPS',
  'Direct VPS · 1 profile': 'Direct VPS · 1 профиль',
  'Direct VPS network · Host Vault proxy': 'Сеть Direct VPS · Vault-прокси с хоста',
  'Server': 'Сервер',
  '1 profile per VPS': '1 профиль на VPS',
  'Host hardware': 'Железо хоста',
  'Uses VPS CPU, RAM, and disk directly. MicroVM resource sizing and microVM disk encryption require KVM.':
    'Использует CPU, RAM и диск VPS напрямую. Настройка ресурсов и шифрование диска микро-VM требуют KVM.',
  'Direct VPS network': 'Сеть Direct VPS',
  'VPS address': 'Адрес VPS',
  'Outbound traffic uses the VPS network directly (no smoltcp fail-closed virtual NIC).':
    'Исходящий трафик идёт через сеть VPS напрямую (без виртуальной NIC smoltcp fail-closed).',
  'Host Vault proxy': 'Vault-прокси с хоста',
  'API keys stay strictly in host RAM and are injected over an authenticated SSH reverse tunnel.':
    'API-ключи хранятся только в памяти этого компьютера и подставляются через защищённый обратный SSH-туннель.',
  'Bridge listening TCP servers on the VPS to 127.0.0.1 on this computer over SSH.':
    'Проброс слушающих TCP-портов VPS на 127.0.0.1 этого компьютера по SSH.',
  'Open Ports': 'Открыть Порты',
  'Per-VM WireGuard, SOCKS5, and Tor fail-closed exits require a KVM microVM.':
    'Выходы WireGuard, SOCKS5 и Tor в режиме fail-closed требуют микро-VM (KVM).',
  'One-way SSH tunnel (this computer 127.0.0.1 → VPS loopback). The VPS still cannot reach this computer or its network.':
    'Односторонний SSH-туннель (127.0.0.1 этого компьютера → loopback VPS). VPS не имеет доступа к этому компьютеру и его сети.',
  'Requires microVM (KVM)': 'Требует микро-VM (KVM)',
  'Direct VPS mode: browser traffic exits directly through the VPS network (no smoltcp fail-closed exit). Hardware MIDR_EL1 and Font ISO mounts require a KVM microVM.':
    'Режим Direct VPS: трафик браузера идёт напрямую через сеть VPS (без smoltcp fail-closed). Аппаратный MIDR_EL1 и Font ISO требуют микро-VM (KVM).',
  'Direct VPS mode (no /dev/kvm)': 'Режим Direct VPS (без /dev/kvm)',
  'Direct VPS mode (Advanced)': 'Режим Direct VPS (Расширенно)',
  'Run 1 profile directly on this server without a KVM microVM.':
    'Запустить 1 профиль напрямую на этом сервере без микро-VM KVM.',
  'Remote servers support full KVM microVMs or Direct VPS mode (1 profile per standard Linux VPS without /dev/kvm).':
    'Удалённые серверы поддерживают полные микро-VM на KVM или режим Direct VPS (1 профиль на обычный Linux VPS без /dev/kvm).',
  'No servers yet. Connect a Linux KVM server for multiple isolated microVMs, or any Linux VPS without KVM for Direct VPS mode (1 profile per VPS).':
    'Серверов пока нет. Подключите Linux-сервер с KVM для нескольких микро-VM или любой Linux VPS без KVM в режиме Direct VPS (1 профиль на VPS).',
  '1 VPS = 1 profile. Active: VPS isolation, .git/hooks quarantine, host Vault proxy & Request journal, Terminal, Files, Projects, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Unavailable: multi-profile microVMs, VM sizing/encryption, fail-closed smoltcp exit & hardware Device Identity.':
    '1 VPS = 1 профиль. Работает: изоляция VPS, карантин .git/hooks, Vault-прокси с хоста и журнал запросов, Терминал, Файлы, Проекты, Порты, Процессы, Сейф, ИИ-агенты и браузер Camoufox в userspace. Недоступно: несколько микро-VM, настройка/шифрование диска VM, fail-closed выход smoltcp и аппаратная персона.',
  'Direct VPS mode (1 profile per VPS): runs directly on the server with host Vault proxy & Request journal, .git/hooks quarantine, Terminal, Files, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Uses the VPS network directly; microVM sizing, disk encryption & hardware Device Identity require KVM.':
    'Режим Direct VPS (1 профиль на VPS): работает напрямую на сервере с Vault-прокси с хоста и журналом запросов, карантином .git/hooks, Терминалом, Файлами, Портами, Процессами, Сейфом, ИИ-агентами и браузером Camoufox в userspace. Используется сеть VPS напрямую; настройка ресурсов VM, шифрование диска и аппаратная персона требуют KVM.',
  '«{name}» runs in Direct VPS mode and already hosts «{existing}» (1 profile per VPS).':
    'Сервер «{name}» работает в режиме Direct VPS и уже занят профилем «{existing}» (1 профиль на VPS).',
  '{feature} is not available in Direct VPS mode.':
    '{feature} недоступно в режиме Direct VPS.',
  'Connected as root': 'Подключение под root',
  'Machines can run as root, or you can create a dedicated non-root anclav user without sudo.':
    'Машины могут работать под root, либо можно создать отдельного пользователя anclav без sudo.',
  'Edit server': 'Изменить сервер',
  'Keep current key': 'Оставить текущий ключ',
  'Changing host, port, user, or key resets the connection check.':
    'Изменение адреса, порта, пользователя или ключа сбрасывает проверку подключения.',
  'No ready servers yet': 'Готовых серверов пока нет',
  'Delete the profiles on this server before changing its address or login.':
    'Удалите профили на этом сервере перед изменением его адреса или логина.',
  'Add server…': 'Добавить сервер…',
  'Requires KVM microVM (unavailable in Direct VPS mode).':
    'Требуется микро-VM KVM (недоступно в режиме Direct VPS).',
  'Requires gocryptfs on this server.': 'На этом сервере требуется gocryptfs.',
  'Search saved proxies…': 'Поиск сохранённых прокси…',
  'No matching proxies': 'Подходящих прокси нет',
}
