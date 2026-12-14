/* Simplified Chinese for the core's failures (`shared/core-errors.ts`; part of `../zh.ts`). */
export const zhErrors: Record<string, string> = {
  'Something went wrong.': '发生错误。',
  'Something went wrong inside the app.': '应用内部发生错误。',
  'This profile is not there any more.': '此配置已不存在。',
  'A profile named «{name}» exists already.': '名为“{name}”的配置已存在。',
  'Give the profile a name.': '请为配置输入名称。',
  'A profile name is at most {max} characters.': '配置名称最多 {max} 个字符。',
  'A profile name cannot hold line breaks or other control characters.':
    '配置名称不能包含换行符或其他控制字符。',
  'Up to 63 lowercase letters, digits and «-», not first or last.':
    '最多 63 个小写字母、数字和“-”，且“-”不能在开头或结尾。',
  'Up to 32 lowercase letters, digits, «-» and «_», starting with a letter.':
    '最多 32 个小写字母、数字、“-”和“_”，须以字母开头。',
  '«{name}» is a system account: choose another name.': '“{name}”是系统保留账号：请选择其他名称。',
  'Not a time zone, such as Europe/Berlin or UTC.': '无效的时区，例如 Europe/Berlin 或 UTC。',
  'Not a language setting, such as en_US.UTF-8.': '无效的语言区域设置，例如 en_US.UTF-8。',
  'Cores must be between 1 and {max}.': '核心数须在 1 到 {max} 之间。',
  'Memory must be between {min} and {max}.': '内存须在 {min} 到 {max} 之间。',
  'The disk must be between {min} and {max}.': '磁盘容量须在 {min} 到 {max} 之间。',
  'The disk is {have} and cannot shrink to {want}: what was written to it stays.':
    '磁盘当前为 {have}，无法缩小到 {want}：已写入的数据空间无法缩减。',
  'This CPU model is not in the list.': '此 CPU 型号不在列表中。',
  'Implementer 0x61 is Apple: the machine would show who made this computer.':
    '厂商标识 0x61 代表 Apple：这会向虚拟机暴露此电脑的制造商。',
  'The machine is running: stop it first.': '虚拟机正在运行：请先停止。',
  'The machine is stopped: start it first.': '虚拟机已停止：请先启动。',
  'The machine did not answer in time.': '虚拟机响应超时。',
  'The machine is already starting or stopping.': '虚拟机正在启动或停止中。',
  'The machine was started by an older version of anclav: restart it.':
    '此虚拟机由旧版 anclav 启动：请重启虚拟机。',
  'The browser is not installed in this profile: install it in its Browser tab.':
    '此配置尚未安装浏览器：请在“浏览器”标签页中安装。',
  'The machine started without the browser: restart it to use the browser.':
    '虚拟机启动时未加载浏览器：请重启虚拟机以使用浏览器。',
  'The part of anclav that runs machines is missing ({path}). Install anclav again.':
    '缺少运行虚拟机所需的 anclav 组件（{path}）。请重新安装 anclav。',
  'A part of anclav that ssh needs is missing ({path}). Install anclav again.':
    '缺少 SSH 所需的 anclav 组件（{path}）。请重新安装 anclav。',
  'The machine did not start.': '虚拟机未能启动。',
  'The last sync of {projects} did not finish: its newest changes are only on the machine’s disk. Start and stop the machine to sync them.':
    '{projects} 的上次同步未完成：最新更改仅保存在虚拟机磁盘中。请启动后再停止虚拟机以完成同步。',
  'Some profile folders cannot be read ({folders}), so nothing was removed.':
    '部分配置文件夹无法读取（{folders}），因此未删除任何内容。',
  'There is no project «{name}» any more.': '项目“{name}”已不存在。',
  'A project name is 1–64 letters, digits, «.», «_» or «-», not starting with «.».':
    '项目名称须为 1–64 个字母、数字、“.”、“_”或“-”，且不能以“.”开头。',
  'The project’s folder must be a full path.': '项目文件夹须使用完整路径。',
  '«{path}» is not there any more.': '“{path}”已不存在。',
  '«{path}» is not a folder.': '“{path}”不是文件夹。',
  'A name to skip is a name, *.ext or prefix*, without «/».': '忽略规则须为文件名、*.ext 或 prefix*，不能包含“/”。',
  'The profile has a project named «{name}» already.': '此配置中已有同名项目“{name}”。',
  '{folder} is inside the folder of project «{project}», or holds it.':
    '{folder} 位于项目“{project}”的文件夹内，或包含了该项目文件夹。',
  '{folder} holds your whole home folder: choose a folder inside it.':
    '{folder} 包含整个主文件夹：请选择其下的子文件夹。',
  'A project cannot be inside anclav’s own data or hold it.':
    '项目不能位于 anclav 数据目录内或包含该目录。',
  '{folder} holds keys or the system’s data: choose another folder.':
    '{folder} 包含密钥或系统数据：请选择其他文件夹。',
  'Choose the folder again.': '请重新选择文件夹。',
  '«{path}» is not a file of the project.': '“{path}”不属于此项目的文件。',
  'Finder could not show it.': '访达无法显示该项目。',
  'No «*.» needed: {host} blocks every name under it already.': '无需填写“*.”：{host} 已自动屏蔽其下所有子域名。',
  'Type a host name of two parts or more, such as telemetry.example.com.':
    '请输入至少包含两级的主机名，例如 telemetry.example.com。',
  '{host} is too broad to block: it is a public suffix or holds a coding tool’s own service. Name the telemetry host itself.':
    '{host} 范围过宽，无法屏蔽：它属于公共后缀或包含编程工具自身服务。请填写具体的遥测主机名。',
  'An environment variable is NAME=value in plain characters.':
    '环境变量须为纯字符形式的 NAME=value。',
  '{host} is blocked by the {preset} preset: turn the preset off to allow it.':
    '{host} 当前被“{preset}”预设屏蔽：关闭该预设即可放行。',
  '{host} is not on the block list.': '{host} 不在屏蔽列表中。',
  'Type the proxy’s address as host:port.': '请按 host:port 格式输入代理地址。',
  'The proxy’s host must be a host name or an IP address.': '代理主机须为主机名或 IP 地址。',
  'The proxy’s port must be between 1 and 65535.': '代理端口须在 1 到 65535 之间。',
  'The user and password must be 1–255 characters without control characters.':
    '用户名和密码须为 1–255 个字符，且不能包含控制字符。',
  'Type the password for this user.': '请输入该用户的密码。',
  'Paste a proxy line: there is nothing to read.': '请粘贴代理字符串：当前内容为空。',
  'Paste one line: the text has several.': '请仅粘贴一行：当前文本包含多行。',
  'The proxy type must be http://, socks5://, socks5h:// or socks://.':
    '代理协议须为 http://、socks5://、socks5h:// 或 socks://。',
  'https:// proxies are not supported: use http:// or socks5://.':
    '不支持 https:// 代理：请使用 http:// 或 socks5://。',
  'The line has no port: add it as host:port.': '缺少端口号：请按 host:port 格式补充。',
  'A % in the user or password needs two hex digits after it; a % itself is %25.':
    '用户名或密码中的 % 后须跟两位十六进制数字；字面量 % 请写作 %25。',
  'The line is not like host:port, user:pass@host:port or host:port:user:pass.':
    '格式不符合 host:port、user:pass@host:port 或 host:port:user:pass。',
  'The password was given twice.': '密码被重复填写。',
  'The exit’s password or keys are missing from the secret store: set the exit again.':
    '密钥库中缺少该出口的密码或密钥：请重新配置网络出口。',
  'This WireGuard file cannot be used: {problem}': '无法使用此 WireGuard 文件：{problem}',
  'This screen size is not one the browser offers.': '浏览器不支持该屏幕分辨率。',
  'A page to open must be an http or https address.': '打开的网页须为 http 或 https 地址。',
  'The browser’s screen is closed.': '浏览器窗口已关闭。',
  'An API key is 8–512 letters, digits and «_ - . : /», on one line.':
    'API 密钥须为单行 8–512 个字母、数字及“_ - . : /”。',
  '{harness} reads no API key: it can only sign in.': '{harness} 不支持 API 密钥，仅支持账号登录。',
  '{harness} is not installed in this profile.': '此配置中未安装 {harness}。',
  'The terminal has ended.': '终端已结束。',
  'Terminal did not open.': '终端未能打开。',
  'The clipboard could not be read.': '无法读取剪贴板。',
  'Keep the log at least a day.': '日志至少保留 1 天。',
  'The machine has no way out to the network.': '虚拟机没有可用的网络出口。',
  'The machine could not be set up.': '无法初始化虚拟机。',
  'The machine’s network stopped: nothing it sends gets out. Restart the machine.':
    '虚拟机网络已中断：所有出站流量均被阻断。请重启虚拟机。',
  'The part of anclav that runs the machine stopped unexpectedly. Restart the machine.':
    '运行虚拟机的 anclav 组件意外停止。请重启虚拟机。',
  'The system in the machine did not answer as it started. Restart the machine.':
    '虚拟机内系统启动时无响应。请重启虚拟机。',
  'The system in the machine could not start what anclav needs. Restart the machine.':
    '虚拟机内系统无法启动 anclav 所需服务。请重启虚拟机。',
  'The machine stopped as it started.': '虚拟机在启动过程中停止。',
  'anclav could not read how this machine stands.': 'anclav 无法获取此虚拟机的状态。',
  'The project is larger than its limit of {limit} GB.': '项目体积超过 {limit} GB 上限。',
  'This computer’s disk is nearly full: the sync waits for space.':
    '此电脑磁盘空间即将耗尽：同步正在等待可用空间。',
  '«{path}» changed differently on both sides: settle it with git on one side.':
    '“{path}”在两端产生了冲突修改：请在其中一端使用 git 解决冲突。',
  'The sync cannot reach the machine; it tries again.': '同步服务无法连接虚拟机，正在重试。',
  'The sync with the machine broke off; it tries again.': '与虚拟机的同步连接已断开，正在重试。',
  'The sync stopped working. Restart the machine.': '同步服务已停止工作。请重启虚拟机。',
  'Your account on this computer could not be read, so nothing is synced.':
    '无法读取你在此电脑上的用户信息，因此未进行同步。',
  'A name is 1–32 lower-case letters, digits and «-», starting with a letter.':
    '名称须为 1–32 个小写字母、数字和“-”，且以字母开头。',
  'The address must be https, without a login, query or fragment.': '地址须为 https，且不能包含登录信息、查询参数或“#”。',
  'This address is on this computer or its network: choose that place.':
    '该地址位于此电脑或其局域网中：请选择对应的位置选项。',
  'Plain http only to a server on this computer or in its network, with its port.':
    '仅允许对本机或局域网内的服务器使用明文 http，且须指定端口。',
  'The address is not where the chosen place says.': '地址与所选位置不匹配。',
  'A model id is letters, digits and «. _ : / @ + -».': '模型 ID 只能包含字母、数字和“. _ : / @ + -”。',
  'Too many models for one endpoint.': '单个端点下的模型数量过多。',
  'Too many endpoints in this profile.': '此配置中的自定义模型端点过多。',
  'The profile already has an endpoint with this name.': '此配置中已存在同名端点。',
  'Another server of this computer or its network uses this port.': '本机或局域网中已有其他服务占用此端口。',
  'Claude Code speaks only the Anthropic API.': 'Claude Code 仅支持 Anthropic API。',
  'A header name uses letters, digits and «-»; its value must be plain ASCII.': '请求头名称只能包含字母、数字和「-」，值必须为纯 ASCII。',
  'Too many custom headers for one endpoint.': '单个端点的自定义请求头过多。',
  'The endpoint answered with something that is not a model list.': '端点返回的内容不是有效的模型列表。',
  'No such endpoint.': '该端点不存在。',
  'Claude Code uses this endpoint: switch it to Anthropic first.':
    'Claude Code 正在使用此端点：请先将其切换回 Anthropic。',
  'A name is capital letters, digits and «_», starting with a letter.':
    '名称须为大写字母、数字和“_”，且以字母开头。',
  'This variable belongs to the system: choose another name.': '此变量为系统保留变量：请更换名称。',
  'This variable is set by a provider’s or an endpoint’s key.': '此变量由提供商或端点的密钥自动设置。',
  'A value is visible characters on one line, without spaces.': '值须为单行可见字符，且不含空格。',
  'This folder is not there any more.': '此文件夹已不存在。',
  'A folder named «{name}» exists already.': '名为“{name}”的文件夹已存在。',
  'Give the folder a name.': '请为文件夹输入名称。',
  'A folder name is at most {max} characters.': '文件夹名称最多 {max} 个字符。',
  'A folder name cannot hold line breaks or other control characters.':
    '文件夹名称不能包含换行符或其他控制字符。',
  'Choose one of the folder colours.': '请选择一种文件夹颜色。',
  'You can keep at most {max} folders.': '最多可创建 {max} 个文件夹。',
  'This template is not there any more.': '此模板已不存在。',
  'A template named «{name}» exists already.': '名为“{name}”的模板已存在。',
  'Give the template a name.': '请为模板输入名称。',
  'A template name is at most {max} characters.': '模板名称最多 {max} 个字符。',
  'A template name cannot hold line breaks or other control characters.':
    '模板名称不能包含换行符或其他控制字符。',
  'You can keep at most {max} templates.': '最多可保留 {max} 个模板。',
  'The pinned IP must be a valid IPv4 or IPv6 address.': '锁定的 IP 须为有效的 IPv4 或 IPv6 地址。',
  'The pinned country must be a two-letter country code.': '锁定的国家/地区须为两位字母代码。',
  'The host build trust digest must be 64 lowercase hexadecimal characters.': '宿主构建信任摘要必须为 64 位小写十六进制字符。',
  'Build scripts changed since the last scan. Review the updated scripts and approve again.': '自上次扫描以来构建脚本已更改。请检查更新后的脚本并重新批准。',
  'The build tool «{tool}» is not supported.': '不支持构建工具 «{tool}»。',
  'The target address must be an http or https address.': '目标地址必须为 http 或 https 地址。',
  'Too many cookies in the session transfer.': '会话传输中的 Cookie 数量过多。',
  'The session transfer payload is too large.': '会话传输的数据量过大。',
  'The session transfer contains an invalid cookie.': '会话传输包含无效的 Cookie。',
  'The profile’s browser did not close in time for cookie import.': '该配置的浏览器未能在超时前关闭以导入 Cookie。',
  'A Chrome extension ID must be 32 lowercase letters from a to p.': 'Chrome 扩展程序 ID 必须为 32 位小写字母（a 到 p）。',
  'A Firefox add-on ID must be name@domain or a UUID in curly braces.': 'Firefox 附加组件 ID 必须为 name@domain 格式或带花括号的 UUID。',
  'A WireGuard exit cannot be chained over a TCP entry hop.': 'WireGuard 出口无法通过 TCP 入口节点中继。',
  'A WireGuard exit cannot be chained over a WireGuard entry hop.': 'WireGuard 出口无法通过 WireGuard 入口节点中继。',
  'An SSH server entry hop is not available for remote profiles.': '远程配置不支持使用 SSH 服务器作为入口节点。',
  'A server identifier must be 16 lowercase hexadecimal characters.':
    '服务器标识符必须为 16 位小写十六进制字符。',
  'The SSH public key must be a single line starting with ssh-ed25519.':
    'SSH 公钥必须是以 ssh-ed25519 开头的单行内容。',
  'Could not prepare «{name}» for the server part.':
    '无法为“{name}”准备服务端组件的安装环境。',
  'Could not upload the server part to «{name}».':
    '无法将服务端组件上传到“{name}”。',
  'Could not unpack the server part on «{name}».':
    '无法在“{name}”上解压服务端组件。',
  'Could not install the server part on «{name}».':
    '无法在“{name}”上安装服务端组件。',
  'Could not remove the server part from «{name}».':
    '无法从“{name}”移除服务端组件。',
  'Could not create the anclav user on «{name}».':
    '无法在“{name}”上创建 anclav 用户。',
  'The project contains a symlink pointing outside the project folder. Remove or replace it, then try again.':
    '项目包含指向项目文件夹外部的符号链接。请移除或替换它，然后重试。',
  'The project contains a hard-linked file, which cannot be approved for host builds. Replace it with a regular copy, then try again.':
    '项目包含硬链接文件，无法批准用于本机构建。请替换为普通文件副本后重试。',
  'The project contains a special file such as a socket or device node. Remove it from the project folder, then try again.':
    '项目包含套接字或设备节点等特殊文件。请将其从项目文件夹中移除后重试。',
  'The project folder path is not valid for host builds. Re-add the project folder and try again.':
    '项目文件夹路径无法用于本机构建。请重新添加项目文件夹后重试。',
  'The project’s build scripts could not be read. Check that the project folder exists and is accessible, then try again.':
    '无法读取项目的构建脚本。请确认项目文件夹存在且可访问，然后重试。',
  'This external app is not supported.': '不支持此外部应用。',
  '{name} is not installed on this computer.': '此电脑未安装 {name}。',
  'The folder path inside the machine is not valid.': '虚拟机内的文件夹路径无效。',
  'Move anclav.app to Applications before connecting external apps over SSH.':
    '通过 SSH 连接外部应用前，请先将 anclav.app 移动到「应用程序」文件夹。',
  'Could not open {name}.': '无法打开 {name}。',
  'Could not open the external app.': '无法打开外部应用。',
  'A Hardware ID is a 32-bit hex value whose architecture digit is f, such as 0x413fd0c1.': '硬件 ID 是一个架构位为 f 的 32 位十六进制值，例如 0x413fd0c1。',
  'There is no VM runtime yet: import one in Settings → Machines & Storage.': '尚未安装 VM 运行时：请在设置 → 机器与存储中导入。',
  'The VM runtime was built for another version of anclav: import the new one in Settings → Machines & Storage.': '此 VM 运行时是为其他版本的 anclav 构建的：请在设置 → 机器与存储中导入新版。',
  'This machine’s VM runtime has no Browser component: import the new VM runtime in Settings → Machines & Storage, then restart the machine.': '此机器的 VM 运行时不含浏览器组件：请在设置 → 机器与存储中导入新的 VM 运行时，然后重启机器。',
  'The downloaded VM runtime failed its check and was not used. Try again later.': '下载的 VM 运行时未通过校验，未被使用。请稍后重试。',
  'Not enough free disk space for the VM runtime: {need} needed, {free} free.': '磁盘可用空间不足以存放 VM 运行时：需要 {need}，可用 {free}。',
  'Isolated Browser releases could not be found on GitHub.': '在 GitHub 上找不到隔离浏览器的发布版本。',
  'The Isolated Browser download exceeded the allowed size limit.': '隔离浏览器下载超出了允许的大小限制。',
  'The downloaded Isolated Browser package failed its checksum check and was not used.': '下载的隔离浏览器安装包未通过校验和验证，未被使用。',
  'The downloaded Isolated Browser file is not a valid archive.': '下载的隔离浏览器文件不是有效的压缩包。',
  'This name belongs to a provider or an AI agent: choose another.': '此名称已被提供商或 AI 代理占用：请选择其他名称。',
}
