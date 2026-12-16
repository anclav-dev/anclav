/* Simplified Chinese for the person's servers: Settings → Servers, «Add server»,
   a new profile's location and the servers' errors (part of `../zh.ts`). */
export const zhServers: Record<string, string> = {
  'Servers': '服务器',
  'Beta': '测试版',
  'Remote KVM servers are currently in Beta. All features remain active while remote management continues to mature.':
    '远程 KVM 服务器目前处于测试版阶段。所有功能均可正常使用，远程管理仍在持续完善中。',
  'Add server': '添加服务器',
  "Couldn't load the servers": '无法加载服务器列表',
  'Loading the servers': '正在加载服务器',
  'No servers yet. A profile made on a server runs there around the clock; the server needs Linux with KVM.':
    '暂无服务器。创建在服务器上的配置可 24/7 全天候运行；服务器需具备支持 KVM 的 Linux 环境。',
  'State': '状态',
  'Login': '登录方式',
  'Key «{name}» from ~/.ssh': '来自 ~/.ssh 的密钥“{name}”',
  'A key kept in the Keychain; add its public half to the server’s ~/.ssh/authorized_keys:':
    '密钥保存在钥匙串中；请将其公钥添加到服务器的 ~/.ssh/authorized_keys：',
  'Start machines again after a reboot': '服务器重启后自动恢复虚拟机',
  'When the app reaches the server after it restarted, the machines that ran start again.':
    '服务器重启后，应用重新连上时将自动启动此前运行的虚拟机。',
  'Server «{name}» restarted — {n} machine was running.|Server «{name}» restarted — {n} machines were running.':
    '服务器“{name}”已重启 — 之前有 {n} 台虚拟机在运行。',
  'Start them': '全部启动',
  'Dismiss': '忽略',
  'Remove server': '移除服务器',
  'Machines would stop at logout': '退出登录后虚拟机将停止',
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
  'Through a SOCKS5 proxy or Tor': '通过 SOCKS5 代理或 Tor',
  'Tor: 127.0.0.1:9150 (Tor Browser) or 127.0.0.1:9050.': 'Tor：127.0.0.1:9150（Tor Browser）或 127.0.0.1:9050。',
  'Through an HTTP proxy': '通过 HTTP 代理',
  'Through a WireGuard tunnel': '通过 WireGuard 隧道',
  'The server sees this computer’s address.': '服务器将看到此电脑的 IP 地址。',
  'The server sees the WireGuard peer’s address, not this computer’s.':
    '服务器将看到 WireGuard 对等节点的地址，而非此电脑的地址。',
  'The server will see the proxy’s or VPN’s address, not this computer’s.':
    '服务器将看到代理或 VPN 的地址，而非此电脑的地址。',
  'Machines cannot run here': '无法在此服务器上运行虚拟机',
  'kernel {v}': '内核 {v}',
  '{n} GB free': '可用 {n} GB',
  'No connection through {route}': '无法通过 {route} 连接',
  'the proxy': '代理',
  'the WireGuard tunnel': 'WireGuard 隧道',
  'The server does not let the app in': '服务器拒绝了应用登录',
  'Not Linux': '非 Linux 系统',
  'Machines run on Linux servers only.': '虚拟机仅支持在 Linux 服务器上运行。',
  'Another processor': '不支持的处理器架构',
  'Machines run on x86_64 and arm64 servers.': '虚拟机仅支持 x86_64 和 arm64 服务器。',
  'No KVM': '不支持 KVM',
  'The server has no /dev/kvm: a VPS without nested virtualization cannot run machines. Choose a dedicated server or a plan with KVM.':
    '服务器缺少 /dev/kvm：未开启嵌套虚拟化的 VPS 无法运行虚拟机。请选择独立服务器或支持 KVM 的主机方案。',
  'KVM not allowed': '无 KVM 访问权限',
  'No systemd for the user': '未启用用户级 systemd',
  'Little free space': '可用空间不足',
  'Free at least 10 GB in the user’s home.': '请在用户主目录下至少释放 10 GB 可用空间。',
  'A Linux KVM server for isolated microVMs, or any standard Linux VPS (no KVM) for Direct VPS mode.':
    '支持 KVM 的 Linux 服务器（可运行多台隔离微虚拟机），或任意普通 Linux VPS（无 KVM，Direct VPS 模式）。',
  'Host': '主机地址',
  'Port': '端口',
  'Key': '密钥',
  'New key in the Keychain': '在钥匙串中生成新密钥',
  'Add this key to ~/.ssh/authorized_keys of {user} on the server, then check it:':
    '请将此公钥添加到服务器上 {user} 的 ~/.ssh/authorized_keys 中，然后点击“检测”：',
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
  'Server’s key': '服务器主机密钥',
  'Pinned at the first connection. On the server, ssh-keygen -lf on its host key prints the same.':
    '首次连接时已固定指纹。在服务器上对主机密钥运行 ssh-keygen -lf 会输出相同结果。',
  'This is not available on a server yet.': '远程服务器暂不支持此功能。',
  'This server is not there any more.': '此服务器已不存在。',
  'Machines cannot run on «{name}»: check the server first.': '无法在“{name}”上运行虚拟机：请先检测服务器。',
  'Profiles live on this server ({profiles}): delete them first.':
    '此服务器上仍有配置（{profiles}）：请先删除这些配置。',
  'The host is a name or an address: letters, digits, «.», «-» or «:».':
    '主机须为域名或 IP 地址：仅支持字母、数字、“.”、“-”或“:”。',
  'The user starts with a letter or «_» and has up to 32 lowercase letters, digits, «-» or «_».':
    '用户名须以字母或“_”开头，最多 32 个小写字母、数字、“-”或“_”。',
  'A server name is 1–40 characters.': '服务器名称须为 1–40 个字符。',
  'Choose a key from the list.': '请从列表中选择一个密钥。',
  'The port is a number from 1 to 65535.': '端口须为 1 到 65535 之间的数字。',
  'A server is reached directly or through an HTTP proxy, SOCKS5 proxy, or WireGuard tunnel.':
    '服务器可通过直连、HTTP 代理、SOCKS5 代理或 WireGuard 隧道连接。',
  'Choose the WireGuard configuration file again.': '请重新选择 WireGuard 配置文件。',
  'Local disk encryption is not available on this computer.':
    '这台电脑不支持本地磁盘加密。',
  'The disk encryption key is missing from the secret store.':
    '密钥存储中缺少磁盘加密密钥。',
  'The encrypted disk container could not be opened or locked.':
    '无法打开或锁定加密磁盘容器。',
  'Server «{name}» does not have gocryptfs and FUSE available.':
    '服务器“{name}”未提供 gocryptfs 和 FUSE。',
  'Root login is not used for machines': '不会以 root 身份运行机器',
  'anclav does not run machines as root. Create a dedicated anclav user without sudo, add it to kvm, enable lingering, copy this server’s key, and switch login to anclav.':
    'anclav 不会以 root 身份运行机器。创建不带 sudo 权限的专用 anclav 用户，将其加入 kvm 组，启用 lingering，复制此服务器的密钥，并将登录切换为 anclav。',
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
  '«{name}» does not support custom CPU identity (requires arm64 Linux 6.15+).':
    '“{name}”不支持自定义 CPU 标识（需要 arm64 Linux 6.15+）。',
  'Install server part': '安装服务端组件',
  'Add {user} to the kvm group, then log in again:': '将 {user} 添加到 kvm 组，然后重新登录：',
  'Machines run as the user’s services. Enable lingering for {user}:': '机器作为用户服务运行。请为 {user} 启用 lingering：',
  '«Install» turns lingering on; if the server refuses, run for {user}:': '“安装”会自动启用 lingering；如果服务器拒绝，请为 {user} 运行：',
  'Connect a remote server': '连接远程服务器',
  'No local VM runtime installed. Remote servers work without it.':
    '尚未安装本地 VM 运行时。远程服务器无需本地运行时即可使用。',
  'No VM runtime installed yet. Finish setup or connect a remote server.':
    '尚未安装 VM 运行时。请完成设置或直接连接远程服务器。',
  'KVM · MicroVMs': 'KVM · 微虚拟机',
  'Direct VPS': 'Direct VPS',
  'Direct VPS · 1 profile': 'Direct VPS · 1 个配置',
  'Direct VPS network · Host Vault proxy': 'Direct VPS 网络 · 主机 Vault 代理',
  'Server': '服务器',
  '1 profile per VPS': '每台 VPS 限 1 个配置',
  'Host hardware': '宿主机硬件',
  'Uses VPS CPU, RAM, and disk directly. MicroVM resource sizing and microVM disk encryption require KVM.':
    '直接使用 VPS 的 CPU、内存和磁盘。微虚拟机规格调整与磁盘加密需要 KVM。',
  'Direct VPS network': 'Direct VPS 网络',
  'VPS address': 'VPS 地址',
  'Outbound traffic uses the VPS network directly (no smoltcp fail-closed virtual NIC).':
    '出站流量直接使用 VPS 网络（无 smoltcp fail-closed 虚拟网卡）。',
  'Host Vault proxy': '主机 Vault 代理',
  'API keys stay strictly in host RAM and are injected over an authenticated SSH reverse tunnel.':
    'API 密钥仅保留在本地主机内存中，通过认证的 SSH 反向隧道注入。',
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
  'Direct VPS mode (no /dev/kvm)': 'Direct VPS 模式（无 /dev/kvm）',
  'Direct VPS mode (Advanced)': 'Direct VPS 模式（高级）',
  'Run 1 profile directly on this server without a KVM microVM.':
    '不使用 KVM 微虚拟机，直接在此服务器上运行 1 个配置。',
  'Remote servers support full KVM microVMs or Direct VPS mode (1 profile per standard Linux VPS without /dev/kvm).':
    '远程服务器支持完整的 KVM 微虚拟机或 Direct VPS 模式（无 /dev/kvm 的普通 Linux VPS，每台限 1 个配置）。',
  'No servers yet. Connect a Linux KVM server for multiple isolated microVMs, or any Linux VPS without KVM for Direct VPS mode (1 profile per VPS).':
    '暂无服务器。连接支持 KVM 的 Linux 服务器可运行多个隔离微虚拟机，或连接任意无 KVM 的 Linux VPS 使用 Direct VPS 模式（每台 VPS 限 1 个配置）。',
  '1 VPS = 1 profile. Active: VPS isolation, .git/hooks quarantine, host Vault proxy & Request journal, Terminal, Files, Projects, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Unavailable: multi-profile microVMs, VM sizing/encryption, fail-closed smoltcp exit & hardware Device Identity.':
    '1 台 VPS = 1 个配置。可用：VPS 隔离、.git/hooks 隔离区、主机 Vault 代理与请求日志、终端、文件、项目、端口、进程、保险库、AI 代理与用户态 Camoufox 浏览器。不可用：多配置微虚拟机、VM 规格/加密、fail-closed smoltcp 出口与硬件设备身份。',
  'Direct VPS mode (1 profile per VPS): runs directly on the server with host Vault proxy & Request journal, .git/hooks quarantine, Terminal, Files, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Uses the VPS network directly; microVM sizing, disk encryption & hardware Device Identity require KVM.':
    'Direct VPS 模式（每台 VPS 限 1 个配置）：直接在服务器上运行，支持主机 Vault 代理与请求日志、.git/hooks 隔离区、终端、文件、端口、进程、保险库、AI 代理与用户态 Camoufox 浏览器。直接使用 VPS 网络；微虚拟机规格、磁盘加密与硬件设备身份需要 KVM。',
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
  'Search saved proxies…': '搜索已保存的代理…',
  'No matching proxies': '没有匹配的代理',
}
