/* Encrypted `.anclav` profile export & import strings — Simplified Chinese (`zh.ts`). */
export const zhBundle: Record<string, string> = {
  // Bundle errors (`bundle-words.ts`).
  'Passphrase must be at least {min} characters.': '密码短语至少需要 {min} 个字符。',
  'Passphrase is too long.': '密码短语过长。',
  'This file is not a valid anclav profile package.': '此文件不是有效的 anclav 配置文件包。',
  'This profile package was created by a newer version of anclav.': '此配置文件包由更新版本的 anclav 创建。',
  'Wrong passphrase or damaged profile package.': '密码短语错误或配置文件包已损坏。',
  'This profile package exceeds the allowed size limit.': '此配置文件包超出允许的大小限制。',
  'Symbolic links cannot be used for profile packages.': '配置文件包不能使用符号链接。',
  'Machine disk export is only available for profiles on this computer.': '机器磁盘导出仅适用于此电脑上的配置文件。',
  'Machine disk export is not supported for encrypted profiles.': '加密配置文件不支持导出机器磁盘。',
  'Choose the profile package file again.': '请重新选择配置文件包。',

  // Machine events (`event-words.ts`).
  'Profile exported with disk': '已导出配置文件及磁盘',
  'Profile exported': '已导出配置文件',
  'Profile imported with disk': '已导入配置文件及磁盘',
  'Profile imported': '已导入配置文件',

  // Export dialog.
  'Export…': '导出…',
  'Export profile': '导出配置文件',
  'Exported «{name}» ({size})': '已导出“{name}” ({size})',
  'Exporting…': '正在导出…',
  'Choose location & export': '选择位置并导出',
  'Exports an encrypted .anclav package with this profile’s settings, network exit, modules and device identity. Project paths on this computer are excluded.':
    '导出加密的 .anclav 包，包含此配置文件的设置、网络出口、模块和设备身份。不包含此电脑上的项目路径。',
  'Only available for profiles on this computer.': '仅适用于此电脑上的配置文件。',
  'Stop the machine first to include its disk safely.': '请先停止机器以安全包含其磁盘。',
  'No disk image has been created for this profile yet.': '尚未为此配置文件创建磁盘映像。',
  'Use v1 for older versions of anclav': '使用 v1 以兼容旧版 anclav',
  'Older versions of anclav cannot open v2 packages.': '旧版 anclav 无法打开 v2 格式的包。',
  'Exporting in v1 can take longer and produce a larger file.': '导出为 v1 可能需要更长时间，文件也可能更大。',
  'Older versions may still reject disks over 64 GiB.': '旧版仍可能拒绝超过 64 GiB 的磁盘。',
  'Disk capacity exceeds {limit} GiB. You can export the profile without the disk.': '磁盘容量超过 {limit} GiB。可以导出不含磁盘的配置文件。',
  '{size} on disk (compressed inside the package).': '磁盘占用 {size}（在包内压缩）。',
  'Include saved credentials and proxy auth': '包含已保存的凭据和代理认证',
  'Proxy passwords, WireGuard keys, provider API keys, secret variables, and Profile Vault logins & 2FA codes.':
    '代理密码、WireGuard 密钥、服务商 API 密钥、机密变量，以及配置文件保险库中的登录凭据和 2FA 验证码。',
  'Include machine disk and browser data': '包含机器磁盘和浏览器数据',
  'At least {min} characters. Needed to unlock this package on import.':
    '至少 {min} 个字符。导入时解锁此包需要用到。',
  'Passphrases do not match.': '两次输入的密码短语不一致。',
  'Passphrase': '密码短语',
  'Show the passphrase': '显示密码短语',
  'Hide the passphrase': '隐藏密码短语',
  'Confirm passphrase': '确认密码短语',

  // Import dialog.
  'Imported «{name}»': '已导入“{name}”',
  'Import profile': '导入配置文件',
  'Review the unlocked package before creating a new profile.': '在创建新配置文件前请检查已解锁的包内容。',
  'Choose an encrypted .anclav package and enter its passphrase.': '选择加密的 .anclav 包并输入其密码短语。',
  'Back': '返回',
  'Importing…': '正在导入…',
  'Unlocking…': '正在解锁…',
  'Unlock package': '解锁包',
  'Package file': '包文件',
  'No file selected': '未选择文件',
  'Change…': '更改…',
  'Choose file…': '选择文件…',
  'Included ({n} item)|Included ({n} items)': '已包含（{n} 项）',
  'Not included': '未包含',
  '{capacity} capacity · {allocated} on the source disk': '容量 {capacity} · 在源磁盘上占用 {allocated}',
  'I trust this package and want to unpack the large disk. This may take a long time.': '我信任此包并希望解压大容量磁盘。这可能需要很长时间。',
  'Not enough free space to import the machine disk. Free up space and try again.': '没有足够的空间导入虚拟机磁盘。请释放空间后重试。',
  'The disk is larger than expected. Reopen the package and check its capacity.': '磁盘比预期更大。请重新打开包并检查磁盘容量。',
  'Original name': '原始名称',
  'Exported': '导出时间',
  '{cores} cores · {memory} · {disk} disk': '{cores} 核 · {memory} · {disk} 磁盘',
  'Saved credentials': '已保存凭据',
  'Machine disk': '机器磁盘',
  'Always creates a new profile without overwriting existing ones.': '始终创建新配置文件，不会覆盖现有配置文件。',
  'This full disk was exported on {source} and cannot boot on {target}. Re-export in User data only mode for cross-OS transfer.':
    '此完整磁盘导出自 {source}，无法在 {target} 上启动。如需跨系统迁移，请改用“仅用户数据”模式重新导出。',
  'Close the browser in this profile before exporting user data.': '导出用户数据前请先关闭此配置文件中的浏览器。',
  'This disk was not shut down cleanly. Start the machine first to export user data.': '此磁盘未正常卸载。请先启动机器再导出用户数据。',
  'Start the machine first to export its user data.': '请先启动机器以导出其用户数据。',
  'This profile has no user data to export yet.': '此配置文件尚无可导出的用户数据。',
  'For transferring to a computer with the same architecture. Includes OS, apps, browser and files · {size} on disk.':
    '适用于迁移到相同架构的电脑。包含系统、应用、浏览器和文件 · 磁盘占用 {size}。',
  'For transferring between different operating systems (macOS ↔ Windows ↔ Linux). Moves browser profile, cookies, files and accounts without the OS disk.':
    '适用于跨操作系统与处理器迁移（macOS ↔ Windows ↔ Linux）。仅迁移浏览器配置、Cookie、文件和账号，不含系统磁盘。',
  'Close the browser in this profile first so cookies and history are saved cleanly.':
    '请先关闭此配置文件中的浏览器，以确保 Cookie 和历史记录完整保存。',
  'No user data has been created for this profile yet.': '尚未为此配置文件创建用户数据。',
  'What to include': '包含内容',
  'Full profile (with machine disk)': '完整配置文件（含机器磁盘）',
  'User data only (for other OS)': '仅用户数据（跨系统迁移）',
  'Cross-OS': '跨系统',
  'Settings only': '仅设置',
  'Profile configuration, network exit, modules and keys. Creates a fresh machine on import.':
    '配置文件设置、网络出口、模块和密钥。导入时创建全新机器。',
  'Included ({size}) · restores on first start (works on any OS)':
    '已包含（{size}）· 首次启动时恢复（适用于任意系统）',
  'User data': '用户数据',
  'User data holds every account’s folder, also those a copy does not take: those go at its first start.':
    '用户数据包含所有账号的文件夹，未保留的账号会在首次启动时移除。',
  'Profile exported with user data': '已导出配置文件及用户数据',
  'Profile imported with user data': '已导入配置文件及用户数据',
}
