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
  'Included ({size})': 'Включено ({size})',
  'Original name': 'Исходное имя',
  'Exported': 'Экспортирован',
  '{cores} cores · {memory} · {disk} disk': '{cores} ядер · {memory} · диск {disk}',
  'Saved credentials': 'Сохранённые учётные данные',
  'Machine disk': 'Диск машины',
  'Always creates a new profile without overwriting existing ones.': 'Всегда создаёт новый профиль, не перезаписывая существующие.',
}
