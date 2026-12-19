/* Chinese for a server's page and its new profile (part of `../zh.ts`):
   connection ways, swap, the server part's version, Direct VPS users. */
export const zhServerPage: Record<string, string> = {
  'A proxy URL or host:port:user:pass; it is saved to your proxy list.':
    '代理 URL 或 host:port:user:pass；会保存到你的代理列表。',
  'A server can go through another of your servers that is reached without a further server, and not through itself.':
    '服务器可以经由你的另一台服务器连接，那台服务器本身不能再经由其他服务器，也不能经由它自己。',
  'A server is reached directly, through Tor, a proxy, a WireGuard tunnel, or another of your servers.':
    '可以直接连接服务器，或经由 Tor、代理、WireGuard 隧道、你的另一台服务器连接。',
  'Add new…':
    '添加新的…',
  'Check for update':
    '检查更新',
  'Choose a proxy':
    '选择代理',
  'Choose a server':
    '选择服务器',
  'Could not turn swap off on «{name}».':
    '无法在“{name}”上关闭 swap。',
  'No other servers yet':
    '还没有其他服务器',
  'Other servers are reached through this one ({servers}): change how they connect first.':
    '其他服务器经由这台服务器连接（{servers}）：请先更改它们的连接方式。',
  'The app connects to your other server first and goes on from there: this server sees that server’s address.':
    '应用先连接你的另一台服务器，再从那里连接这台：这台服务器看到的是那台服务器的地址。',
  'The app’s own Tor client: the server sees a Tor exit’s address. The first connection can take a minute.':
    '使用应用自带的 Tor 客户端：服务器看到的是 Tor 出口的地址。首次连接可能需要一分钟。',
  'The server sees the proxy’s address, not this computer’s. Proxies come from your proxy list.':
    '服务器看到的是代理的地址，而不是这台电脑的。代理来自你的代理列表。',
  'The server’s identity changed: compare it again.':
    '服务器的身份已变更：请重新核对。',
  'This key has a passphrase, so the app cannot use it for this login. Pick another key or use the password.':
    '此密钥设有口令，应用无法用它完成这次登录。请选择其他密钥或使用密码。',
  'This profile runs directly on the server, without its own virtual machine: one profile per server.':
    '此配置文件直接在服务器上运行，没有自己的虚拟机：每台服务器一个配置文件。',
  'Through Tor':
    '经由 Tor',
  'Through a proxy':
    '经由代理',
  'Through another server (SSH)':
    '经由另一台服务器（SSH）',
  'Through server':
    '经由服务器',
  'Turn swap off':
    '关闭 swap',
  'Turn swap off on «{name}»?':
    '在“{name}”上关闭 swap？',
  'Update to {v}':
    '更新到 {v}',
  'Version {v} is installed: it is the latest.':
    '已安装版本 {v}：这是最新版本。',
  'Version {v} is installed; {next} is available.':
    '已安装版本 {v}；可更新到 {next}。',
  'has a passphrase: not usable here':
    '设有口令：此处无法使用',
  'the other server':
    '另一台服务器',
  'typed in':
    '手动输入',
  '«{name}» logs in as root, so this profile will run as root on the server. A separate user is safer.':
    '“{name}”以 root 登录，因此此配置文件将在服务器上以 root 运行。使用单独的用户更安全。',
  '«{name}» logs in as {user}, but a Direct VPS profile runs under a separate user. Create that user on the server, or pick another server.':
    '“{name}”以 {user} 登录，但 Direct VPS 配置文件需要单独的用户运行。请在服务器上创建该用户，或选择另一台服务器。',
  '«{name}» logs in without administrator rights, so the app cannot change this. Run the command under «More» on the server yourself.':
    '“{name}”没有管理员权限登录，应用无法更改此项。请自行在服务器上运行「更多」中的命令。',
  '«{name}» logs in without administrator rights, so the app cannot turn swap off. Run this on the server:':
    '“{name}”没有管理员权限登录，应用无法关闭 swap。请在服务器上运行：',
  '«{name}» logs in without administrator rights, so the app cannot finish wiping the swap files. Run this on the server:':
    '“{name}”没有管理员权限登录，应用无法完成擦除交换文件。请在服务器上运行：',
  'First through a proxy of your list, then to the exit':
    '先经由你列表中的代理，再到出口',
  'On «{name}», {inSwap} MB is in swap and only {free} MB of memory is free: turning swap off now could stop programs there. Stop something on the server first, then try again.':
    '“{name}”的 swap 中有 {inSwap} MB，而可用内存只有 {free} MB：现在关闭 swap 可能会让那里的程序停止。请先在服务器上停止一些程序，再试一次。',
  'Swap is off':
    'swap 已关闭',
  'The app checks that what is in swap fits in memory, turns swap off now and keeps it off after restarts: the swap lines in /etc/fstab are commented out (a dated copy is kept), and swap files are wiped and removed. What a swap partition held stays on the disk; the app shows how to wipe it.':
    '应用会先检查 swap 中的内容能否放进内存，然后立即关闭 swap，重启后也保持关闭：/etc/fstab 中的 swap 行会被注释掉（保留带日期的副本），swap 文件会被擦除并删除。swap 分区中的内容仍留在磁盘上；应用会说明如何擦除。',
  'What was in swap is still on these partitions of the server’s disk. To wipe one (everything on it is erased), run on the server:':
    'swap 中的内容仍在服务器磁盘的这些分区上。要擦除某个分区（其上的一切都会被抹去），请在服务器上运行：',
  'Not set: reaches nothing':
    '未设置：无法连接',
  'No way to reach this server is set, so the app reaches nothing there: pick one.':
    '没有设置连接这台服务器的方式，因此应用无法连接到它：请选择一种。',
  '«{name}» is one of your servers and is reached only through its route: its key is not read from here.':
    '«{name}» 是你的服务器，只通过它的路由连接：不会从这里读取它的密钥。',
  'Use «{name}»': '使用 «{name}»',
  'Only a Direct VPS profile runs as root; this profile runs in a machine of its own, so its user cannot be root.':
    '只有 Direct VPS 配置文件以 root 运行；此配置文件在自己的机器中运行，因此其用户不能是 root。',
  'Swap files not wiped yet':
    '交换文件尚未擦除',
  'Turning swap off stopped before its files were wiped: what was in memory is still on the server’s disk.':
    '关闭交换在擦除其文件之前中断了：内存中的内容仍在服务器磁盘上。',
  'Finish wiping':
    '完成擦除',

  // Remote connection progress stages.
  'Connecting over SSH…': '正在通过 SSH 连接…',
  'Connecting over SSH': '通过 SSH 连接',
  'Checking server part…': '正在检查服务端组件…',
  'Loading profile state…': '正在加载配置状态…',
  'Loading profile state': '加载配置状态',
  'Starting environment…': '正在启动环境…',
  'Forwarding local channels…': '正在转发本地通道…',
  'Connecting to remote server…': '正在连接远程服务器…',
}
