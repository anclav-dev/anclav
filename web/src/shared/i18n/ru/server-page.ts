/* Russian for a server's page and its new profile (part of `../ru.ts`):
   connection ways, swap, the server part's version, Direct VPS users. */
export const ruServerPage: Record<string, string> = {
  'A proxy URL or host:port:user:pass; it is saved to your proxy list.':
    'Адрес прокси или host:port:user:pass — он сохранится в ваш список прокси.',
  'A server can go through another of your servers that is reached without a further server, and not through itself.':
    'Сервер может подключаться через другой ваш сервер, к которому приложение подключается без ещё одного сервера, и не через самого себя.',
  'A server is reached directly, through Tor, a proxy, a WireGuard tunnel, or another of your servers.':
    'К серверу подключаются напрямую, через Tor, прокси, туннель WireGuard или через другой ваш сервер.',
  'Add new…':
    'Добавить новый…',
  'Check for update':
    'Проверить обновление',
  'Choose a proxy':
    'Выберите прокси',
  'Choose a server':
    'Выберите сервер',
  'Could not turn swap off on «{name}».':
    'Не удалось выключить swap на «{name}».',
  'No other servers yet':
    'Других серверов пока нет',
  'Other servers are reached through this one ({servers}): change how they connect first.':
    'Через этот сервер подключаются другие ({servers}): сначала измените их подключение.',
  'The app connects to your other server first and goes on from there: this server sees that server’s address.':
    'Приложение сначала подключается к другому вашему серверу и уже с него — к этому: этот сервер видит адрес того сервера.',
  'The app’s own Tor client: the server sees a Tor exit’s address. The first connection can take a minute.':
    'Встроенный в приложение Tor: сервер видит адрес выходного узла Tor. Первое подключение может занять минуту.',
  'The server sees the proxy’s address, not this computer’s. Proxies come from your proxy list.':
    'Сервер видит адрес прокси, а не этого компьютера. Прокси берутся из вашего списка прокси.',
  'The server’s identity changed: compare it again.':
    'Сервер представляется иначе: сверьте его ключ ещё раз.',
  'This key has a passphrase, so the app cannot use it for this login. Pick another key or use the password.':
    'У этого ключа есть пароль, поэтому приложение не может войти им. Выберите другой ключ или войдите по паролю.',
  'This profile runs directly on the server, without its own virtual machine: one profile per server.':
    'Этот профиль работает прямо на сервере, без отдельной виртуальной машины: один профиль на сервер.',
  'Through Tor':
    'Через Tor',
  'Through a proxy':
    'Через прокси',
  'Through another server (SSH)':
    'Через другой сервер (SSH)',
  'Through server':
    'Через сервер',
  'Turn swap off':
    'Выключить swap',
  'Turn swap off on «{name}»?':
    'Выключить swap на «{name}»?',
  'Update to {v}':
    'Обновить до {v}',
  'Version {v} is installed: it is the latest.':
    'Установлена версия {v} — это последняя.',
  'Version {v} is installed; {next} is available.':
    'Установлена версия {v}; доступна {next}.',
  'has a passphrase: not usable here':
    'с паролем: здесь не подходит',
  'the other server':
    'другой сервер',
  'typed in':
    'введён вручную',
  '«{name}» logs in as root, so this profile will run as root on the server. A separate user is safer.':
    '«{name}» входит как root, поэтому профиль будет работать на сервере от root. Безопаснее отдельный пользователь.',
  '«{name}» logs in as {user}, but a Direct VPS profile runs under a separate user. Create that user on the server, or pick another server.':
    '«{name}» входит как {user}, а профиль Direct VPS работает под отдельным пользователем. Создайте этого пользователя на сервере или выберите другой сервер.',
  '«{name}» logs in without administrator rights, so the app cannot change this. Run the command under «More» on the server yourself.':
    '«{name}» входит без прав администратора, поэтому приложение не может это изменить. Выполните команду из раздела «Подробнее» на сервере сами.',
  '«{name}» logs in without administrator rights, so the app cannot turn swap off. Run this on the server:':
    '«{name}» входит без прав администратора, поэтому приложение не может выключить swap. Выполните на сервере:',
  '«{name}» logs in without administrator rights, so the app cannot finish wiping the swap files. Run this on the server:':
    '«{name}» входит без прав администратора, поэтому приложение не может до конца стереть swap-файлы. Выполните на сервере:',
  'First through a proxy of your list, then to the exit':
    'Сначала через прокси из вашего списка, затем к выходу',
  'On «{name}», {inSwap} MB is in swap and only {free} MB of memory is free: turning swap off now could stop programs there. Stop something on the server first, then try again.':
    'На «{name}» в swap {inSwap} МБ, а свободно только {free} МБ памяти: если выключить swap сейчас, там могут остановиться программы. Сначала остановите что-нибудь на сервере, потом попробуйте снова.',
  'Swap is off':
    'Swap выключен',
  'The app checks that what is in swap fits in memory, turns swap off now and keeps it off after restarts: the swap lines in /etc/fstab are commented out (a dated copy is kept), and swap files are wiped and removed. What a swap partition held stays on the disk; the app shows how to wipe it.':
    'Приложение проверит, что содержимое swap помещается в память, выключит swap сейчас и после перезагрузок: строки swap в /etc/fstab будут закомментированы (копия с датой сохранится), а swap-файлы будут затёрты и удалены. То, что было в swap-разделе, останется на диске — приложение покажет, как его стереть.',
  'What was in swap is still on these partitions of the server’s disk. To wipe one (everything on it is erased), run on the server:':
    'То, что было в swap, всё ещё лежит на этих разделах диска сервера. Чтобы стереть раздел (всё на нём будет удалено), выполните на сервере:',
  'Not set: reaches nothing':
    'Не задано: недоступен',
  'No way to reach this server is set, so the app reaches nothing there: pick one.':
    'Способ подключения к серверу не задан, поэтому приложение туда не подключается: выберите способ.',
  '«{name}» is one of your servers and is reached only through its route: its key is not read from here.':
    '«{name}» — ваш сервер, к нему подключаются только через его маршрут: ключ отсюда не читается.',
  'Use «{name}»': 'Взять «{name}»',
  'Only a Direct VPS profile runs as root; this profile runs in a machine of its own, so its user cannot be root.':
    'Под root работает только профиль Direct VPS; этот профиль работает в своей машине, поэтому его пользователь не может быть root.',
  'Swap files not wiped yet':
    'Swap-файлы не до конца стёрты',
  'Turning swap off stopped before its files were wiped: what was in memory is still on the server’s disk.':
    'Выключение swap прервалось до того, как его файлы были стёрты: то, что было в памяти, ещё лежит на диске сервера.',
  'Finish wiping':
    'Дочистить',

  // Remote connection progress stages.
  'Connecting over SSH…': 'Подключение по SSH…',
  'Connecting over SSH': 'Подключение по SSH',
  'Checking server part…': 'Проверка серверной части…',
  'Loading profile state…': 'Загрузка состояния профиля…',
  'Loading profile state': 'Загрузка состояния профиля',
  'Starting environment…': 'Запуск окружения…',
  'Forwarding local channels…': 'Проброс локальных каналов…',
  'Connecting to remote server…': 'Подключение к удалённому серверу…',
}
