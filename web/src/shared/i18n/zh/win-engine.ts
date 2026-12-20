export const zhWinEngine: Record<string, string> = {
  'WSL2 is not installed': '未安装 WSL2',
  'WSL2 is required on Windows. Run this command in PowerShell (Administrator), restart Windows, then re-check.':
    'Windows 需要启用 WSL2。请在 PowerShell（管理员）中运行此命令，重启 Windows 后重新检查。',
  'Restart and enable virtualization in BIOS': '重启并在 BIOS 中启用虚拟化',
  'The Windows hypervisor is not running because CPU virtualization (VT-x / AMD-V) appears disabled in BIOS/UEFI. Enable it in firmware settings, boot Windows, then re-check.':
    'Windows 虚拟机监控程序未运行，因为 BIOS/UEFI 中的 CPU 虚拟化 (VT-x / AMD-V) 似乎已禁用。请在固件设置中启用它，启动 Windows 后重新检查。',
  'Restart Windows to finish WSL2 setup': '重启 Windows 以完成 WSL2 配置',
  'Virtual Machine Platform is enabled, but the Windows hypervisor is not active yet. Restart Windows once, or run this command in PowerShell (Administrator) and restart, then re-check.':
    '已启用虚拟机平台，但 Windows 虚拟机监控程序尚未激活。请重启一次 Windows，或在 PowerShell（管理员）中运行此命令并重启后重新检查。',
  'WSL2 update required': '需要更新 WSL2',
  'Installed WSL ({version}) is too old for local microVMs. Run the update command in PowerShell, then re-check.':
    '已安装的 WSL ({version}) 版本过旧，不支持本地微虚拟机。请在 PowerShell 中运行更新命令后重新检查。',
  'Legacy WSL1 was detected. Update to modern WSL2 in PowerShell, then re-check.':
    '检测到旧版 WSL1。请在 PowerShell 中更新至新版 WSL2 后重新检查。',
  'Local WSL2 engine not initialized': '本地 WSL2 引擎尚未初始化',
  'The local WSL2 engine is not initialized yet. Click Retry setup to import it.':
    '本地 WSL2 引擎尚未初始化。点击“重试配置”以导入。',
  'WSL2 engine failed ({stage})': 'WSL2 引擎启动失败 ({stage})',
  'WSL2 engine error': 'WSL2 引擎错误',
  'Could not start the local WSL2 engine. Click Retry setup to try again.':
    '无法启动本地 WSL2 引擎。点击“重试配置”以再试一次。',
  'WSL2 Windows interop must be blocked': '必须禁用 WSL2 的 Windows 互操作',
  'WSL2 Windows interop is enabled in anclav-engine, allowing Linux processes to launch Windows binaries. Set enabled=false under [interop] in /etc/wsl.conf, run "wsl --shutdown", then re-check. Warning: never run "wsl --unregister anclav-engine" unless you have exported your profile bundles and recovery key — it permanently deletes all local profiles, VM disks, and vault.enc.':
    'anclav-engine 中开启了 Windows 互操作，允许 Linux 进程启动 Windows 程序。请在 /etc/wsl.conf 的 [interop] 下设置 enabled=false，运行 "wsl --shutdown" 后重新检查。警告：在导出配置文件包和恢复密钥之前，切勿运行 "wsl --unregister anclav-engine"——这会永久删除所有本地配置文件、虚拟机磁盘和 vault.enc。',
  'anclav is locked': 'anclav 已锁定',
  'All machines were stopped and the vault key was cleared from WSL2 memory. Click Unlock to reconnect.':
    '所有虚拟机已停止，保险库密钥已从 WSL2 内存中清除。点击“解锁”以重新连接。',
  'WSL2 engine disconnected': 'WSL2 引擎已断开连接',
  'Connection to the WSL2 engine was interrupted. anclav is reconnecting automatically, or click Retry to reconnect now.':
    '与 WSL2 引擎的连接已中断。anclav 正在自动重连，也可以点击“重试”立即重新连接。',
  'Starting WSL2 engine…': '正在启动 WSL2 引擎…',
  'First-time setup or WSL2 startup can take up to 30 seconds.':
    '首次初始化或 WSL2 启动可能需要最多 30 秒。',
  'FUSE device unavailable in WSL2': 'WSL2 中缺少 FUSE 设备',
  'Local microVMs are ready, but /dev/fuse is missing in WSL2 so FUSE mounts may be limited. Updating WSL2 usually restores /dev/fuse.':
    '本地微虚拟机已就绪，但 WSL2 中缺少 /dev/fuse，FUSE 挂载可能受限。更新 WSL2 通常可以恢复 /dev/fuse。',
  'Remote servers only on Windows 10': 'Windows 10 仅支持远程服务器',
  'Local microVMs require Windows 11 (x64, build 22000+) for nested KVM; detected build {build}. Remote servers work fully on Windows 10.':
    '本地微虚拟机需要 Windows 11 (x64，内部版本 22000+) 的嵌套 KVM 支持；当前版本为 {build}。远程服务器在 Windows 10 上可完整使用。',
  'Remote servers only on {arch}': '{arch} 设备仅支持远程服务器',
  'Local nested KVM microVMs require x64 Windows 11. Remote servers work fully on this device.':
    '本地嵌套 KVM 微虚拟机需要 Windows 11 x64。远程服务器在此设备上可完整使用。',
  'Hardware virtualization disabled in BIOS': 'BIOS 中已禁用硬件虚拟化',
  'VT-x / AMD-V is turned off in BIOS/UEFI firmware. Enable virtualization in BIOS for local microVMs; remote servers work now.':
    'BIOS/UEFI 固件中关闭了 VT-x / AMD-V。请在 BIOS 中开启虚拟化以使用本地微虚拟机；远程服务器现在即可使用。',
  'Nested virtualization disabled in .wslconfig': '.wslconfig 中禁用了嵌套虚拟化',
  'Press Win+R and run the command below to edit .wslconfig, remove nestedVirtualization=false (or set it to true) under [wsl2], run "wsl --shutdown", then re-check. Remote servers work now.':
    '按 Win+R 并运行下方命令编辑 .wslconfig，删除 [wsl2] 下的 nestedVirtualization=false（或设为 true），运行 "wsl --shutdown" 后重新检查。远程服务器现在即可使用。',
  'AMD nested KVM blocked by Core Isolation': '内核隔离阻止了 AMD 嵌套 KVM',
  'Windows Core Isolation (Memory Integrity / VBS) is blocking nested AMD-V in WSL2. Turn off Memory Integrity in Windows Security and restart for local microVMs; remote servers work now.':
    'Windows 内核隔离（内存完整性 / VBS）正在阻止 WSL2 中的嵌套 AMD-V。请在 Windows 安全中心关闭内存完整性并重启以使用本地微虚拟机；远程服务器现在即可使用。',
  'Permission denied on /dev/kvm': '/dev/kvm 权限不足',
  '/dev/kvm exists in WSL2 but is not writable by anclav. Shut down WSL2 and re-check so permissions re-initialize; remote servers work now.':
    'WSL2 中存在 /dev/kvm，但 anclav 无写入权限。请关闭 WSL2 并重新检查以重置权限；远程服务器现在即可使用。',
  'Nested KVM unavailable': '嵌套 KVM 不可用',
  'Nested KVM (/dev/kvm) is unavailable. Enable virtualization (VT-x/SVM) in BIOS or nested virtualization on your host for local microVMs; remote servers work now.':
    '嵌套 KVM (/dev/kvm) 不可用。请在 BIOS 中开启虚拟化 (VT-x/SVM) 或在宿主机开启嵌套虚拟化以使用本地微虚拟机；远程服务器现在即可使用。',
  'Retry setup': '重试配置',
  'System check details': '系统检查详情',
  'Hide system check details': '隐藏系统检查详情',
  'Windows OS': 'Windows 系统',
  'Build {build}': '内部版本 {build}',
  'Windows hypervisor': 'Windows 虚拟机监控程序',
  'Not running': '未运行',
  'BIOS virtualization': 'BIOS 虚拟化',
  'Disabled (VT-x / AMD-V)': '已禁用 (VT-x / AMD-V)',
  'Core Isolation (VBS)': '内核隔离 (VBS)',
  'WSL2 kernel': 'WSL2 内核',
  'Nested CPU virt': '嵌套 CPU 虚拟化',
  'Read/write': '可读写',
  'Permission denied': '无权限',
  'Missing': '缺失',
  'Windows interop': 'Windows 互操作',
  'Exposed': '已暴露',
  'Update required': '需要更新',
  'Restart required': '需要重启',
  'Not imported': '未导入',
  'Error ({stage})': '错误 ({stage})',
  'Error': '错误',
  'Disconnected': '已断开',
  'Local microVMs require Windows 11 x64 with nested KVM; remote servers work normally.':
    '本地微虚拟机需要支持嵌套 KVM 的 Windows 11 x64；远程服务器可正常使用。',
  'The WSL2 engine must be ready and unlocked before creating local or remote profiles. Follow the status banner above, then try again.':
    '创建本地或远程配置文件前，WSL2 引擎必须就绪并已解锁。请按上方状态横幅操作后再试。',
  '{n} local machine is running. Quitting anclav on Windows stops local WSL2 machines — close the window to the system tray to keep it running. Open terminals and browser views will close.|{n} local machines are running. Quitting anclav on Windows stops local WSL2 machines — close the window to the system tray to keep them running. Open terminals and browser views will close.':
    '有 {n} 台本地虚拟机正在运行。在 Windows 上退出 anclav 会停止本地 WSL2 虚拟机——关闭窗口到系统托盘可保持其继续运行。已打开的终端和浏览器视图将会关闭。',
  'Stop machines & quit': '停止虚拟机并退出',
  'Quit anyway': '仍然退出',
  'Windows DPAPI': 'Windows DPAPI',
  'anclav protects a single master key with Windows DPAPI for your Windows account. All proxy passwords, server keys, and API keys are encrypted locally with it.':
    'anclav 使用 Windows DPAPI 为您的 Windows 账户保护单个主密钥。所有代理密码、服务器密钥和 API 密钥均使用它进行本地加密。',
  'Your Secret Store is encrypted locally with one master key protected by Windows DPAPI — switch to 1Password or Bitwarden anytime in Settings.':
    '您的密钥库通过受 Windows DPAPI 保护的单个主密钥进行本地加密——您可以随时在设置中切换到 1Password 或 Bitwarden。',
  'Switched master key storage to Windows DPAPI': '主密钥存储已切换为 Windows DPAPI',
  'How to fix': '修复方法',
  'Managed automatically by Windows DPAPI (no keyfile on disk).':
    '由 Windows DPAPI 自动管理（磁盘上无密钥文件）。',
}
