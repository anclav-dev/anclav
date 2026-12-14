/* Russian for a profile's projects (part of `../ru.ts`). */
export const ruProjects: Record<string, string> = {
  'Projects': 'Проекты',
  '{n} project|{n} projects': '{n} проект|{n} проекта|{n} проектов',
  'Add project': 'Добавить проект',
  'Loading projects': 'Загружаю проекты',
  'No projects yet.': 'Проектов пока нет.',
  'Not syncing': 'Не синхронизируется',
  'Syncing {n}': 'Синхронизация: {n}',
  'Synced': 'Синхронизирован',
  '{count} conflict|{count} conflicts': '{count} конфликт|{count} конфликта|{count} конфликтов',
  '{count} file|{count} files': '{count} файл|{count} файла|{count} файлов',
  '{n} held back|{n} held back': 'не передан: {n}|не передано: {n}|не передано: {n}',
  '{n} not synced|{n} not synced': 'пропущен: {n}|пропущено: {n}|пропущено: {n}',
  'More for {name}': 'Ещё для {name}',
  'Copy path {path}': 'Скопировать путь {path}',
  'Copied {path}': 'Скопировано: {path}',
  'Show in Finder': 'Показать в Finder',
  'Remove…': 'Убрать…',
  'In the machine': 'В машине',
  'Ignored': 'Пропускаются',
  'Build outputs and system files only': 'Только результаты сборки и системные файлы',
  'Syncs while the machine runs.': 'Синхронизируется, пока машина работает.',
  'Both sides were edited: the newer version stays, the other is kept beside it.':
    'Изменены обе стороны: новая версия осталась на месте, другая сохранена рядом.',
  '{n} file held back|{n} files held back': '{n} файл не передан|{n} файла не переданы|{n} файлов не передано',
  '{n} to review|{n} to review': 'на проверку: {n}|на проверку: {n}|на проверку: {n}',
  '{n} file to review|{n} files to review': '{n} файл на проверку|{n} файла на проверку|{n} файлов на проверку',
  'Review': 'Проверить',
  'The machine changed this file, and tools on this computer run it by themselves. It reaches this computer only if you accept this version.':
    'Машина изменила этот файл, а программы на этом компьютере запускают его сами. Он попадёт на компьютер, только если вы примете эту версию.',
  'Loading the machine’s version': 'Загрузка версии из машины',
  'Accept': 'Принять',
  'Not text, or too long to show here: review it with anclav project diff.':
    'Это не текст или он слишком длинный: проверьте его командой anclav project diff.',
  'The same as the file on this computer.': 'Совпадает с файлом на этом компьютере.',
  '{n} path is not synced: unreadable, or a link out of the project.|{n} paths are not synced: unreadable, or links out of the project.':
    '{n} путь не синхронизируется: не читается или ссылка за пределы проекта.|{n} пути не синхронизируются: не читаются или ссылки за пределы проекта.|{n} путей не синхронизируются: не читаются или ссылки за пределы проекта.',
  'The machine changed {n} file that comes from this computer only (editor settings): it was put back.|The machine changed {n} files that come from this computer only (editor settings): they were put back.':
    'Машина изменила {n} файл, который приходит только с этого компьютера (настройки редактора): он возвращён.|Машина изменила {n} файла, которые приходят только с этого компьютера (настройки редактора): они возвращены.|Машина изменила {n} файлов, которые приходят только с этого компьютера (настройки редактора): они возвращены.',
  'Stop syncing «{name}»?': 'Перестать синхронизировать «{name}»?',
  'Remove project': 'Убрать проект',
  'Nothing is deleted: the folder on this computer and ~/work/{name} in the machine stay as they are.':
    'Ничего не удаляется: папка на этом компьютере и ~/work/{name} в машине остаются как есть.',
  'Kept in sync with ~/work/{name} in the machine while it runs.':
    'Синхронизируется с ~/work/{name} в машине, пока она работает.',
  'Name in the machine': 'Имя в машине',
  'This name is visible inside the machine.': 'Это имя видно внутри машины.',
  'Show all {n}': 'Показать все: {n}',
  'Also skip': 'Также пропускать',
  'Also skip…': 'Также пропускать…',
  'Parent folder': 'На уровень выше',
  'Show hidden folders': 'Показать скрытые папки',
  'Hide hidden folders': 'Скрыть скрытые папки',
  'Choose in Finder…': 'Выбрать в Finder…',
  'Folder path or filter': 'Путь к папке или фильтр',
  'Quick folders': 'Быстрый переход',
  'Path breadcrumbs': 'Путь к папке',
  'Loading folders': 'Загружаю папки',
  'No folders match «{query}».': 'Нет папок, подходящих под «{query}».',
  'No subfolders here.': 'Здесь нет вложенных папок.',
  'Showing the first 500 folders. Type a path above to open another.':
    'Показаны первые 500 папок. Введите путь выше, чтобы открыть другую.',
  'Names, *.ext or prefix*, separated by spaces. Build outputs and system files are skipped anyway.':
    'Имена, *.ext или prefix* через пробел. Результаты сборки и системные файлы пропускаются и так.',
  'The machine': 'Машина',
  'The machine changed a file that tools on this computer run by themselves. It waits until you accept it.|The machine changed files that tools on this computer run by themselves. Each waits until you accept it.':
    'Машина изменила файл, который программы на этом компьютере запускают сами. Он ждёт, пока вы его примете.|Машина изменила файлы, которые программы на этом компьютере запускают сами. Каждый ждёт, пока вы его примете.|Машина изменила файлы, которые программы на этом компьютере запускают сами. Каждый ждёт, пока вы его примете.',
  "It names this computer's home folder, so it stays on this computer.|They name this computer's home folder, so they stay on this computer.":
    'В нём есть путь к домашней папке этого компьютера, поэтому он остаётся на этом компьютере.|В них есть путь к домашней папке этого компьютера, поэтому они остаются на этом компьютере.|В них есть путь к домашней папке этого компьютера, поэтому они остаются на этом компьютере.',
  '{n} file kept in the machine|{n} files kept in the machine': '{n} файл остаётся в машине|{n} файла остаются в машине|{n} файлов остаются в машине',
  'The machine has its own version of a file only this computer gives (git settings, hooks): it is not taken.|The machine has its own versions of files only this computer gives (git settings, hooks): they are not taken.':
    'У машины своя версия файла, который даёт только этот компьютер (настройки git, хуки): она не переносится.|У машины свои версии файлов, которые даёт только этот компьютер (настройки git, хуки): они не переносятся.|У машины свои версии файлов, которые даёт только этот компьютер (настройки git, хуки): они не переносятся.',
  'Host build bridge': 'Мост сборки на компьютере',
  'Refresh build scripts': 'Обновить скрипты сборки',
  'Run builds on this computer': 'Запускать сборки на этом компьютере',
  'Run Xcode and build tools on this computer in an offline sandbox or directly in synced projects.':
    'Запускайте Xcode и инструменты сборки на этом компьютере в офлайн-песочнице или напрямую в синхронизированных проектах.',
  'Copy command': 'Скопировать команду',
  'Copied command': 'Команда скопирована',
  'Changing this setting takes effect the next time the machine starts.':
    'Изменение этой настройки вступит в силу при следующем запуске машины.',
  'Loading build script status': 'Загрузка статуса скриптов сборки',
  'Attach a project above to run sandboxed host builds.':
    'Подключите проект выше, чтобы запускать изолированные сборки на этом компьютере.',
  'No build scripts': 'Нет скриптов сборки',
  'Approved': 'Одобрено',
  'Approval required': 'Требуется одобрение',
  'Folder unreadable': 'Папка недоступна для чтения',
  'Approve': 'Одобрить',
  'Revoke': 'Отозвать',
  '+{n} more': '+{n} ещё',
  'Restricted': 'Ограниченный',
  'Full': 'Полный',
  'Full mode runs cargo, swift, xcodebuild, xcrun, codesign, open, npm, and pnpm directly on this computer in your synced project folder without the offline sandbox or script approval. Commands have unrestricted access to this computer’s network, filesystem, and Keychain. Only enable it on trusted profiles.':
    'Полный режим запускает cargo, swift, xcodebuild, xcrun, codesign, open, npm и pnpm напрямую на этом компьютере в синхронизированной папке проекта без офлайн-песочницы и проверки скриптов. Команды получают неограниченный доступ к сети, файловой системе и связке ключей этого компьютера. Включайте его только для доверенных профилей.',
  'Transparent commands available inside the machine: xcodebuild, xcrun, swift, codesign, and open (plus cargo, npm, and pnpm via host-build). Commands run directly on this computer without the offline sandbox, with unrestricted access to this computer’s network, filesystem, and Keychain.':
    'Внутри машины прозрачно доступны команды xcodebuild, xcrun, swift, codesign и open (а также cargo, npm и pnpm через host-build). Они выполняются напрямую на этом компьютере без офлайн-песочницы с неограниченным доступом к сети, файловой системе и связке ключей этого компьютера.',
  'Host build bridge changed to {mode}': 'Режим моста сборки изменён на «{mode}»',
  'Host build bridge changed to {mode}: applies after a restart':
    'Режим моста сборки изменён на «{mode}»: вступит в силу после перезапуска',
  'Host access: Full': 'Доступ к хосту: полный',
  'Host access mode': 'Режим доступа к хосту',
  'Enable full host access?': 'Включить полный доступ к хосту?',
  'Enable full access': 'Включить полный доступ',
}
