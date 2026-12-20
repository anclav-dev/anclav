/* Russian for the core's failures (`shared/core-errors.ts`; part of `../ru.ts`). */
export const ruErrors: Record<string, string> = {
  'Something went wrong.': 'Что-то пошло не так.',
  'Something went wrong inside the app.': 'Что-то пошло не так внутри приложения.',
  'This profile is not there any more.': 'Этого профиля больше нет.',
  'A profile named «{name}» exists already.': 'Профиль «{name}» уже есть.',
  'Give the profile a name.': 'Дайте профилю имя.',
  'A profile name is at most {max} characters.': 'Имя профиля — не длиннее {max} символов.',
  'A profile name cannot hold line breaks or other control characters.':
    'В имени профиля не может быть переносов строк и других управляющих символов.',
  'Up to 63 lowercase letters, digits and «-», not first or last.':
    'До 63 строчных латинских букв, цифр и «-»; «-» не первым и не последним.',
  'Up to 32 lowercase letters, digits, «-» and «_», starting with a letter.':
    'До 32 строчных латинских букв, цифр, «-» и «_»; первой — буква.',
  '«{name}» is a system account: choose another name.': '«{name}» — системная учётная запись: выберите другое имя.',
  'Not a time zone, such as Europe/Berlin or UTC.': 'Это не часовой пояс — например, Europe/Berlin или UTC.',
  'Not a language setting, such as en_US.UTF-8.': 'Это не настройка языка — например, en_US.UTF-8.',
  'Cores must be between 1 and {max}.': 'Ядер — от 1 до {max}.',
  'Memory must be between {min} and {max}.': 'Память — от {min} до {max}.',
  'The disk must be between {min} and {max}.': 'Диск — от {min} до {max}.',
  'The disk is {have} and cannot shrink to {want}: what was written to it stays.':
    'Диск — {have}, уменьшить его до {want} нельзя: записанное на нём остаётся.',
  'This CPU model is not in the list.': 'Такой модели процессора нет в списке.',
  'Implementer 0x61 is Apple: the machine would show who made this computer.':
    'Производитель 0x61 — это Apple: машина показала бы, кто сделал этот компьютер.',
  'The machine is running: stop it first.': 'Машина работает: сначала остановите её.',
  'The machine is stopped: start it first.': 'Машина остановлена: сначала запустите её.',
  'The machine did not answer in time.': 'Машина не ответила вовремя.',
  'The machine is already starting or stopping.': 'Машина уже запускается или останавливается.',
  'The machine takes this change only when it starts again. Nothing was changed.': 'Машина примет это изменение только после нового запуска. Ничего не изменено.',
  'The machine was started by an older version of anclav: it can do this once it starts again (on a server, once its server part is updated in Settings → Integrations → Remote servers).':
    'Машина запущена старой версией anclav: это заработает после её следующего запуска (на сервере — после обновления серверной части в Настройках → Интеграции → Удалённые серверы).',
  'This machine was started by an older version of anclav. Restart it to open the browser.':
    'Машина запущена старой версией anclav. Перезагрузите её, чтобы открыть браузер.',
  'The browser is not installed in this profile: install it in its Browser tab.':
    'В этом профиле браузер не установлен: установите его на вкладке «Браузер».',
  'The machine started without the browser: restart it to use the browser.':
    'Машина запущена без браузера: перезапустите её, чтобы пользоваться браузером.',
  'The part of anclav that runs machines is missing ({path}). Install anclav again.':
    'Не хватает части anclav, которая запускает машины ({path}). Установите anclav заново.',
  'A part of anclav that ssh needs is missing ({path}). Install anclav again.':
    'Не хватает части anclav, нужной для ssh ({path}). Установите anclav заново.',
  'The machine did not start.': 'Машина не запустилась.',
  'The last sync of {projects} did not finish: its newest changes are only on the machine’s disk. Start and stop the machine to sync them.':
    'Последняя синхронизация {projects} не закончилась: самые новые изменения есть только на диске машины. Запустите и остановите машину, чтобы их синхронизировать.',
  'anclav cannot tell whether this profile’s last project sync finished: its disk is encrypted and locked. Start the machine and stop it to sync, then delete it. To delete it anyway, run «anclav rm {id} --force» in a terminal: changes not yet synced to this computer are lost.':
    'anclav не может узнать, закончилась ли последняя синхронизация проектов этого профиля: его диск зашифрован и закрыт. Запустите и остановите машину, чтобы синхронизировать, затем удалите профиль. Чтобы удалить его всё равно, выполните «anclav rm {id} --force» в терминале: изменения, ещё не синхронизированные на этот компьютер, будут потеряны.',
  'This data was changed by a newer anclav (data format {format}; this one knows up to {own}), so nothing was changed. Update anclav. To go back to this version on purpose, run «anclav doctor --downgrade-data» in a terminal: what only the newer version knows is then lost.':
    'Эти данные изменила более новая версия anclav (формат данных {format}; эта знает до {own}), поэтому ничего не изменено. Обновите anclav. Чтобы намеренно вернуться к этой версии, выполните «anclav doctor --downgrade-data» в терминале: то, что знает только новая версия, будет потеряно.',
  'anclav cannot read its settings file ({file}), so machines are not started and their routes are not checked. Fix the file (a copy is kept beside it), or update anclav if a newer version wrote it. Removing it instead turns the global entry hop and every other setting back to the defaults.':
    'anclav не может прочитать файл настроек ({file}), поэтому машины не запускаются и их маршруты не проверяются. Исправьте файл (рядом сохранена копия) или обновите anclav, если его записала более новая версия. Если удалить файл, общий входной узел и все остальные настройки вернутся к значениям по умолчанию.',
  'Another anclav is moving your secrets or changing how they are kept. Try again when it finishes.':
    'Другой процесс anclav переносит ваши секреты или меняет способ их хранения. Повторите, когда он закончит.',
  'Some profile folders cannot be read ({folders}), so nothing was removed.':
    'Некоторые папки профилей не читаются ({folders}), поэтому ничего не удалено.',
  'There is no project «{name}» any more.': 'Проекта «{name}» больше нет.',
  'A project name is 1–64 letters, digits, «.», «_» or «-», not starting with «.».':
    'Имя проекта — от 1 до 64 латинских букв, цифр, «.», «_» или «-», не с «.» в начале.',
  'The project’s folder must be a full path.': 'Папка проекта должна быть задана полным путём.',
  '«{path}» is not there any more.': '«{path}» больше нет.',
  '«{path}» is not a folder.': '«{path}» — не папка.',
  'A name to skip is a name, *.ext or prefix*, without «/».': 'Что пропускать — имя, *.ext или prefix*, без «/».',
  'The profile has a project named «{name}» already.': 'В профиле уже есть проект «{name}».',
  '{folder} is inside the folder of project «{project}», or holds it.':
    '{folder} лежит в папке проекта «{project}» или содержит её.',
  '{folder} holds your whole home folder: choose a folder inside it.':
    '{folder} содержит всю домашнюю папку: выберите папку внутри неё.',
  'A project cannot be inside anclav’s own data or hold it.':
    'Проект не может лежать в собственных данных anclav или содержать их.',
  '{folder} holds keys or the system’s data: choose another folder.':
    'В {folder} лежат ключи или данные системы: выберите другую папку.',
  'Choose the folder again.': 'Выберите папку ещё раз.',
  '«{path}» is not a file of the project.': '«{path}» — не файл проекта.',
  'Finder could not show it.': 'Finder не смог это показать.',
  'File Explorer could not show it.': 'Проводник не смог это показать.',
  'The file manager could not show it.': 'Файловый менеджер не смог это показать.',
  'No «*.» needed: {host} blocks every name under it already.': '«*.» не нужно: {host} блокирует и все имена под ним.',
  'Type a host name of two parts or more, such as telemetry.example.com.':
    'Введите имя хоста из двух частей и больше — например, telemetry.example.com.',
  '{host} is too broad to block: it is a public suffix or holds a coding tool’s own service. Name the telemetry host itself.':
    '{host} слишком широкий, чтобы его блокировать: это общий суффикс или на нём собственный сервис инструмента. Укажите сам хост телеметрии.',
  'An environment variable is NAME=value in plain characters.':
    'Переменная окружения — ИМЯ=значение простыми символами.',
  '{host} is blocked by the {preset} preset: turn the preset off to allow it.':
    '{host} блокируется переключателем «Отключить телеметрию {preset}»: выключите его, чтобы разрешить хост.',
  '{host} is not on the block list.': '{host} нет в списке блокировки.',
  'Type the proxy’s address as host:port.': 'Введите адрес прокси как хост:порт.',
  'The proxy’s host must be a host name or an IP address.': 'Хост прокси — имя хоста или IP-адрес.',
  'The proxy’s port must be between 1 and 65535.': 'Порт прокси — от 1 до 65535.',
  'The user and password must be 1–255 characters without control characters.':
    'Пользователь и пароль — от 1 до 255 символов, без управляющих.',
  'Type the password for this user.': 'Введите пароль для этого пользователя.',
  'Paste a proxy line: there is nothing to read.': 'Вставьте строку прокси: читать нечего.',
  'Paste one line: the text has several.': 'Вставьте одну строку: в тексте их несколько.',
  'The proxy type must be http://, socks5://, socks5h:// or socks://.':
    'Тип прокси — http://, socks5://, socks5h:// или socks://.',
  'https:// proxies are not supported: use http:// or socks5://.':
    'Прокси с https:// не поддерживаются: возьмите http:// или socks5://.',
  'The line has no port: add it as host:port.': 'В строке нет порта: добавьте его как хост:порт.',
  'A % in the user or password needs two hex digits after it; a % itself is %25.':
    'После % в пользователе или пароле нужны две шестнадцатеричные цифры; сам знак % пишется как %25.',
  'The line is not like host:port, user:pass@host:port or host:port:user:pass.':
    'Строка не похожа на хост:порт, пользователь:пароль@хост:порт или хост:порт:пользователь:пароль.',
  'The password was given twice.': 'Пароль указан дважды.',
  'The exit’s password or keys are missing from the secret store: set the exit again.':
    'Пароля или ключей выхода нет в хранилище секретов: задайте выход заново.',
  'This WireGuard file cannot be used: {problem}': 'Этот файл WireGuard не подходит: {problem}',
  'This screen size is not one the browser offers.': 'Такого размера экрана у браузера нет.',
  'A page to open must be an http or https address.': 'Открыть можно только адрес http или https.',
  'The browser’s screen is closed.': 'Экран браузера закрыт.',
  'An API key is 8–512 letters, digits and «_ - . : /», on one line.':
    'API-ключ — от 8 до 512 латинских букв, цифр и «_ - . : /» в одну строку.',
  '{harness} reads no API key: it can only sign in.': '{harness} не читает API-ключ: можно только войти.',
  '{harness} is not installed in this profile.': '{harness} не установлен в этом профиле.',
  'The terminal has ended.': 'Терминал завершился.',
  'Terminal did not open.': 'Терминал не открылся.',
  'The clipboard could not be read.': 'Не удалось прочитать буфер обмена.',
  'Keep the log at least a day.': 'Храните журнал хотя бы день.',
  'The machine has no way out to the network.': 'У машины нет выхода в сеть.',
  'The machine could not be set up.': 'Не удалось подготовить машину.',
  'The machine’s network stopped: nothing it sends gets out. Restart the machine.':
    'Сеть машины остановилась: ничего из неё не выходит. Перезапустите машину.',
  'The part of anclav that runs the machine stopped unexpectedly. Restart the machine.':
    'Часть anclav, которая запускает машину, неожиданно остановилась. Перезапустите машину.',
  'The system in the machine did not answer as it started. Restart the machine.':
    'Система в машине не ответила при запуске. Перезапустите машину.',
  'The system in the machine could not start what anclav needs. Restart the machine.':
    'Система в машине не смогла запустить то, что нужно anclav. Перезапустите машину.',
  'The machine stopped as it started.': 'Машина остановилась во время запуска.',
  'anclav could not read how this machine stands.': 'anclav не смог узнать состояние этой машины.',
  'The project is larger than its limit of {limit} GB.': 'Проект больше своего предела в {limit} ГБ.',
  'This computer’s disk is nearly full: the sync waits for space.':
    'Диск этого компьютера почти заполнен: синхронизация ждёт места.',
  '«{path}» changed differently on both sides: settle it with git on one side.':
    '«{path}» изменился по-разному с обеих сторон: разберитесь с ним через git на одной из сторон.',
  'The sync cannot reach the machine; it tries again.': 'Синхронизация не может достучаться до машины; она пробует снова.',
  'The sync with the machine broke off; it tries again.': 'Синхронизация с машиной прервалась; она пробует снова.',
  'The sync stopped working. Restart the machine.': 'Синхронизация перестала работать. Перезапустите машину.',
  'The project folder on this computer is missing or empty: nothing is synced, and nothing in the machine is deleted, until it is back.':
    'Папки проекта на этом компьютере нет или она пуста: ничего не синхронизируется и ничего в машине не удаляется, пока она не вернётся.',
  'Another folder, without most of the project’s files, is where the project folder was on this computer: nothing is synced, and nothing in the machine is deleted, until the project folder is back.':
    'Где была папка проекта на этом компьютере, теперь другая папка, без большинства файлов проекта: ничего не синхронизируется и ничего в машине не удаляется, пока папка проекта не вернётся.',
  '«{path}» from this computer is not in the machine yet, so the git objects it replaces are kept there until it is.':
    '«{path}» с этого компьютера ещё не в машине, поэтому git-объекты, которые он заменяет, остаются там, пока он не появится.',
  '«{path}» from the machine is not on this computer yet, so the git objects it replaces are kept here until it is.':
    '«{path}» из машины ещё не на этом компьютере, поэтому git-объекты, которые он заменяет, остаются здесь, пока он не появится.',
  '{n} file deleted on this computer is not deleted in the machine yet: so much at once may be a folder not fully there. If it stays deleted for 10 minutes, the machine follows.|{n} files deleted on this computer are not deleted in the machine yet: so many at once may be a folder not fully there. If they stay deleted for 10 minutes, the machine follows.':
    '{n} файл, удалённый на этом компьютере, ещё не удалён в машине: столько сразу может значить, что папка видна не целиком. Если он останется удалённым 10 минут, машина последует.|{n} файла, удалённых на этом компьютере, ещё не удалены в машине: столько сразу может значить, что папка видна не целиком. Если они останутся удалёнными 10 минут, машина последует.|{n} файлов, удалённых на этом компьютере, ещё не удалены в машине: столько сразу может значить, что папка видна не целиком. Если они останутся удалёнными 10 минут, машина последует.',
  '{n} file the machine deleted is not deleted on this computer yet: so much at once may be a project being cloned again. If it stays deleted for 10 minutes, this computer follows, keeping a copy in the project’s recovery folder.|{n} files the machine deleted are not deleted on this computer yet: so many at once may be a project being cloned again. If they stay deleted for 10 minutes, this computer follows, keeping copies in the project’s recovery folder.':
    '{n} файл, удалённый машиной, ещё не удалён на этом компьютере: столько сразу может значить, что проект клонируют заново. Если он останется удалённым 10 минут, этот компьютер последует, сохранив копию в папке восстановления проекта.|{n} файла, удалённых машиной, ещё не удалены на этом компьютере: столько сразу может значить, что проект клонируют заново. Если они останутся удалёнными 10 минут, этот компьютер последует, сохранив копии в папке восстановления проекта.|{n} файлов, удалённых машиной, ещё не удалены на этом компьютере: столько сразу может значить, что проект клонируют заново. Если они останутся удалёнными 10 минут, этот компьютер последует, сохранив копии в папке восстановления проекта.',
  '«{path}» could not be synced: the machine’s disk is full. It is tried again later.':
    '«{path}» не синхронизирован: диск машины заполнен. Попытка будет повторена позже.',
  '«{path}» could not be synced: this computer’s disk is full. It is tried again later.':
    '«{path}» не синхронизирован: диск этого компьютера заполнен. Попытка будет повторена позже.',
  '«{path}» could not be synced: its name is too long for the machine. Rename it on this computer.':
    '«{path}» не синхронизирован: имя слишком длинное для машины. Переименуйте его на этом компьютере.',
  '«{path}» could not be synced: its name is too long for this computer. Rename it in the machine.':
    '«{path}» не синхронизирован: имя слишком длинное для этого компьютера. Переименуйте его в машине.',
  '«{path}» could not be synced: the machine may not write there.':
    '«{path}» не синхронизирован: машине нельзя писать в это место.',
  '«{path}» could not be synced: this computer does not allow writing there.':
    '«{path}» не синхронизирован: этот компьютер не разрешает писать в это место.',
  '«{path}» was not deleted or replaced on this computer: the copies kept of what the machine changed in the last day are full. Look at them in the project’s recovery folder.':
    '«{path}» не удалён и не заменён на этом компьютере: место для копий того, что машина изменила за последние сутки, закончилось. Посмотрите их в папке восстановления проекта.',
  '«{path}» was not deleted or replaced on this computer: it is larger than the copies kept of what the machine changes may be, so it could not be kept. If that is what you meant, delete or replace it on this computer yourself.':
    '«{path}» не удалён и не заменён на этом компьютере: он больше, чем может занимать место для копий того, что меняет машина, поэтому его копию сохранить нельзя. Если так и задумано, удалите или замените его на этом компьютере сами.',
  '«{path}» could not be synced; it is tried again later.':
    '«{path}» не синхронизирован; попытка будет повторена позже.',
  'Your account on this computer could not be read, so nothing is synced.':
    'Не удалось прочитать вашу учётную запись на этом компьютере, поэтому ничего не синхронизируется.',
  'A name is 1–32 lower-case letters, digits and «-», starting with a letter.':
    'Имя — от 1 до 32 строчных латинских букв, цифр и «-», начиная с буквы.',
  'The address must be https, without a login, query or fragment.': 'Адрес должен быть https, без логина, параметров и «#».',
  'This address is on this computer or its network: choose that place.':
    'Этот адрес на этом компьютере или в его сети: выберите такое место.',
  'Plain http only to a server on this computer or in its network, with its port.':
    'Обычный http — только к серверу на этом компьютере или в его сети, с портом.',
  'The address is not where the chosen place says.': 'Адрес не совпадает с выбранным местом.',
  'A model id is letters, digits and «. _ : / @ + -».': 'Id модели — латинские буквы, цифры и «. _ : / @ + -».',
  'Too many models for one endpoint.': 'Слишком много моделей.',
  'Too many endpoints in this profile.': 'Слишком много своих моделей в профиле.',
  'The profile already has an endpoint with this name.': 'В профиле уже есть модель с таким именем.',
  'Another server of this computer or its network uses this port.': 'Этот порт уже занят другим сервером.',
  'Claude Code speaks only the Anthropic API.': 'Claude Code работает только с API Anthropic.',
  'A header name uses letters, digits and «-»; its value must be plain ASCII.': 'Имя заголовка — буквы, цифры и «-»; значение — обычный ASCII.',
  'Too many custom headers for one endpoint.': 'Слишком много заголовков для одного эндпоинта.',
  'The endpoint answered with something that is not a model list.': 'Ответ не похож на список моделей.',
  'No such endpoint.': 'Такой модели нет.',
  'Claude Code uses this endpoint: switch it to Anthropic first.':
    'Claude Code использует эту модель: сначала переключите его на Anthropic.',
  'A name is capital letters, digits and «_», starting with a letter.':
    'Имя — заглавные латинские буквы, цифры и «_», начиная с буквы.',
  'This variable belongs to the system: choose another name.': 'Эта переменная системная: выберите другое имя.',
  'This variable is set by a provider’s or an endpoint’s key.': 'Эту переменную задаёт ключ провайдера или модели.',
  'A value is visible characters on one line, without spaces.': 'Значение — видимые символы в одну строку, без пробелов.',
  'This folder is not there any more.': 'Этой папки больше нет.',
  'A folder named «{name}» exists already.': 'Папка «{name}» уже есть.',
  'Give the folder a name.': 'Дайте папке имя.',
  'A folder name is at most {max} characters.': 'Имя папки — не длиннее {max} символов.',
  'A folder name cannot hold line breaks or other control characters.':
    'В имени папки не может быть переносов строк и других управляющих символов.',
  'Choose one of the folder colours.': 'Выберите один из цветов папки.',
  'You can keep at most {max} folders.': 'Можно создать не больше {max} папок.',
  'This template is not there any more.': 'Этого шаблона больше нет.',
  'A template named «{name}» exists already.': 'Шаблон «{name}» уже есть.',
  'Give the template a name.': 'Дайте шаблону название.',
  'A template name is at most {max} characters.': 'Название шаблона — не длиннее {max} символов.',
  'A template name cannot hold line breaks or other control characters.':
    'В названии шаблона не может быть переносов строк и других управляющих символов.',
  'You can keep at most {max} templates.': 'Можно сохранить не больше {max} шаблонов.',
  'The pinned IP must be a valid IPv4 or IPv6 address.': 'Привязанный IP должен быть корректным адресом IPv4 или IPv6.',
  'The pinned country must be a two-letter country code.': 'Привязанная страна должна быть двухбуквенным кодом страны.',
  'The computer bridge trust digest must be 64 lowercase hexadecimal characters.': 'Контрольная сумма доверия моста к компьютеру должна состоять из 64 строчных шестнадцатеричных символов.',
  'Build scripts changed since the last scan. Review the updated scripts and approve again.': 'Скрипты сборки изменились с момента последней проверки. Проверьте обновлённые скрипты и одобрите их снова.',
  '«{tool}» is not a program name.': '«{tool}» — не имя программы.',
  'The target address must be an http or https address.': 'Целевой адрес должен начинаться с http или https.',
  'Too many cookies in the session transfer.': 'Слишком много cookie в переносе сессии.',
  'The session transfer payload is too large.': 'Размер данных переноса сессии слишком велик.',
  'The session transfer contains an invalid cookie.': 'Перенос сессии содержит некорректный cookie.',
  'The profile’s browser did not close in time for cookie import.': 'Браузер профиля не успел закрыться для импорта cookie.',
  'A Chrome extension ID must be 32 lowercase letters from a to p.': 'Идентификатор расширения Chrome должен состоять из 32 строчных букв от a до p.',
  'A Firefox add-on ID must be name@domain or a UUID in curly braces.': 'Идентификатор дополнения Firefox должен быть в формате name@domain или UUID в фигурных скобках.',
  'A WireGuard exit cannot be chained over a TCP entry hop.': 'Выход WireGuard нельзя направить через TCP-узел входа.',
  'A WireGuard exit cannot be chained over a WireGuard entry hop.': 'Выход WireGuard нельзя направить через узел входа WireGuard.',
  'An SSH server entry hop is not available for remote profiles.': 'SSH-сервер в качестве узла входа недоступен для удалённых профилей.',
  'A server identifier must be 16 lowercase hexadecimal characters.':
    'Идентификатор сервера должен состоять из 16 строчных шестнадцатеричных символов.',
  'The SSH public key must be a single line starting with ssh-ed25519.':
    'Публичный ключ SSH должен быть одной строкой и начинаться с ssh-ed25519.',
  'Could not prepare «{name}» for the server part.':
    'Не удалось подготовить «{name}» к установке серверной части.',
  'Could not upload the server part to «{name}».':
    'Не удалось загрузить серверную часть на «{name}».',
  'Could not unpack the server part on «{name}».':
    'Не удалось распаковать серверную часть на «{name}».',
  'Could not install the server part on «{name}».':
    'Не удалось установить серверную часть на «{name}».',
  'Could not remove the server part from «{name}».':
    'Не удалось удалить серверную часть с «{name}».',
  'Could not create the anclav user on «{name}».':
    'Не удалось создать пользователя anclav на «{name}».',
  'The project contains a symlink pointing outside the project folder. Remove or replace it, then try again.':
    'В проекте есть символическая ссылка, указывающая за пределы папки проекта. Удалите или замените её и попробуйте снова.',
  'The project contains a hard-linked file, which cannot be approved for the computer bridge. Replace it with a regular copy, then try again.':
    'В проекте есть файл с жёсткой ссылкой, который нельзя одобрить для моста к компьютеру. Замените его обычной копией и попробуйте снова.',
  'The project contains a special file such as a socket or device node. Remove it from the project folder, then try again.':
    'В проекте есть специальный файл, например сокет или файл устройства. Удалите его из папки проекта и попробуйте снова.',
  'The project folder path is not valid for the computer bridge. Re-add the project folder and try again.':
    'Путь к папке проекта не подходит для моста к компьютеру. Добавьте папку проекта заново и попробуйте снова.',
  'The project’s build scripts could not be read. Check that the project folder exists and is accessible, then try again.':
    'Не удалось прочитать скрипты сборки проекта. Проверьте, что папка проекта существует и доступна, и попробуйте снова.',
  'This external app is not supported.': 'Это внешнее приложение не поддерживается.',
  '{name} is not installed on this computer.': '{name} не установлено на этом компьютере.',
  'The folder path inside the machine is not valid.': 'Недопустимый путь к папке внутри машины.',
  'Move anclav.app to Applications before connecting external apps over SSH.':
    'Переместите anclav.app в папку «Программы» перед подключением внешних приложений по SSH.',
  'Move the anclav AppImage to a folder of your own before connecting other apps.':
    'Переместите AppImage anclav в свою папку перед подключением других приложений.',
  'Start anclav from its AppImage file before connecting other apps.':
    'Запустите anclav из файла AppImage перед подключением других приложений.',
  'anclav could not write its launcher in its data folder. Make sure the folder can be written, then restart anclav.':
    'anclav не смог записать свой запускатель в папку данных. Проверьте, что в эту папку можно писать, и перезапустите anclav.',
  'Could not open {name}.': 'Не удалось открыть {name}.',
  'Could not open the external app.': 'Не удалось открыть внешнее приложение.',
  'A Hardware ID is a 32-bit hex value whose architecture digit is f, such as 0x413fd0c1.': 'Аппаратный ID — 32-битное шестнадцатеричное число с цифрой архитектуры f, например 0x413fd0c1.',
  'There is no VM runtime yet: import one in Settings → Machines.': 'Образа системы ещё нет: импортируйте его в Настройках → Машины.',
  'The VM runtime was built for another version of anclav: import the new one in Settings → Machines.': 'Образ системы собран для другой версии anclav: импортируйте новый в Настройках → Машины.',
  'This machine’s VM runtime has no Browser component: import the new VM runtime in Settings → Machines, then restart the machine.': 'В образе системы этой машины нет компонента браузера: импортируйте новый образ в Настройках → Машины и перезапустите машину.',
  'The downloaded VM runtime failed its check and was not used. Try again later.': 'Загруженный образ системы не прошёл проверку и не был использован. Попробуйте позже.',
  'Not enough free disk space for the VM runtime: {need} needed, {free} free.': 'Недостаточно свободного места для образа системы: нужно {need}, свободно {free}.',
  'Browser releases could not be found on GitHub.': 'Не удалось найти релизы браузера на GitHub.',
  'The browser download exceeded the allowed size limit.': 'Загрузка браузера превысила допустимый предел размера.',
  'The downloaded browser package failed its checksum check and was not used.': 'Загруженный пакет браузера не прошёл проверку контрольной суммы и не был использован.',
  'The downloaded browser file is not a valid archive.': 'Загруженный файл браузера не является корректным архивом.',
  'This name belongs to a provider or an AI agent: choose another.': 'Это имя занято провайдером или ИИ-агентом: выберите другое.',
  '{folder} holds files already: choose another place.': 'В {folder} уже есть файлы: выберите другое место.',
}
