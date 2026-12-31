/* Encrypted `.anclav` profile export & import strings — Russian (`ru.ts`). */
export const ruBundle: Record<string, string> = {
  // Bundle errors (`bundle-words.ts`).
  'Passphrase must be at least {min} characters.': 'Кодовая фраза должна содержать не менее {min} символов.',
  'Passphrase is too long.': 'Кодовая фраза слишком длинная.',
  'This file is not a valid anclav profile package.': 'Этот файл не является корректным пакетом профиля anclav.',
  'This profile package was created by a newer version of anclav.': 'Этот пакет профиля создан более новой версией anclav.',
  'Wrong passphrase or damaged profile package.': 'Неверная кодовая фраза или повреждённый пакет профиля.',
  'This profile package exceeds the allowed size limit.': 'Этот пакет профиля превышает допустимый размер.',
  'Symbolic links cannot be used for profile packages.': 'Символические ссылки нельзя использовать для пакетов профилей.',
  'Machine disk export is only available for profiles on this computer.': 'Экспорт диска машины доступен только для профилей на этом компьютере.',
  'Machine disk export is not supported for encrypted profiles.': 'Экспорт диска машины не поддерживается для зашифрованных профилей.',
  'Choose the profile package file again.': 'Выберите файл пакета профиля ещё раз.',

  // Machine events (`event-words.ts`).
  'Profile exported with disk': 'Профиль экспортирован с диском',
  'Profile exported': 'Профиль экспортирован',
  'Profile imported with disk': 'Профиль импортирован с диском',
  'Profile imported': 'Профиль импортирован',

  // Export dialog.
  'Export…': 'Экспорт…',
  'Export profile': 'Экспорт профиля',
  'Exported «{name}» ({size})': 'Экспортировано «{name}» ({size})',
  'Exporting…': 'Экспортирую…',
  'Choose location & export': 'Выбрать место и экспортировать',
  'Exports an encrypted .anclav package with this profile’s settings, network exit, modules and device identity. Project paths on this computer are excluded.':
    'Экспортирует зашифрованный пакет .anclav с настройками профиля, сетевым выходом, модулями и данными устройства. Пути к папкам проектов на этом компьютере не включаются.',
  'Only available for profiles on this computer.': 'Доступно только для профилей на этом компьютере.',
  'Stop the machine first to include its disk safely.': 'Сначала остановите машину, чтобы безопасно включить её диск.',
  'No disk image has been created for this profile yet.': 'Для этого профиля образ диска ещё не создан.',
  'Use v1 for older versions of anclav': 'Использовать v1 для старых версий anclav',
  'Older versions of anclav cannot open v2 packages.': 'Старые версии anclav не открывают пакеты v2.',
  'Exporting in v1 can take longer and produce a larger file.': 'Экспорт в v1 может занять больше времени, а файл может получиться больше.',
  'Older versions may still reject disks over 64 GiB.': 'Старые версии могут отклонить диск объёмом больше 64 ГиБ даже в формате v1.',
  'Disk capacity exceeds {limit} GiB. You can export the profile without the disk.': 'Ёмкость диска превышает {limit} ГиБ. Можно экспортировать профиль без диска.',
  '{size} on disk (compressed inside the package).': '{size} на диске (сжимается внутри пакета).',
  'Include saved credentials and proxy auth': 'Включить сохранённые учётные данные и доступ к прокси',
  'Proxy passwords, WireGuard keys, provider API keys, secret variables, and Profile Vault logins & 2FA codes.':
    'Пароли прокси, ключи WireGuard, API-ключи провайдеров, секретные переменные, а также логины и коды 2FA из хранилища профиля.',
  'Include machine disk and browser data': 'Включить диск машины и данные браузера',
  'At least {min} characters. Needed to unlock this package on import.':
    'Не менее {min} символов. Понадобится для расшифровки пакета при импорте.',
  'Passphrases do not match.': 'Кодовые фразы не совпадают.',
  'Passphrase': 'Кодовая фраза',
  'Show the passphrase': 'Показать кодовую фразу',
  'Hide the passphrase': 'Скрыть кодовую фразу',
  'Confirm passphrase': 'Подтвердите кодовую фразу',

  // Import dialog.
  'Imported «{name}»': 'Импортирован «{name}»',
  'Import profile': 'Импорт профиля',
  'Review the unlocked package before creating a new profile.': 'Проверьте содержимое пакета перед созданием нового профиля.',
  'Choose an encrypted .anclav package and enter its passphrase.': 'Выберите зашифрованный пакет .anclav и введите кодовую фразу.',
  'Back': 'Назад',
  'Importing…': 'Импортирую…',
  'Unlocking…': 'Расшифровываю…',
  'Unlock package': 'Открыть пакет',
  'Package file': 'Файл пакета',
  'No file selected': 'Файл не выбран',
  'Change…': 'Изменить…',
  'Choose file…': 'Выбрать файл…',
  'Included ({n} item)|Included ({n} items)': 'Включено ({n} элемент)|Включено ({n} элемента)|Включено ({n} элементов)',
  'Not included': 'Не включено',
  '{capacity} capacity · {allocated} on the source disk': 'Ёмкость {capacity} · на исходном диске занято {allocated}',
  'I trust this package and want to unpack the large disk. This may take a long time.': 'Я доверяю этому пакету и хочу распаковать большой диск. Это может занять много времени.',
  'Not enough free space to import the machine disk. Free up space and try again.': 'Недостаточно места для импорта диска машины. Освободите место и повторите попытку.',
  'The disk is larger than expected. Reopen the package and check its capacity.': 'Диск больше, чем ожидалось. Снова откройте пакет и проверьте ёмкость диска.',
  'Original name': 'Исходное имя',
  'Exported': 'Экспортирован',
  '{cores} cores · {memory} · {disk} disk': '{cores} ядер · {memory} · диск {disk}',
  'Saved credentials': 'Сохранённые учётные данные',
  'Machine disk': 'Диск машины',
  'Always creates a new profile without overwriting existing ones.': 'Всегда создаёт новый профиль, не перезаписывая существующие.',
  'This full disk was exported on {source} and cannot boot on {target}. Re-export in User data only mode for cross-OS transfer.':
    'Этот полный диск собран под {source} и не запустится на {target}. Для переноса между разными ОС экспортируйте профиль в режиме «Только данные».',
  'Close the browser in this profile before exporting user data.': 'Сначала закройте браузер в этом профиле перед экспортом данных.',
  'This disk was not shut down cleanly. Start the machine first to export user data.': 'Этот диск не был чисто размонтирован. Запустите машину, чтобы экспортировать данные.',
  'Start the machine first to export its user data.': 'Сначала запустите машину, чтобы экспортировать данные пользователя.',
  'This profile has no user data to export yet.': 'В этом профиле пока нет данных пользователя для экспорта.',
  'For transferring to a computer with the same architecture. Includes OS, apps, browser and files · {size} on disk.':
    'Для переноса на компьютер с таким же процессором. Включает систему, программы, браузер и файлы · {size} на диске.',
  'For transferring between different operating systems (macOS ↔ Windows ↔ Linux). Moves browser profile, cookies, files and accounts without the OS disk.':
    'Для переноса между разными ОС и процессорами (macOS ↔ Windows ↔ Linux). Переносит браузер, куки, файлы и аккаунты без системного диска.',
  'Close the browser in this profile first so cookies and history are saved cleanly.':
    'Сначала закройте браузер в профиле, чтобы куки и история сохранились без повреждений.',
  'No user data has been created for this profile yet.': 'Для этого профиля данные пользователя ещё не созданы.',
  'What to include': 'Что включить в пакет',
  'Full profile (with machine disk)': 'Полный профиль (с диском машины)',
  'User data only (for other OS)': 'Только данные (для других ОС)',
  'Cross-OS': 'Другие ОС',
  'Settings only': 'Только настройки',
  'Profile configuration, network exit, modules and keys. Creates a fresh machine on import.':
    'Конфигурация профиля, сетевой выход, модули и ключи. При импорте создастся чистая машина.',
  'Included ({size}) · restores on first start (works on any OS)':
    'Включены ({size}) · восстановятся при первом запуске (подходит для любой ОС)',
  'User data': 'Данные пользователя',
  'User data holds every account’s folder, also those a copy does not take: those go at its first start.':
    'Данные пользователя содержат папки всех аккаунтов, включая те, которые копия не берёт: они удалятся при первом запуске.',
  'Profile exported with user data': 'Профиль экспортирован с данными пользователя',
  'Profile imported with user data': 'Профиль импортирован с данными пользователя',
}
