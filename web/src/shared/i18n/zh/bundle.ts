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
  'Included ({size})': '已包含（{size}）',
  'Original name': '原始名称',
  'Exported': '导出时间',
  '{cores} cores · {memory} · {disk} disk': '{cores} 核 · {memory} · {disk} 磁盘',
  'Saved credentials': '已保存凭据',
  'Machine disk': '机器磁盘',
  'Always creates a new profile without overwriting existing ones.': '始终创建新配置文件，不会覆盖现有配置文件。',
}
