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
  'Stopped while unused': 'Остановлен без дела',
  'Machines': 'Машины',
  'Stop unused machines': 'Останавливать машины без дела',
  'With no terminal, ssh session, browser, install or sync, a machine stops by itself.':
    'Если нет ни терминала, ни ssh-сессии, ни браузера, ни установки, ни синхронизации, машина остановится сама.',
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
  'Host: {host} free · Recommended: {recommended}': 'Компьютер: {host} свободно · Рекомендуется: {recommended}',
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
}
