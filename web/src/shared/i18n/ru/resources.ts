/* Russian for what the computer really gives the machines: a profile's
   Resources tab, its usage, idle machines, old images. */
export const ruResources: Record<string, string> = {
  // Old guest images (Settings → Guest image).
  'Delete old images': 'Удалить старые образы',
  'Delete old images automatically': 'Удалять старые образы сами',
  'After an import, images no machine and no profile needs are deleted.':
    'После импорта удаляются образы, которые не нужны ни одной машине и ни одному профилю.',
  'Old images': 'Старые образы',
  'Freed {size}': 'Освобождено {size}',
  'Resources': 'Ресурсы',
  // Machines nobody uses (Settings → Machines, a row's state).
  'Machines': 'Машины',
  'Stop unused machines': 'Останавливать машины без дела',
  'Stops machines automatically after inactivity. Tracks real network, CPU, terminal and SSH I/O, file sync, and installs — idle open terminals or background IDE connections do not keep a machine awake.':
    'Останавливает машины автоматически при простое. Учитывает реальный трафик, загрузку ЦП, ввод-вывод терминала и SSH, синхронизацию файлов и установки — пустой открытый терминал или фоновое подключение IDE не мешают остановке.',
  'Auto-stop': 'Автоостановка',
  'Idle status': 'Статус простоя',
  'Keep awake': 'Не усыплять',
  'Keep awake enabled': 'Автоостановка отключена для этого профиля',
  'Idle timer starts when running': 'Таймер простоя запустится после старта',
  'Prevent this machine from stopping automatically while idle.':
    'Запретить автоматическую остановку этой машины при простое.',
  'Automatic stop does not apply to Direct VPS machines.':
    'Автоостановка не применяется к машинам Direct VPS.',
  'Auto-stop ready': 'Автоостановка активна',
  'Auto-stop off': 'Автоостановка выкл.',
  'Idle': 'Простой',
  'Stops in {time}': 'Остановится через {time}',
  'Snoozed · stops in {time}': 'Отложено · остановится через {time}',
  'Stopping in {time}': 'Остановка через {time}',
  'Stopping soon': 'Скоро остановится',
  'Active\u0004idle': 'Активна',
  'Active · {reason}': 'Активна · {reason}',
  'network traffic': 'сетевой трафик',
  'CPU {n}%': 'ЦП {n}%',
  'CPU load': 'нагрузка ЦП',
  'SSH activity': 'активность SSH',
  'terminal input': 'ввод в терминале',
  'browser activity': 'активность браузера',
  'file sync': 'синхронизация файлов',
  'installing': 'установка',
  'port traffic': 'трафик портов',
  'snoozed': 'отложено',
  '{n}s': '{n}с',
  '{n}m': '{n}м',
  '{n}h': '{n}ч',
  '{h}h {m}m': '{h}ч {m}м',
  '<1m': '<1м',
  '+30 min': '+30 мин',
  'Auto-stop warning': 'Предупреждение об автоостановке',
  'No activity detected. Extend the timer or keep this machine awake.':
    'Активность не обнаружена. Продлите таймер или запретите автоостановку этой машины.',
  'Stop after': 'Остановить через',
  '{n} minute|{n} minutes': '{n} минуту|{n} минуты|{n} минут',
  'Give memory back': 'Возвращать память',
  'After a few minutes unused a machine returns the memory it holds for nothing; the next browser start takes a moment longer.':
    'Через несколько минут без дела машина возвращает память, которую держит зря; следующий запуск браузера чуть дольше.',
  // What machines and the app use now.
  '{memory} · CPU {cpu} %': '{memory} · ЦП {cpu} %',
  'Uses now': 'Занимает сейчас',
  'What the machine takes of this computer’s memory and processor right now.':
    'Сколько памяти и процессора этого компьютера машина занимает прямо сейчас.',
  'The app {app} · machines {machines}': 'Приложение {app} · машины {machines}',
  // The rows that choose cores, memory and disk.
  'The machine may take the whole processor.': 'Машина может занять весь процессор.',
  'More than this computer can give without slowing down.':
    'Больше, чем компьютер может отдать без замедления.',
  'More than this computer has free on its disk: if the machine fills it, the space runs out.':
    'Больше, чем свободно на диске компьютера: если машина заполнит диск, место закончится.',
  'Custom value…': 'Своё значение…',
  'Enter a number.': 'Введите число.',
  'Enter a whole number.': 'Введите целое число.',
  'Enter a number above zero.': 'Введите число больше нуля.',
  'Write the unit as MB or GB.': 'Единица — МБ или ГБ.',
  'From {min} to {max}': 'От {min} до {max}',
  'At least {min}': 'Не меньше {min}',
  'At most {max}': 'Не больше {max}',
  'Unit: {unit}': 'Единица: {unit}',
  'cores': 'ядер',
  'GB': 'ГБ',
  'MB': 'МБ',
  'A real limit: cores of this computer the machine may use.':
    'Настоящий предел: сколько ядер этого компьютера может занять машина.',
  'A real limit: the most of this computer’s memory the machine may take.':
    'Настоящий предел: сколько памяти этого компьютера машина может занять самое большее.',
  'This computer: {host} free · Recommended: {recommended}': 'Компьютер: {host} свободно · Рекомендуется: {recommended}',
  'Use recommended': 'Рекомендуемые',
  'Recommended: {specs}': 'Рекомендуется: {specs}',
  // In-place local disk encryption (Resources → Environment encryption).
  'Protect this profile’s disk with AES-256 encryption on this computer.':
    'Защитите диск этого профиля шифрованием AES-256 на этом компьютере.',
  'Encrypt environment…': 'Зашифровать среду…',
  'Enable when creating a server profile.': 'Включается при создании серверного профиля.',
  'All files, apps, and browser data in «{name}» are preserved inside an AES-256 encrypted container on this computer.':
    'Все файлы, приложения и данные браузера в «{name}» сохранятся внутри зашифрованного контейнера AES-256 на этом компьютере.',
  'The encryption key is stored automatically in anclav’s vault — no extra password to remember.':
    'Ключ шифрования автоматически хранится в хранилище anclav — запоминать отдельный пароль не нужно.',
  'One-way conversion; if interrupted, your existing disk stays untouched.':
    'Необратимое преобразование; если процесс прервётся, исходный диск останется нетронутым.',
  'Any existing unencrypted snapshots for this profile will be removed after encryption completes.':
    'Все существующие незашифрованные снимки этого профиля будут удалены после завершения шифрования.',
  'Currently using {size} on disk.': 'Сейчас занимает {size} на диске.',
  'Encrypting…': 'Шифрование…',
  'Environment encrypted': 'Среда зашифрована',
  'Environment encrypted, but some unencrypted leftovers could not be removed. Check the profile folder.':
    'Среда зашифрована, но некоторые незашифрованные остатки не удалось удалить. Проверьте папку профиля.',
  // APFS CoW disk snapshots (Resources → Snapshots).
  'Snapshots': 'Снимки диска',
  'New snapshot': 'Новый снимок',
  'Instant copy-on-write backup of this profile’s disk.': 'Мгновенная копия диска этого профиля (copy-on-write).',
  'Snapshot label': 'Название снимка',
  'Taking…': 'Создание…',
  'Take snapshot': 'Сделать снимок',
  'Loading snapshots': 'Загрузка снимков',
  'No snapshots yet. Take a snapshot before risky changes to roll back in one click.':
    'Снимков пока нет. Сделайте снимок перед рискованными изменениями, чтобы откатиться в один клик.',
  'Restoring…': 'Восстановление…',
  'Restore': 'Восстановить',
  'Delete snapshot': 'Удалить снимок',
  'Restore snapshot?': 'Восстановить снимок?',
  'Restore snapshot {name}? Current disk changes since then will be replaced.':
    'Восстановить снимок «{name}»? Текущие изменения на диске с того момента будут заменены.',
  'Delete snapshot?': 'Удалить снимок?',
  'Delete snapshot «{name}»? This cannot be undone.': 'Удалить снимок «{name}»? Это действие нельзя отменить.',
  'Snapshot created': 'Снимок создан',
  'Back up the current disk first?': 'Сначала сохранить текущий диск?',
  'Back up and restore': 'Сохранить и восстановить',
  'The older snapshot {name} has no recorded disk size and may be incomplete. anclav will back up the current disk before restoring this snapshot.': 'В старом снимке «{name}» не указан размер диска. Снимок может быть неполным. Перед восстановлением anclav сохранит текущий диск в отдельном снимке.',
  'The disk image is empty or its size differs from the snapshot record.': 'Образ диска пуст или его размер отличается от указанного в снимке.',
  'Restore did not finish. You can find backup {id} in the snapshot list.': 'Восстановление не завершено. Резервную копию {id} можно найти в списке снимков.',
  'Snapshot restored. The previous disk is in the snapshot list.': 'Снимок восстановлен. Предыдущий диск доступен в списке снимков.',
  'Snapshot restored': 'Снимок восстановлен',
  'Snapshot deleted': 'Снимок удалён',
  'This snapshot is not there any more.': 'Этого снимка больше нет.',
  'This snapshot identifier is not valid.': 'Недопустимый идентификатор снимка.',
  'Give the snapshot a label or leave it blank.': 'Укажите название снимка или оставьте поле пустым.',
  'A snapshot label is at most {max} characters.': 'Название снимка — не длиннее {max} символов.',
  'A snapshot label cannot hold control characters.': 'Название снимка не может содержать управляющие символы.',
  'A profile can keep at most {max} snapshots.': 'В профиле может храниться не более {max} снимков.',
  'Start the machine once to initialize its disk before creating a snapshot.':
    'Запустите машину один раз, чтобы создать её диск перед снятием снимка.',
  'This snapshot does not match the profile’s current encryption setting.':
    'Этот снимок не соответствует текущим настройкам шифрования профиля.',
  'The encrypted container is still mounted. Stop the machine and try again.':
    'Зашифрованный контейнер всё ещё подключён. Остановите машину и повторите попытку.',
  'Snapshots are only available for local profiles.': 'Снимки доступны только для локальных профилей.',
  'Encryption setting changed since this snapshot.': 'Настройка шифрования изменилась после создания этого снимка.',
  'Stop & encrypt': 'Остановить и зашифровать',
  'Wait for the machine to finish changing state.': 'Дождитесь завершения смены состояния машины.',
  'Stops this machine cleanly and converts its disk to an AES-256 encrypted container.': 'Корректно остановит машину и перенесёт её диск в зашифрованный контейнер AES-256.',
  'Stops the machine briefly, takes an instant copy-on-write backup, and starts it again.': 'Ненадолго остановит машину, мгновенно сделает снимок copy-on-write и снова её запустит.',
  'Stop & take snapshot': 'Остановить и сделать снимок',
  'Stop & restore': 'Остановить и восстановить',
  'Stop the machine and restore snapshot {name}? Current disk changes since then will be replaced.': 'Остановить машину и восстановить снимок «{name}»? Текущие изменения на диске с того момента будут заменены.',
  'Timed out waiting for the machine to stop.': 'Истекло время ожидания остановки машины.',
  // Browser sleep, inactive tab discard & laptop power (ADR 0033 Stage 2).
  'Sleep idle browser': 'Усыплять неактивный браузер',
  'Closes the profile browser after its window is closed for the chosen time. Tabs restore next time; works on Direct VPS too.':
    'Закрывает браузер профиля через выбранное время после закрытия его окна. Вкладки восстановятся при следующем открытии; работает и на Direct VPS.',
  'Sleep browser after': 'Усыплять браузер через',
  'Unload inactive tabs': 'Выгружать неактивные вкладки',
  'Unloads background tabs to save memory. Skips pinned, audible, and active call tabs; sleeping tabs show a subtle dashed ring.':
    'Выгружает фоновые вкладки для экономии памяти. Не трогает закреплённые, со звуком и активные звонки; спящие вкладки отмечены тонким пунктирным кольцом.',
  'Unload tabs after': 'Выгружать вкладки через',
  'Power': 'Питание',
  'Shorter idle timeout on battery': 'Короче таймер простоя от батареи',
  'Uses a shorter idle timeout for local machines when this computer runs on battery.':
    'Сокращает время простоя для локальных машин, когда этот компьютер работает от батареи.',
  'Turn on Stop unused machines above to use a shorter battery timeout.':
    'Включите «Останавливать машины без дела» выше, чтобы использовать сокращённый таймер от батареи.',
  'Stop on battery after': 'Останавливать от батареи через',
  'Stop local machines on low battery': 'Останавливать локальные машины при низком заряде',
  'Stops local machines without Keep awake when unplugged; remote servers are never affected.':
    'Останавливает локальные машины без режима «Не усыплять» при работе от батареи; удалённые серверы не затрагиваются.',
  'Below {n}%': 'Ниже {n}%',
  // Host resource pressure sidebar notice (ADR 0033 Stage 3).
  'High memory usage': 'Высокая нагрузка на память',
  'High CPU load': 'Высокая нагрузка на ЦП',
  'High system load': 'Высокая нагрузка системы',
  'Only {free} free on this computer’s disk. Free up space or stop unused machines to avoid write errors.':
    'На диске этого компьютера свободно только {free}. Освободите место или остановите неиспользуемые машины, чтобы избежать ошибок записи.',
  'This computer’s disk is nearly full. Free up space or stop unused machines to avoid write errors.':
    'Диск этого компьютера почти заполнен. Освободите место или остановите неиспользуемые машины, чтобы избежать ошибок записи.',
  'anclav machines are loading the processor': 'Машины anclav нагружают процессор',
  'Processor busy with other programs': 'Процессор занят другими программами',
  'anclav machines are using a lot of memory': 'Машины anclav занимают много памяти',
  'Memory taken by other programs': 'Память занята другими программами',
  'This computer’s processor is under sustained heavy load.':
    'Процессор этого компьютера длительно нагружен.',
  'anclav machines are using {part} of this computer’s processor. Stop one you don’t need to restore responsiveness.':
    'Машины anclav занимают {part} процессора этого компьютера. Остановите ненужную, чтобы вернуть отзывчивость.',
  'The processor is loaded both by anclav machines ({part} of it) and by other programs. Stopping a machine you don’t need will help only partly.':
    'Процессор нагружают и машины anclav ({part} от него), и другие программы. Остановка ненужной машины поможет лишь частично.',
  'This computer is loaded by other programs: anclav machines use {part} of the processor. Close programs you don’t need.':
    'Компьютер загружен другими программами: машины anclav занимают {part} процессора. Закройте ненужные программы.',
  'This computer is running low on memory.':
    'На этом компьютере заканчивается оперативная память.',
  'anclav machines are holding {part} of this computer’s memory. Stop one you don’t need to free memory.':
    'Машины anclav занимают {part} памяти этого компьютера. Остановите ненужную, чтобы освободить память.',
  'Memory is taken both by anclav machines ({part} of it) and by other programs. Stopping a machine you don’t need will help only partly.':
    'Память занимают и машины anclav ({part} от неё), и другие программы. Остановка ненужной машины поможет лишь частично.',
  'Memory is taken by other programs: anclav machines hold {part} of it. Close programs you don’t need.':
    'Память занята другими программами: машины anclav занимают {part} от неё. Закройте ненужные программы.',
  'less than 1%': 'меньше 1%',
  '{n}%': '{n}%',
  '{memory} of memory': '{memory} памяти',
  '{memory} of memory · processor {cpu}': '{memory} памяти · процессор {cpu}',
  'Dismiss notice': 'Скрыть уведомление',
  'Until it clears': 'Пока не спадёт',
  'For 1 hour': 'На 1 час',
  'Until tomorrow': 'До завтра',
  'bridge to this computer': 'мост к компьютеру',
  // Automatic stop reasons, persistent stop notice, and profile resource cards.
  'Stopped due to inactivity': 'Остановлена из-за бездействия',
  'Stopped due to low battery': 'Остановлена из-за низкого заряда батареи',
  'Stopped due to low battery ({percent}%)': 'Остановлена из-за низкого заряда батареи ({percent}%)',
  'Stopped with an error': 'Остановлена с ошибкой',
  'Stopped due to inactivity; its disk and files are kept': 'Остановлена из-за бездействия; диск и файлы сохранены',
  'Stopped due to low battery; its disk and files are kept': 'Остановлена из-за низкого заряда батареи; диск и файлы сохранены',
  'Stopped due to low battery ({percent}%); its disk and files are kept': 'Остановлена из-за низкого заряда батареи ({percent}%); диск и файлы сохранены',
  'Hide this notice': 'Скрыть это уведомление',
  'It was stopped due to low battery; start it again': 'Остановлена из-за низкого заряда батареи; запустить снова',
  'Processor use of this machine over the last 5 minutes': 'Загрузка процессора этой машины за последние 5 минут',
  'Memory this machine takes from this computer over the last 5 minutes': 'Память, которую эта машина занимает на компьютере за последние 5 минут',
  'Space this profile takes on disk out of its limit': 'Место, которое этот профиль занимает на диске из заданного предела',
  'This profile runs directly on your server': 'Этот профиль работает напрямую на вашем сервере',
  'Snapshot pages': 'Страницы снимков',
  'Back up the current disk before restoring this older snapshot.':
    'Создайте резервный снимок текущего диска перед восстановлением этого старого снимка.',
}
