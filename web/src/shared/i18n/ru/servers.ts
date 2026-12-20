/* Russian for the person's servers: Settings → Servers, «Add server», a new
   profile's location and the servers' errors (part of `../ru.ts`). */
export const ruServers: Record<string, string> = {
  'Servers': 'Серверы',
  'Beta': 'Бета',
  'Add server': 'Добавить сервер',
  "Couldn't load the servers": 'Не удалось загрузить серверы',
  'Loading the servers': 'Загрузка серверов',
  'State': 'Состояние',
  'Login': 'Вход',
  'Key «{name}» from {sshDir}': 'Ключ «{name}» из {sshDir}',
  'Start machines again after a reboot': 'Автозапуск машин после перезагрузки',
  'When the app reaches the server after it restarted, the machines that ran start again.':
    'Когда приложение снова достучится до перезагруженного сервера, работавшие машины запустятся снова.',
  'Server «{name}» restarted — {n} machine was running.|Server «{name}» restarted — {n} machines were running.':
    'Сервер «{name}» перезагрузился — работала {n} машина.|Сервер «{name}» перезагрузился — работали {n} машины.|Сервер «{name}» перезагрузился — работало {n} машин.',
  'Start them': 'Запустить их',
  'Dismiss': 'Скрыть',
  'Remove server': 'Удалить сервер',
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
  'Through a WireGuard tunnel': 'Через туннель WireGuard',
  'The server sees this computer’s address.': 'Сервер видит адрес этого компьютера.',
  'The server sees the WireGuard peer’s address, not this computer’s.':
    'Сервер видит адрес узла WireGuard, а не этого компьютера.',
  'kernel {v}': 'ядро {v}',
  '{size} free': 'свободно {size}',
  'No connection through {route}': 'Нет связи через {route}',
  'the proxy': 'прокси',
  'the WireGuard tunnel': 'туннель WireGuard',
  'The server does not let the app in': 'Сервер не пускает приложение',
  'Not Linux': 'Не Linux',
  'Machines run on Linux servers only.': 'Машины запускаются только на серверах с Linux.',
  'Another processor': 'Другой процессор',
  'Machines run on x86_64 and arm64 servers.': 'Машины запускаются на серверах x86_64 и arm64.',
  'No systemd for the user': 'Нет systemd для пользователя',
  'Little free space': 'Мало места',
  'Free at least 10 GB in the user’s home.': 'Освободите хотя бы 10 ГБ в домашней папке пользователя.',
  'A Linux KVM server for isolated microVMs, or any standard Linux VPS (no KVM) for Direct VPS mode.':
    'Linux-сервер с KVM для изолированных микро-ВМ или любой обычный Linux VPS (без KVM) в режиме Direct VPS.',
  'Host': 'Адрес сервера',
  'Port': 'Порт',
  'Key': 'Ключ',
  'New key in {store}': 'Новый ключ в «{store}»',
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
  'This is not available on a server yet.': 'Пока недоступно на сервере.',
  'This server is not there any more.': 'Этого сервера больше нет.',
  'Machines cannot run on «{name}»: check the server first.': 'На «{name}» машины не запустятся: сначала проверьте сервер.',
  '«{name}» cannot make a user for tunnels only (its login is neither root nor allowed sudo without a password), so it is an exit only for profiles on this computer.':
    '«{name}» не может создать пользователя только для туннелей (вход не root и без sudo без пароля), поэтому он годится как выход только для профилей на этом компьютере.',
  'Its server could not remove this profile. If the server is gone for good, «anclav rm {id} --forget-here» removes it from this computer only; what it kept on the server stays there.':
    'Сервер не смог удалить этот профиль. Если сервера больше нет, «anclav rm {id} --forget-here» удалит профиль только с этого компьютера; то, что он хранил на сервере, там и останется.',
  'Profiles live on this server ({profiles}): delete them first.':
    'На этом сервере есть профили ({profiles}): сначала удалите их.',
  'This server is the default entry hop: choose another default entry first.':
    'Этот сервер — входной узел по умолчанию: сначала выберите другой входной узел по умолчанию.',
  'Profiles use this server as their entry hop ({profiles}): choose another entry for them first.':
    'Профили используют этот сервер как входной узел ({profiles}): сначала выберите для них другой.',
  'The host is a name or an address: letters, digits, «.», «-» or «:».':
    'Адрес сервера — имя или IP: буквы, цифры, «.», «-» или «:».',
  'The user starts with a letter or «_» and has up to 32 lowercase letters, digits, «-» or «_».':
    'Имя пользователя начинается с буквы или «_», до 32 строчных букв, цифр, «-» или «_».',
  'A server name is 1–40 characters.': 'Имя сервера — от 1 до 40 символов.',
  'Choose a key from the list.': 'Выберите ключ из списка.',
  'The port is a number from 1 to 65535.': 'Порт — число от 1 до 65535.',
  'Choose the WireGuard configuration file again.': 'Выберите файл конфигурации WireGuard ещё раз.',
  'Local disk encryption is not available on this computer.':
    'Локальное шифрование диска недоступно на этом компьютере.',
  'The disk encryption key is missing from the secret store.':
    'Ключ шифрования диска отсутствует в хранилище секретов.',
  'The encrypted disk container could not be opened or locked.':
    'Не удалось открыть или заблокировать зашифрованный контейнер диска.',
  'Server «{name}» does not have gocryptfs and FUSE available.':
    'На сервере «{name}» недоступны gocryptfs и FUSE.',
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
  '«{name}» has a newer server part ({installed}) than this app ({app}): update anclav.':
    'У «{name}» серверная часть новее ({installed}), чем у этого приложения ({app}): обновите anclav.',
  '«{name}» has the server part {installed}, this app carries {app}: update the server part in Settings → Integrations → Remote servers, then start the machine.':
    'На «{name}» серверная часть {installed}, а это приложение несёт {app}: обновите серверную часть в Настройки → Интеграции → Удалённые серверы, затем запустите машину.',
  '«{name}» does not support custom CPU identity (requires arm64 Linux 6.15+).':
    'Сервер «{name}» не поддерживает кастомную идентификацию CPU (нужен arm64 Linux 6.15+).',
  'Install server part': 'Установить серверную часть',
  'Add {user} to the kvm group, then log in again:': 'Добавьте {user} в группу kvm, затем войдите заново:',
  'Machines run as the user’s services. Enable lingering for {user}:': 'Машины работают как пользовательские службы. Включите lingering для {user}:',
  'Connect a remote server': 'Подключить удалённый сервер',
  'No local VM runtime installed. Remote servers work without it.':
    'Локальный образ VM не установлен. Удалённые серверы работают без него.',
  'No VM runtime installed yet. Finish setup or connect a remote server.':
    'Образ VM ещё не установлен. Завершите настройку или подключите удалённый сервер.',
  'Direct VPS': 'Direct VPS',
  'Direct VPS · 1 profile': 'Direct VPS · 1 профиль',
  '1 profile per VPS': '1 профиль на VPS',
  'Server hardware': 'Железо сервера',
  'Uses VPS CPU, RAM, and disk directly. MicroVM resource sizing and microVM disk encryption require KVM.':
    'Использует CPU, RAM и диск VPS напрямую. Настройка ресурсов и шифрование диска микро-VM требуют KVM.',
  'Direct VPS network': 'Сеть Direct VPS',
  'VPS address': 'Адрес VPS',
  'Outbound traffic uses the VPS network directly (no smoltcp fail-closed virtual NIC).':
    'Исходящий трафик идёт через сеть VPS напрямую (без виртуальной NIC smoltcp fail-closed).',
  'Vault proxy on this computer': 'Vault-прокси на этом компьютере',
  'API keys stay only in this computer’s memory and are passed in over an authenticated SSH reverse tunnel.':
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
  'Direct VPS mode (Advanced)': 'Режим Direct VPS (Расширенно)',
  'Run 1 profile directly on this server without a KVM microVM.':
    'Запустить 1 профиль напрямую на этом сервере без микро-VM KVM.',
  'Direct VPS mode (1 profile per VPS): runs directly on the server with Vault proxy on this computer & Request journal, .git/hooks quarantine, Terminal, Files, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Uses the VPS network directly; microVM sizing, disk encryption & hardware Device Identity require KVM.':
    'Режим Direct VPS (1 профиль на VPS): работает напрямую на сервере с Vault-прокси на этом компьютере и журналом запросов, карантином .git/hooks, Терминалом, Файлами, Портами, Процессами, Сейфом, ИИ-агентами и браузером Camoufox в userspace. Используется сеть VPS напрямую; настройка ресурсов VM, шифрование диска и аппаратная персона требуют KVM.',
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
  'Could not add the app’s key on «{name}».':
    'Не удалось добавить ключ приложения на «{name}».',
  'The server did not accept this password.':
    'Сервер не принял этот пароль.',
  '«{name}» does not accept passwords. Add the app’s key to ~/.ssh/authorized_keys on the server yourself.':
    '«{name}» не принимает пароли. Добавьте ключ приложения в ~/.ssh/authorized_keys на сервере сами.',
  '«{name}» shows a different identity than at the first connection, so the app does not log in. If the server was reinstalled, remove it and add it again.':
    '«{name}» представляется иначе, чем при первом подключении, поэтому приложение не входит. Если сервер переустанавливали, удалите его и добавьте снова.',
  'Nothing answers at the address of «{name}». Check the host and the port.':
    'По адресу «{name}» никто не отвечает. Проверьте адрес и порт.',
  'Could not reach «{name}» through its proxy or tunnel.':
    'Не удалось подключиться к «{name}» через его прокси или туннель.',
  'The key was added, but «{name}» still does not accept it. Its SSH settings may read keys from another place.':
    'Ключ добавлен, но «{name}» всё ещё его не принимает. Возможно, SSH на сервере берёт ключи из другого места.',
  'Enter the password on one line.':
    'Введите пароль одной строкой.',
  'Could not log in to «{name}» to add the app’s key.':
    'Не удалось войти на «{name}», чтобы добавить ключ приложения.',
  'The server does not accept the app’s key yet':
    'Сервер пока не принимает ключ приложения',
  'The server accepts keys only, and not the app’s key yet':
    'Сервер принимает только ключи, а ключа приложения у него пока нет',
  'The server’s identity changed since the first connection':
    'Сервер представляется иначе, чем при первом подключении',
  'Nothing answers at this address and port':
    'По этому адресу и порту никто не отвечает',
  'Add the app’s key to the server':
    'Добавить ключ приложения на сервер',
  'Password of {user} on {host}':
    'Пароль {user} на {host}',
  'Used for this one login only, never saved.':
    'Нужен только для этого входа и не сохраняется.',
  'Add key':
    'Добавить ключ',
  'The server accepts keys only. Add this key to ~/.ssh/authorized_keys of {user} on the server, then check it:':
    'Сервер принимает только ключи. Добавьте этот ключ в ~/.ssh/authorized_keys пользователя {user} на сервере и проверьте его:',
  'The server accepts keys only. Add {path} to ~/.ssh/authorized_keys of {user} on the server, then check it.':
    'Сервер принимает только ключи. Добавьте {path} в ~/.ssh/authorized_keys пользователя {user} на сервере и проверьте его.',
  'A key kept in {store}; the app adds it to the server itself. Its public half:':
    'Ключ хранится в «{store}»; приложение само добавит его на сервер. Открытая часть:',
  'Copy the fingerprint':
    'Скопировать отпечаток',
  'Compare it with your hosting provider’s console, or run on the server:':
    'Сравните его с тем, что показывает консоль хостинга, или выполните на сервере:',
  'Copy the command':
    'Скопировать команду',
  'The app has not reached this server yet: check it first.':
    'Приложение ещё не связывалось с этим сервером: сначала проверьте его.',
  'Is this your server?':
    'Это ваш сервер?',
  'Confirmed: this is your server':
    'Подтверждено: это ваш сервер',
  'This is my server':
    'Это мой сервер',
  'The server does not accept the app’s key yet. The app can log in once and add it.':
    'Сервер пока не принимает ключ приложения. Приложение может один раз войти и добавить его.',
  'Log in once with':
    'Войти один раз',
  'My SSH key':
    'Моим SSH-ключом',
  'Logging in to {host} and adding the key…':
    'Вхожу на {host} и добавляю ключ…',
  'Key pair in {sshDir}':
    'Пара ключей в {sshDir}',
  'No key pairs in {sshDir}':
    'В {sshDir} нет пар ключей',
  'Loading…':
    'Загрузка…',
  'Only this key is offered; your SSH agent is not used.':
    'Предлагается только этот ключ; ваш SSH-агент не используется.',
  'System, fixes, the app’s part, login keys and the server’s identity':
    'Система, исправления, часть приложения, ключи входа и подлинность сервера',
  'Copy the public key':
    'Скопировать открытый ключ',
  'Server’s identity':
    'Подлинность сервера',
  'Its host key, pinned at the first connection: the app talks only to the server that has it.':
    'Его ключ хоста, запомненный при первом подключении: приложение говорит только с сервером, у которого он есть.',
  'What the server said':
    'Что ответил сервер',
  'On a server with virtualization each profile runs as its own virtual machine; on any other Linux server one profile runs directly (Direct VPS mode).':
    'На сервере с виртуализацией каждый профиль работает в своей виртуальной машине; на любом другом Linux-сервере один профиль работает прямо на нём (режим Direct VPS).',
  'No servers yet. Add a Linux server you rent: with virtualization it runs several profiles, each in its own virtual machine; without it, one profile.':
    'Серверов пока нет. Добавьте арендованный Linux-сервер: с виртуализацией на нём работает несколько профилей, каждый в своей виртуальной машине; без неё — один профиль.',
  'Add the key':
    'Добавить ключ',
  'No hardware virtualization (KVM)':
    'Нет аппаратной виртуализации (KVM)',
  'The server has no /dev/kvm, so profiles cannot run as separate virtual machines here; they run in Direct VPS mode instead. For virtual machines, choose a plan with KVM.':
    'На сервере нет /dev/kvm, поэтому профили не могут работать здесь в отдельных виртуальных машинах; они работают в режиме Direct VPS. Для виртуальных машин выберите тариф с KVM.',
  'The server has no /dev/kvm: profiles cannot run as separate virtual machines here. Choose a dedicated server or a plan with KVM.':
    'На сервере нет /dev/kvm: профили не могут работать здесь в отдельных виртуальных машинах. Выберите выделенный сервер или тариф с KVM.',
  'Virtualization not allowed for {user}':
    'Виртуализация недоступна для {user}',
  'The server has KVM, but {user} may not use it. Add {user} to the kvm group, then log in again:':
    'KVM на сервере есть, но {user} не может им пользоваться. Добавьте {user} в группу kvm и войдите снова:',
  'Machines would stop when you log out':
    'Машины остановятся, когда вы выйдете',
  'Installing the app’s part turns this off (Linux calls it «lingering»). If the server refuses, run for {user}:':
    'Установка части приложения это исправит (в Linux это называется «lingering»). Если сервер откажет, выполните для {user}:',
  'Add it once with the server’s password or your SSH key.':
    'Добавьте его один раз паролем сервера или своим SSH-ключом.',
  'Add it once with your SSH key.':
    'Добавьте его один раз своим SSH-ключом.',
  'If the server was reinstalled, remove it and add it again.':
    'Если сервер переустановили, удалите его и добавьте заново.',
  'Each profile runs here as its own virtual machine.':
    'Каждый профиль работает здесь в своей виртуальной машине.',
  'This server has no virtualization, so a profile runs directly on it (Direct VPS mode): one profile per server.':
    'На этом сервере нет виртуализации, поэтому профиль работает прямо на нём (режим Direct VPS): один профиль на сервер.',
  'Profiles cannot run on this server':
    'Профили не могут работать на этом сервере',
  'What to change is under «More».':
    'Что изменить — в разделе «Подробнее».',
  'Install the app’s part on the server to run profiles here':
    'Установите на сервер часть приложения, чтобы запускать здесь профили',
  'Almost ready':
    'Почти готово',
  'Ready in Direct VPS mode':
    'Готов в режиме Direct VPS',
  'Profiles cannot run here':
    'Профили здесь не запустятся',
  'Part not installed':
    'Часть не установлена',
  'Ready · Direct VPS':
    'Готов · Direct VPS',
  'Confirm that this is your server first: nothing was sent to it.':
    'Сначала подтвердите, что это ваш сервер: на него ничего не отправлено.',
  '«{name}» did not accept this key.':
    '«{name}» не принял этот ключ.',

  // Remote server updates and profile badges.
  'This server has a newer server part ({installed}) than this app ({app}): update anclav.': 'На этом сервере серверная часть новее ({installed}), чем у этого приложения ({app}): обновите anclav.',
  'This server has the server part {installed}, this app carries {app}: update the server part in Settings → Integrations → Remote servers, then start the machine.': 'На этом сервере серверная часть {installed}, а это приложение несёт {app}: обновите серверную часть в Настройки → Интеграции → Удалённые серверы, затем запустите машину.',
  'Remote server': 'Удалённый сервер',
  'Remote profile': 'Удалённый профиль',
  'Disk space used on the server hosting this profile': 'Место на диске сервера, на котором размещён этот профиль',
  'Direct VPS · check server to read disk': 'Direct VPS · проверьте сервер, чтобы прочитать диск',
  'Update server': 'Обновить сервер',
  'Open servers': 'Открыть серверы',
  'Updating…': 'Обновление…',
  'Check every server for a newer server part': 'Проверить все серверы на наличие новой серверной части',
  'Server part {v} is available.': 'Доступна серверная часть {v}.',
  'Server part updated.': 'Серверная часть обновлена.',
  'Server part updated. Restarting machine…': 'Серверная часть обновлена. Перезапускаем машину…',
  'Update server part and restart machine?': 'Обновить серверную часть и перезапустить машину?',
  'Update & restart': 'Обновить и перезапустить',
  'This updates the server part to {version} and restarts {name} automatically right after.': 'Серверная часть обновится до {version}, после чего {name} автоматически перезапустится.',
  'The running terminal and active task will stop.': 'Открытый терминал и активная задача будут остановлены.',
  'The running terminal will stop.': 'Открытый терминал будет остановлен.',
  'The active task will stop.': 'Активная задача будет остановлена.',
  'Server part update available ({version})': 'Доступно обновление серверной части ({version})',
  'Installed: {installed}. Update before restarting this machine.': 'Установлена: {installed}. Обновите перед перезапуском этой машины.',
  'Update the server part to match this version of anclav.': 'Обновите серверную часть, чтобы она соответствовала этой версии anclav.',
  'Could not reach any server to check for updates.': 'Не удалось подключиться ни к одному серверу для проверки обновлений.',
  'Checked reachable servers: all up to date ({n} unreachable).': 'Доступные серверы проверены: все актуальны (недоступно: {n}).',
  'All servers are up to date.': 'Все серверы обновлены до последней версии.',
  '{n} server update available.|{n} server updates available.': 'Доступно {n} обновление сервера.|Доступно {n} обновления серверов.|Доступно {n} обновлений серверов.',
  'Server pages': 'Страницы серверов',
}
