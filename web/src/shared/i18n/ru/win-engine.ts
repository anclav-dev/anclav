export const ruWinEngine: Record<string, string> = {
  'WSL2 is not installed': 'WSL2 не установлен',
  'WSL2 is required on Windows. Run this command in PowerShell (Administrator), restart Windows, then re-check.':
    'Для работы на Windows требуется WSL2. Выполните эту команду в PowerShell (от имени администратора), перезагрузите Windows и проверьте снова.',
  'Restart and enable virtualization in BIOS': 'Перезагрузите ПК и включите виртуализацию в BIOS',
  'The Windows hypervisor is not running because CPU virtualization (VT-x / AMD-V) appears disabled in BIOS/UEFI. Enable it in firmware settings, boot Windows, then re-check.':
    'Гипервизор Windows не запущен, так как виртуализация CPU (VT-x / AMD-V), похоже, отключена в BIOS/UEFI. Включите её в настройках прошивки, загрузите Windows и проверьте снова.',
  'Restart Windows to finish WSL2 setup': 'Перезагрузите Windows для завершения настройки WSL2',
  'Virtual Machine Platform is enabled, but the Windows hypervisor is not active yet. Restart Windows once, or run this command in PowerShell (Administrator) and restart, then re-check.':
    'Платформа виртуальных машин включена, но гипервизор Windows ещё не активен. Перезагрузите Windows один раз или выполните эту команду в PowerShell (от имени администратора), перезагрузите ПК и проверьте снова.',
  'WSL2 update required': 'Требуется обновление WSL2',
  'Installed WSL ({version}) is too old for local microVMs. Run the update command in PowerShell, then re-check.':
    'Установленная версия WSL ({version}) слишком старая для локальных microVM. Выполните команду обновления в PowerShell и проверьте снова.',
  'Legacy WSL1 was detected. Update to modern WSL2 in PowerShell, then re-check.':
    'Обнаружен устаревший WSL1. Обновитесь до современного WSL2 в PowerShell и проверьте снова.',
  'Local WSL2 engine not initialized': 'Локальный движок WSL2 не инициализирован',
  'The local WSL2 engine is not initialized yet. Click Retry setup to import it.':
    'Локальный движок WSL2 ещё не инициализирован. Нажмите «Повторить настройку» для импорта.',
  'WSL2 engine failed ({stage})': 'Ошибка движка WSL2 ({stage})',
  'WSL2 engine error': 'Ошибка движка WSL2',
  'Could not start the local WSL2 engine. Click Retry setup to try again.':
    'Не удалось запустить локальный движок WSL2. Нажмите «Повторить настройку», чтобы попробовать снова.',
  'WSL2 Windows interop must be blocked': 'Необходимо отключить interop с Windows в WSL2',
  'WSL2 Windows interop is enabled in anclav-engine, allowing Linux processes to launch Windows binaries. Set enabled=false under [interop] in /etc/wsl.conf, run "wsl --shutdown", then re-check. Warning: never run "wsl --unregister anclav-engine" unless you have exported your profile bundles and recovery key — it permanently deletes all local profiles, VM disks, and vault.enc.':
    'В anclav-engine включён interop с Windows, позволяющий процессам Linux запускать программы Windows. Задайте enabled=false в секции [interop] файла /etc/wsl.conf, выполните "wsl --shutdown" и проверьте снова. Предупреждение: никогда не выполняйте "wsl --unregister anclav-engine", пока не экспортируете архивы профилей и ключ восстановления — эта команда безвозвратно удалит все локальные профили, диски VM и vault.enc.',
  'anclav is locked': 'anclav заблокирован',
  'All machines were stopped and the vault key was cleared from WSL2 memory. Click Unlock to reconnect.':
    'Все машины остановлены, а ключ хранилища очищен из памяти WSL2. Нажмите «Разблокировать», чтобы переподключиться.',
  'WSL2 engine disconnected': 'Движок WSL2 отключён',
  'Connection to the WSL2 engine was interrupted. anclav is reconnecting automatically, or click Retry to reconnect now.':
    'Соединение с движком WSL2 прервалось. anclav переподключается автоматически, либо нажмите «Повторить», чтобы подключиться сейчас.',
  'Starting WSL2 engine…': 'Запуск движка WSL2…',
  'First-time setup or WSL2 startup can take up to 30 seconds.':
    'Первичная настройка или запуск WSL2 может занять до 30 секунд.',
  'FUSE device unavailable in WSL2': 'Устройство FUSE недоступно в WSL2',
  'Local microVMs are ready, but /dev/fuse is missing in WSL2 so FUSE mounts may be limited. Updating WSL2 usually restores /dev/fuse.':
    'Локальные microVM готовы к работе, но /dev/fuse отсутствует в WSL2, поэтому FUSE-монтирование может быть ограничено. Обновление WSL2 обычно восстанавливает /dev/fuse.',
  'Remote servers only on Windows 10': 'На Windows 10 доступны только удалённые серверы',
  'Local microVMs require Windows 11 (x64, build 22000+) for nested KVM; detected build {build}. Remote servers work fully on Windows 10.':
    'Локальные microVM требуют Windows 11 (x64, сборка 22000+) для вложенного KVM; обнаружена сборка {build}. Удалённые серверы полностью работают на Windows 10.',
  'Remote servers only on {arch}': 'На {arch} доступны только удалённые серверы',
  'Local nested KVM microVMs require x64 Windows 11. Remote servers work fully on this device.':
    'Локальные microVM с вложенным KVM требуют Windows 11 x64. Удалённые серверы полностью работают на этом устройстве.',
  'Hardware virtualization disabled in BIOS': 'Аппаратная виртуализация отключена в BIOS',
  'VT-x / AMD-V is turned off in BIOS/UEFI firmware. Enable virtualization in BIOS for local microVMs; remote servers work now.':
    'VT-x / AMD-V отключена в настройках BIOS/UEFI. Включите виртуализацию в BIOS для локальных microVM; удалённые серверы работают уже сейчас.',
  'Nested virtualization disabled in .wslconfig': 'Вложенная виртуализация отключена в .wslconfig',
  'Press Win+R and run the command below to edit .wslconfig, remove nestedVirtualization=false (or set it to true) under [wsl2], run "wsl --shutdown", then re-check. Remote servers work now.':
    'Нажмите Win+R и выполните команду ниже для редактирования .wslconfig, удалите nestedVirtualization=false (или задайте true) в секции [wsl2], выполните "wsl --shutdown" и проверьте снова. Удалённые серверы работают уже сейчас.',
  'AMD nested KVM blocked by Core Isolation': 'Вложенный KVM на AMD заблокирован изоляцией ядра',
  'Windows Core Isolation (Memory Integrity / VBS) is blocking nested AMD-V in WSL2. Turn off Memory Integrity in Windows Security and restart for local microVMs; remote servers work now.':
    'Изоляция ядра Windows (Целостность памяти / VBS) блокирует вложенный AMD-V в WSL2. Отключите целостность памяти в Безопасности Windows и перезагрузите ПК для локальных microVM; удалённые серверы работают уже сейчас.',
  'Permission denied on /dev/kvm': 'Нет прав доступа к /dev/kvm',
  '/dev/kvm exists in WSL2 but is not writable by anclav. Shut down WSL2 and re-check so permissions re-initialize; remote servers work now.':
    '/dev/kvm есть в WSL2, но недоступен на запись для anclav. Остановите WSL2 и проверьте снова для сброса прав; удалённые серверы работают уже сейчас.',
  'Nested KVM unavailable': 'Вложенный KVM недоступен',
  'Nested KVM (/dev/kvm) is unavailable. Enable virtualization (VT-x/SVM) in BIOS or nested virtualization on your host for local microVMs; remote servers work now.':
    'Вложенный KVM (/dev/kvm) недоступен. Включите виртуализацию (VT-x/SVM) в BIOS или вложенную виртуализацию на хосте для локальных microVM; удалённые серверы работают уже сейчас.',
  'Retry setup': 'Повторить настройку',
  'System check details': 'Подробности проверки системы',
  'Hide system check details': 'Скрыть подробности проверки',
  'Windows OS': 'ОС Windows',
  'Build {build}': 'Сборка {build}',
  'Windows hypervisor': 'Гипервизор Windows',
  'Not running': 'Не запущен',
  'BIOS virtualization': 'Виртуализация BIOS',
  'Disabled (VT-x / AMD-V)': 'Отключена (VT-x / AMD-V)',
  'Core Isolation (VBS)': 'Изоляция ядра (VBS)',
  'WSL2 kernel': 'Ядро WSL2',
  'Nested CPU virt': 'Вложенная виртуализация CPU',
  'Read/write': 'Чтение/запись',
  'Permission denied': 'Нет доступа',
  'Missing': 'Отсутствует',
  'Windows interop': 'Interop с Windows',
  'Exposed': 'Открыт',
  'Update required': 'Требуется обновление',
  'Restart required': 'Требуется перезагрузка',
  'Not imported': 'Не импортирован',
  'Error ({stage})': 'Ошибка ({stage})',
  'Error': 'Ошибка',
  'Disconnected': 'Отключён',
  'Local microVMs require Windows 11 x64 with nested KVM; remote servers work normally.':
    'Локальные microVM требуют Windows 11 x64 с вложенным KVM; удалённые серверы работают в обычном режиме.',
  'The WSL2 engine must be ready and unlocked before creating local or remote profiles. Follow the status banner above, then try again.':
    'Перед созданием локальных или удалённых профилей движок WSL2 должен быть готов и разблокирован. Следуйте подсказке в баннере выше и попробуйте снова.',
  '{n} local machine is running. Quitting anclav on Windows stops local WSL2 machines — close the window to the system tray to keep it running. Open terminals and browser views will close.|{n} local machines are running. Quitting anclav on Windows stops local WSL2 machines — close the window to the system tray to keep them running. Open terminals and browser views will close.':
    'Работает {n} локальная машина. Выход из anclav в Windows останавливает локальные машины WSL2 — сверните окно в системный трей, чтобы она продолжила работу. Открытые терминалы и окна браузера закроются.|Работают {n} локальные машины. Выход из anclav в Windows останавливает локальные машины WSL2 — сверните окно в системный трей, чтобы они продолжили работу. Открытые терминалы и окна браузера закроются.|Работает {n} локальных машин. Выход из anclav в Windows останавливает локальные машины WSL2 — сверните окно в системный трей, чтобы они продолжили работу. Открытые терминалы и окна браузера закроются.',
  'Stop machines & quit': 'Остановить машины и выйти',
  'Quit anyway': 'Всё равно выйти',
  'Windows DPAPI': 'Windows DPAPI',
  'anclav protects a single master key with Windows DPAPI for your Windows account. All proxy passwords, server keys, and API keys are encrypted locally with it.':
    'anclav защищает один мастер-ключ с помощью Windows DPAPI для вашей учётной записи Windows. Все пароли прокси, ключи серверов и API-ключи шифруются им локально.',
  'Your Secret Store is encrypted locally with one master key protected by Windows DPAPI — switch to 1Password or Bitwarden anytime in Settings.':
    'Ваше хранилище секретов шифруется локально одним мастер-ключом под защитой Windows DPAPI — перейти на 1Password или Bitwarden можно в любой момент в Настройках.',
  'Switched master key storage to Windows DPAPI': 'Хранение мастер-ключа переключено на Windows DPAPI',
  'How to fix': 'Как исправить',
  'Managed automatically by Windows DPAPI (no keyfile on disk).':
    'Управляется автоматически через Windows DPAPI (без файла ключа на диске).',
}
