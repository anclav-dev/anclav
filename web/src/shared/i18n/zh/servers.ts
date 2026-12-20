/* Simplified Chinese for the person's servers: Settings → Servers, «Add server»,
   a new profile's location and the servers' errors (part of `../zh.ts`). */
export const zhServers: Record<string, string> = {
  'Servers': '服务器',
  'Beta': '测试版',
  'Add server': '添加服务器',
  "Couldn't load the servers": '无法加载服务器列表',
  'Loading the servers': '正在加载服务器',
  'State': '状态',
  'Login': '登录方式',
  'Key «{name}» from {sshDir}': '来自 {sshDir} 的密钥“{name}”',
  'Start machines again after a reboot': '服务器重启后自动恢复虚拟机',
  'When the app reaches the server after it restarted, the machines that ran start again.':
    '服务器重启后，应用重新连上时将自动启动此前运行的虚拟机。',
  'Server «{name}» restarted — {n} machine was running.|Server «{name}» restarted — {n} machines were running.':
    '服务器“{name}”已重启 — 之前有 {n} 台虚拟机在运行。',
  'Start them': '全部启动',
  'Dismiss': '忽略',
  'Remove server': '移除服务器',
  'Swap is on': '已开启 Swap',
  'The machines’ memory, with their keys, may be written to the server’s disk: turn swap off.':
    '虚拟机内存及其中的密钥可能会被写入服务器磁盘，建议关闭 Swap。',
  'Server part': '服务端组件',
  'Checking the server…': '正在检测服务器…',
  'Uploading: {n}%': '上传中：{n}%',
  'Uploading…': '正在上传…',
  'Unpacking…': '正在解压…',
  'Removing…': '正在移除…',
  'Version {v} is installed.': '已安装版本 {v}。',
  'Not installed: machines need it to run on this server.': '尚未安装：在此服务器上运行虚拟机需要此组件。',
  'Remove from the server': '从服务器卸载',
  'Uninstall the server part from «{name}»?': '从“{name}”卸载服务端组件？',
  'anclav’s programs and the machines’ service go from the server; the profiles’ folders stay.':
    '服务器上的 anclav 程序和虚拟机服务将被移除，各配置文件夹会保留。',
  'This build of anclav has no server part for {arch} servers.': '当前版本的 anclav 不包含适用于 {arch} 服务器的服务端组件。',
  'Remove server «{name}»?': '移除服务器“{name}”？',
  'The app forgets the server and its key. Nothing on the server is changed.':
    '应用将移除此服务器记录及其密钥，服务器本身不做任何更改。',
  'Connection': '连接方式',
  'Directly': '直连',
  'Through a WireGuard tunnel': '通过 WireGuard 隧道',
  'The server sees this computer’s address.': '服务器将看到此电脑的 IP 地址。',
  'The server sees the WireGuard peer’s address, not this computer’s.':
    '服务器将看到 WireGuard 对等节点的地址，而非此电脑的地址。',
  'kernel {v}': '内核 {v}',
  '{size} free': '可用 {size}',
  'No connection through {route}': '无法通过 {route} 连接',
  'the proxy': '代理',
  'the WireGuard tunnel': 'WireGuard 隧道',
  'The server does not let the app in': '服务器拒绝了应用登录',
  'Not Linux': '非 Linux 系统',
  'Machines run on Linux servers only.': '虚拟机仅支持在 Linux 服务器上运行。',
  'Another processor': '不支持的处理器架构',
  'Machines run on x86_64 and arm64 servers.': '虚拟机仅支持 x86_64 和 arm64 服务器。',
  'No systemd for the user': '未启用用户级 systemd',
  'Little free space': '可用空间不足',
  'Free at least 10 GB in the user’s home.': '请在用户主目录下至少释放 10 GB 可用空间。',
  'A Linux KVM server for isolated microVMs, or any standard Linux VPS (no KVM) for Direct VPS mode.':
    '支持 KVM 的 Linux 服务器（可运行多台隔离微虚拟机），或任意普通 Linux VPS（无 KVM，Direct VPS 模式）。',
  'Host': '主机地址',
  'Port': '端口',
  'Key': '密钥',
  'New key in {store}': '在 {store} 中生成新密钥',
  'Location': '运行位置',
  'Encrypt environment': '加密环境',
  'Environment encryption': '环境加密',
  'AES-256 encrypted container on this computer; key kept in the vault.':
    '这台电脑上的 AES-256 加密容器；密钥保存在密钥库中。',
  "Encrypts this profile's disk on the server with gocryptfs; the key stays in this computer's secret store.":
    '使用 gocryptfs 加密此配置在服务器上的磁盘；密钥保留在这台电脑的密钥存储中。',
  'Encrypted': '已加密',
  'Connected': '已连接',
  'Server not reachable since {time}: the machine keeps running': '自 {time} 起无法连接服务器：虚拟机仍在运行',
  'This is not available on a server yet.': '远程服务器暂不支持此功能。',
  'This server is not there any more.': '此服务器已不存在。',
  'Machines cannot run on «{name}»: check the server first.': '无法在“{name}”上运行虚拟机：请先检测服务器。',
  '«{name}» cannot make a user for tunnels only (its login is neither root nor allowed sudo without a password), so it is an exit only for profiles on this computer.':
    '«{name}» 无法创建仅用于隧道的用户（其登录既不是 root，也不允许免密码 sudo），因此它只能作为本机上配置文件的出口。',
  'Its server could not remove this profile. If the server is gone for good, «anclav rm {id} --forget-here» removes it from this computer only; what it kept on the server stays there.':
    '服务器无法删除此配置文件。如果服务器已永久不可用，«anclav rm {id} --forget-here» 只会将其从本机删除；它在服务器上保存的内容会留在那里。',
  'Profiles live on this server ({profiles}): delete them first.':
    '此服务器上仍有配置（{profiles}）：请先删除这些配置。',
  'This server is the default entry hop: choose another default entry first.':
    '此服务器是默认入口节点：请先选择其他默认入口节点。',
  'Profiles use this server as their entry hop ({profiles}): choose another entry for them first.':
    '有配置将此服务器用作入口节点（{profiles}）：请先为它们选择其他入口节点。',
  'The host is a name or an address: letters, digits, «.», «-» or «:».':
    '主机须为域名或 IP 地址：仅支持字母、数字、“.”、“-”或“:”。',
  'The user starts with a letter or «_» and has up to 32 lowercase letters, digits, «-» or «_».':
    '用户名须以字母或“_”开头，最多 32 个小写字母、数字、“-”或“_”。',
  'A server name is 1–40 characters.': '服务器名称须为 1–40 个字符。',
  'Choose a key from the list.': '请从列表中选择一个密钥。',
  'The port is a number from 1 to 65535.': '端口须为 1 到 65535 之间的数字。',
  'Choose the WireGuard configuration file again.': '请重新选择 WireGuard 配置文件。',
  'Local disk encryption is not available on this computer.':
    '这台电脑不支持本地磁盘加密。',
  'The disk encryption key is missing from the secret store.':
    '密钥存储中缺少磁盘加密密钥。',
  'The encrypted disk container could not be opened or locked.':
    '无法打开或锁定加密磁盘容器。',
  'Server «{name}» does not have gocryptfs and FUSE available.':
    '服务器“{name}”未提供 gocryptfs 和 FUSE。',
  'Create anclav user': '创建 anclav 用户',
  'Hosted profiles': '托管的配置文件',
  'Delete the profiles on this server before removing it.': '移除此服务器前请先删除其上的配置文件。',
  'On {server}': '在 {server} 上',
  "Sites see the server's IP address and its provider.": '网站会看到此服务器的 IP 地址及其提供商。',
  'Found on this computer': '在此电脑上发现',
  'Refresh discovered servers': '刷新已发现的服务器',
  'Discovered servers pages': '已发现服务器分页',
  'Custom CPU identity unavailable (requires arm64 Linux 6.15+).':
    '不支持自定义 CPU 标识（需要 arm64 Linux 6.15+）。',
  '«{name}» has a newer server part ({installed}) than this app ({app}): update anclav.':
    '「{name}」上的服务器组件 ({installed}) 比此应用 ({app}) 更新：请更新 anclav。',
  '«{name}» has the server part {installed}, this app carries {app}: update the server part in Settings → Integrations → Remote servers, then start the machine.':
    '「{name}」上的服务器组件为 {installed}，此应用携带的是 {app}：请在“设置 → 集成 → 远程服务器”中更新服务器组件，然后启动机器。',
  '«{name}» does not support custom CPU identity (requires arm64 Linux 6.15+).':
    '“{name}”不支持自定义 CPU 标识（需要 arm64 Linux 6.15+）。',
  'Install server part': '安装服务端组件',
  'Add {user} to the kvm group, then log in again:': '将 {user} 添加到 kvm 组，然后重新登录：',
  'Machines run as the user’s services. Enable lingering for {user}:': '机器作为用户服务运行。请为 {user} 启用 lingering：',
  'Connect a remote server': '连接远程服务器',
  'No local VM runtime installed. Remote servers work without it.':
    '尚未安装本地 VM 运行时。远程服务器无需本地运行时即可使用。',
  'No VM runtime installed yet. Finish setup or connect a remote server.':
    '尚未安装 VM 运行时。请完成设置或直接连接远程服务器。',
  'Direct VPS': 'Direct VPS',
  'Direct VPS · 1 profile': 'Direct VPS · 1 个配置',
  '1 profile per VPS': '每台 VPS 限 1 个配置',
  'Server hardware': '服务器硬件',
  'Uses VPS CPU, RAM, and disk directly. MicroVM resource sizing and microVM disk encryption require KVM.':
    '直接使用 VPS 的 CPU、内存和磁盘。微虚拟机规格调整与磁盘加密需要 KVM。',
  'Direct VPS network': 'Direct VPS 网络',
  'VPS address': 'VPS 地址',
  'Outbound traffic uses the VPS network directly (no smoltcp fail-closed virtual NIC).':
    '出站流量直接使用 VPS 网络（无 smoltcp fail-closed 虚拟网卡）。',
  'Vault proxy on this computer': '本机上的 Vault 代理',
  'API keys stay only in this computer’s memory and are passed in over an authenticated SSH reverse tunnel.':
    'API 密钥仅保留在此电脑的内存中，通过认证的 SSH 反向隧道传入。',
  'Bridge listening TCP servers on the VPS to 127.0.0.1 on this computer over SSH.':
    '通过 SSH 将 VPS 上监听的 TCP 服务转发到本机 127.0.0.1。',
  'Open Ports': '打开端口',
  'Per-VM WireGuard, SOCKS5, and Tor fail-closed exits require a KVM microVM.':
    '单机 WireGuard、SOCKS5 和 Tor fail-closed 出口需要 KVM 微虚拟机。',
  'One-way SSH tunnel (this computer 127.0.0.1 → VPS loopback). The VPS still cannot reach this computer or its network.':
    '单向 SSH 隧道（本机 127.0.0.1 → VPS 回环地址）。VPS 仍无法访问本机或其网络。',
  'Requires microVM (KVM)': '需要微虚拟机 (KVM)',
  'Direct VPS mode: browser traffic exits directly through the VPS network (no smoltcp fail-closed exit). Hardware MIDR_EL1 and Font ISO mounts require a KVM microVM.':
    'Direct VPS 模式：浏览器流量直接经由 VPS 网络出站（无 smoltcp fail-closed 出口）。硬件 MIDR_EL1 与 Font ISO 挂载需要 KVM 微虚拟机。',
  'Direct VPS mode (Advanced)': 'Direct VPS 模式（高级）',
  'Run 1 profile directly on this server without a KVM microVM.':
    '不使用 KVM 微虚拟机，直接在此服务器上运行 1 个配置。',
  'Direct VPS mode (1 profile per VPS): runs directly on the server with Vault proxy on this computer & Request journal, .git/hooks quarantine, Terminal, Files, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Uses the VPS network directly; microVM sizing, disk encryption & hardware Device Identity require KVM.':
    'Direct VPS 模式（每台 VPS 限 1 个配置）：直接在服务器上运行，支持本机上的 Vault 代理与请求日志、.git/hooks 隔离区、终端、文件、端口、进程、保险库、AI 代理与用户态 Camoufox 浏览器。直接使用 VPS 网络；微虚拟机规格、磁盘加密与硬件设备身份需要 KVM。',
  '«{name}» runs in Direct VPS mode and already hosts «{existing}» (1 profile per VPS).':
    '“{name}”运行在 Direct VPS 模式，已托管“{existing}”（每台 VPS 限 1 个配置）。',
  '{feature} is not available in Direct VPS mode.':
    '{feature} 在 Direct VPS 模式下不可用。',
  'Connected as root': '已以 root 身份连接',
  'Machines can run as root, or you can create a dedicated non-root anclav user without sudo.':
    '机器可以直接以 root 运行，也可以创建一个不带 sudo 权限的专用 anclav 用户。',
  'Edit server': '编辑服务器',
  'Keep current key': '保留当前密钥',
  'Changing host, port, user, or key resets the connection check.':
    '更改主机、端口、用户或密钥会重置连接检查。',
  'No ready servers yet': '尚无就绪的服务器',
  'Delete the profiles on this server before changing its address or login.':
    '更改地址或登录名之前，请先删除此服务器上的配置。',
  'Add server…': '添加服务器…',
  'Requires KVM microVM (unavailable in Direct VPS mode).':
    '需要 KVM 微虚拟机（Direct VPS 模式下不可用）。',
  'Requires gocryptfs on this server.': '此服务器需要安装 gocryptfs。',
  'Could not add the app’s key on «{name}».':
    '无法在“{name}”上添加应用的密钥。',
  'The server did not accept this password.':
    '服务器不接受这个密码。',
  '«{name}» does not accept passwords. Add the app’s key to ~/.ssh/authorized_keys on the server yourself.':
    '“{name}”不接受密码。请自行把应用的密钥添加到服务器上的 ~/.ssh/authorized_keys。',
  '«{name}» shows a different identity than at the first connection, so the app does not log in. If the server was reinstalled, remove it and add it again.':
    '“{name}”的身份与首次连接时不同，因此应用不会登录。如果服务器已重装，请将其移除后重新添加。',
  'Nothing answers at the address of «{name}». Check the host and the port.':
    '“{name}”的地址没有响应。请检查主机和端口。',
  'Could not reach «{name}» through its proxy or tunnel.':
    '无法通过“{name}”的代理或隧道连接到它。',
  'The key was added, but «{name}» still does not accept it. Its SSH settings may read keys from another place.':
    '密钥已添加，但“{name}”仍不接受。它的 SSH 设置可能从别处读取密钥。',
  'Enter the password on one line.':
    '请在一行内输入密码。',
  'Could not log in to «{name}» to add the app’s key.':
    '无法登录“{name}”来添加应用的密钥。',
  'The server does not accept the app’s key yet':
    '服务器尚未接受应用的密钥',
  'The server accepts keys only, and not the app’s key yet':
    '服务器只接受密钥，且尚未有应用的密钥',
  'The server’s identity changed since the first connection':
    '服务器的身份与首次连接时不同',
  'Nothing answers at this address and port':
    '此地址和端口没有响应',
  'Add the app’s key to the server':
    '将应用的密钥添加到服务器',
  'Password of {user} on {host}':
    '{host} 上 {user} 的密码',
  'Used for this one login only, never saved.':
    '仅用于这一次登录，不会保存。',
  'Add key':
    '添加密钥',
  'The server accepts keys only. Add this key to ~/.ssh/authorized_keys of {user} on the server, then check it:':
    '服务器只接受密钥。请把此密钥添加到服务器上 {user} 的 ~/.ssh/authorized_keys，然后检查：',
  'The server accepts keys only. Add {path} to ~/.ssh/authorized_keys of {user} on the server, then check it.':
    '服务器只接受密钥。请把 {path} 添加到服务器上 {user} 的 ~/.ssh/authorized_keys，然后检查。',
  'A key kept in {store}; the app adds it to the server itself. Its public half:':
    '密钥保存在 {store} 中；应用会自行将其添加到服务器。其公钥部分：',
  'Copy the fingerprint':
    '复制指纹',
  'Compare it with your hosting provider’s console, or run on the server:':
    '请与托管服务商控制台显示的内容比对，或在服务器上运行：',
  'Copy the command':
    '复制命令',
  'The app has not reached this server yet: check it first.':
    '应用尚未连接过此服务器：请先检查它。',
  'Is this your server?':
    '这是你的服务器吗？',
  'Confirmed: this is your server':
    '已确认：这是你的服务器',
  'This is my server':
    '这是我的服务器',
  'The server does not accept the app’s key yet. The app can log in once and add it.':
    '服务器尚未接受应用的密钥。应用可以登录一次并添加它。',
  'Log in once with':
    '本次登录方式',
  'My SSH key':
    '我的 SSH 密钥',
  'Logging in to {host} and adding the key…':
    '正在登录 {host} 并添加密钥…',
  'Key pair in {sshDir}':
    '{sshDir} 中的密钥对',
  'No key pairs in {sshDir}':
    '{sshDir} 中没有密钥对',
  'Loading…':
    '正在加载…',
  'Only this key is offered; your SSH agent is not used.':
    '只提供这一个密钥；不使用你的 SSH 代理。',
  'System, fixes, the app’s part, login keys and the server’s identity':
    '系统、修复方法、应用组件、登录密钥和服务器身份',
  'Copy the public key':
    '复制公钥',
  'Server’s identity':
    '服务器身份',
  'Its host key, pinned at the first connection: the app talks only to the server that has it.':
    '它的主机密钥，在首次连接时固定：应用只与持有它的服务器通信。',
  'What the server said':
    '服务器的回复',
  'On a server with virtualization each profile runs as its own virtual machine; on any other Linux server one profile runs directly (Direct VPS mode).':
    '在支持虚拟化的服务器上，每个配置文件运行在自己的虚拟机中；在其他任何 Linux 服务器上，直接运行一个配置文件（Direct VPS 模式）。',
  'No servers yet. Add a Linux server you rent: with virtualization it runs several profiles, each in its own virtual machine; without it, one profile.':
    '还没有服务器。添加一台你租用的 Linux 服务器：支持虚拟化时可运行多个配置文件，各自在独立虚拟机中；不支持时只运行一个。',
  'Add the key':
    '添加密钥',
  'No hardware virtualization (KVM)':
    '没有硬件虚拟化（KVM）',
  'The server has no /dev/kvm, so profiles cannot run as separate virtual machines here; they run in Direct VPS mode instead. For virtual machines, choose a plan with KVM.':
    '服务器没有 /dev/kvm，因此配置文件无法在这里作为独立虚拟机运行；它们以 Direct VPS 模式运行。如需虚拟机，请选择带 KVM 的套餐。',
  'The server has no /dev/kvm: profiles cannot run as separate virtual machines here. Choose a dedicated server or a plan with KVM.':
    '服务器没有 /dev/kvm：配置文件无法在这里作为独立虚拟机运行。请选择独立服务器或带 KVM 的套餐。',
  'Virtualization not allowed for {user}':
    '{user} 不允许使用虚拟化',
  'The server has KVM, but {user} may not use it. Add {user} to the kvm group, then log in again:':
    '服务器有 KVM，但 {user} 无权使用。将 {user} 加入 kvm 组，然后重新登录：',
  'Machines would stop when you log out':
    '退出登录后机器会停止',
  'Installing the app’s part turns this off (Linux calls it «lingering»). If the server refuses, run for {user}:':
    '安装应用组件会解决此问题（Linux 称之为 “lingering”）。如果服务器拒绝，请为 {user} 运行：',
  'Add it once with the server’s password or your SSH key.':
    '用服务器密码或你的 SSH 密钥添加一次。',
  'Add it once with your SSH key.':
    '用你的 SSH 密钥添加一次。',
  'If the server was reinstalled, remove it and add it again.':
    '如果服务器已重装，请删除后重新添加。',
  'Each profile runs here as its own virtual machine.':
    '这里每个配置文件运行在自己的虚拟机中。',
  'This server has no virtualization, so a profile runs directly on it (Direct VPS mode): one profile per server.':
    '此服务器没有虚拟化，因此配置文件直接在其上运行（Direct VPS 模式）：每台服务器一个配置文件。',
  'Profiles cannot run on this server':
    '此服务器无法运行配置文件',
  'What to change is under «More».':
    '需要更改的内容见“更多”。',
  'Install the app’s part on the server to run profiles here':
    '在服务器上安装应用组件以在此运行配置文件',
  'Almost ready':
    '即将就绪',
  'Ready in Direct VPS mode':
    '已就绪（Direct VPS 模式）',
  'Profiles cannot run here':
    '这里无法运行配置文件',
  'Part not installed':
    '组件未安装',
  'Ready · Direct VPS':
    '就绪 · Direct VPS',
  'Confirm that this is your server first: nothing was sent to it.':
    '请先确认这是你的服务器：尚未向它发送任何内容。',
  '«{name}» did not accept this key.':
    '“{name}” 未接受此密钥。',

  // Remote server updates and profile badges.
  'This server has a newer server part ({installed}) than this app ({app}): update anclav.': '此服务器上的服务器组件 ({installed}) 比此应用 ({app}) 更新：请更新 anclav。',
  'This server has the server part {installed}, this app carries {app}: update the server part in Settings → Integrations → Remote servers, then start the machine.': '此服务器上的服务器组件为 {installed}，此应用携带的是 {app}：请在“设置 → 集成 → 远程服务器”中更新服务器组件，然后启动机器。',
  'Remote server': '远程服务器',
  'Remote profile': '远程配置',
  'Disk space used on the server hosting this profile': '托管此配置的服务器已用磁盘空间',
  'Direct VPS · check server to read disk': 'Direct VPS · 检查服务器以读取磁盘',
  'Update server': '更新服务器',
  'Open servers': '打开服务器',
  'Updating…': '正在更新…',
  'Check every server for a newer server part': '检查每台服务器是否有新版服务端组件',
  'Server part {v} is available.': '服务端组件 {v} 可用。',
  'Server part updated.': '服务端组件已更新。',
  'Server part updated. Restarting machine…': '服务端组件已更新。正在重启机器…',
  'Update server part and restart machine?': '更新服务端组件并重启机器？',
  'Update & restart': '更新并重启',
  'This updates the server part to {version} and restarts {name} automatically right after.': '这会将服务端组件更新到 {version}，并在完成后自动重启 {name}。',
  'The running terminal and active task will stop.': '正在运行的终端和活动任务将会停止。',
  'The running terminal will stop.': '正在运行的终端将会停止。',
  'The active task will stop.': '活动任务将会停止。',
  'Server part update available ({version})': '服务端组件有可用更新 ({version})',
  'Installed: {installed}. Update before restarting this machine.': '已安装：{installed}。请在重启此虚拟机前更新。',
  'Update the server part to match this version of anclav.': '请更新服务端组件以匹配当前版本的 anclav。',
  'Could not reach any server to check for updates.': '无法连接任何服务器以检查更新。',
  'Checked reachable servers: all up to date ({n} unreachable).': '已检查可连接的服务器：全部为最新（{n} 台无法连接）。',
  'All servers are up to date.': '所有服务器均已是最新版本。',
  '{n} server update available.|{n} server updates available.': '有 {n} 个服务器更新可用。',
  'Server pages': '服务器分页',
}
