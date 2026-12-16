/* Japanese for the person's servers: Settings → Servers, «Add server», a new
   profile's location and the servers' errors (part of `../ja.ts`). */
export const jaServers: Record<string, string> = {
  'Servers': 'サーバー',
  'Beta': 'ベータ',
  'Remote KVM servers are currently in Beta. All features remain active while remote management continues to mature.':
    'リモート KVM サーバーは現在ベータ版です。すべての機能は利用でき、リモート管理は引き続き改善中です。',
  'Add server': 'サーバーを追加',
  "Couldn't load the servers": 'サーバーを読み込めませんでした',
  'Loading the servers': 'サーバーを読み込み中',
  'No servers yet. A profile made on a server runs there around the clock; the server needs Linux with KVM.':
    'サーバーはまだありません。サーバー上に作成したプロファイルは 24 時間稼働します。KVM 対応の Linux サーバーが必要です。',
  'State': '状態',
  'Login': 'ログイン',
  'Key «{name}» from ~/.ssh': '~/.ssh の鍵「{name}」',
  'A key kept in the Keychain; add its public half to the server’s ~/.ssh/authorized_keys:':
    'キーチェーンに保存された鍵です。公開鍵をサーバーの ~/.ssh/authorized_keys に追加してください：',
  'Start machines again after a reboot': '再起動後にマシンを自動起動',
  'When the app reaches the server after it restarted, the machines that ran start again.':
    'サーバー再起動後にアプリが接続すると、稼働していたマシンを再び起動します。',
  'Server «{name}» restarted — {n} machine was running.|Server «{name}» restarted — {n} machines were running.':
    'サーバー「{name}」が再起動しました — {n} 台のマシンが稼働中でした。',
  'Start them': 'まとめて起動',
  'Dismiss': '閉じる',
  'Remove server': 'サーバーを削除',
  'Machines would stop at logout': 'ログアウト時にマシンが停止します',
  'Swap is on': 'スワップが有効です',
  'The machines’ memory, with their keys, may be written to the server’s disk: turn swap off.':
    '鍵を含むマシンのメモリがサーバーのディスクに書き出される恐れがあります。スワップを無効にしてください。',
  'Server part': 'サーバーコンポーネント',
  'Checking the server…': 'サーバーを確認中…',
  'Uploading: {n}%': 'アップロード中：{n}%',
  'Uploading…': 'アップロード中…',
  'Unpacking…': '展開中…',
  'Removing…': '削除中…',
  'Version {v} is installed.': 'バージョン {v} がインストール済みです。',
  'Not installed: machines need it to run on this server.': '未インストール：このサーバーでマシンを実行するには必要です。',
  'Remove from the server': 'サーバーから削除',
  'Uninstall the server part from «{name}»?': '「{name}」からサーバーコンポーネントをアンインストールしますか？',
  'anclav’s programs and the machines’ service go from the server; the profiles’ folders stay.':
    'anclav のプログラムとマシン用サービスがサーバーから削除されます。プロファイルのフォルダは残ります。',
  'This build of anclav has no server part for {arch} servers.':
    'このビルドの anclav には {arch} サーバー用のコンポーネントが含まれていません。',
  'Remove server «{name}»?': 'サーバー「{name}」を削除しますか？',
  'The app forgets the server and its key. Nothing on the server is changed.':
    'アプリはこのサーバーと鍵の情報を削除します。サーバー側には一切変更を加えません。',
  'Connection': '接続方式',
  'Directly': '直接接続',
  'Through a SOCKS5 proxy or Tor': 'SOCKS5 プロキシまたは Tor 経由',
  'Tor: 127.0.0.1:9150 (Tor Browser) or 127.0.0.1:9050.': 'Tor：127.0.0.1:9150（Tor Browser）または 127.0.0.1:9050。',
  'Through an HTTP proxy': 'HTTP プロキシ経由',
  'Through a WireGuard tunnel': 'WireGuard トンネル経由',
  'The server sees this computer’s address.': 'サーバーにはこのコンピュータのアドレスが見えます。',
  'The server sees the WireGuard peer’s address, not this computer’s.':
    'サーバーにはこのコンピュータではなく、WireGuard ピアのアドレスが見えます。',
  'The server will see the proxy’s or VPN’s address, not this computer’s.':
    'サーバーにはこのコンピュータではなく、プロキシまたは VPN のアドレスが見えます。',
  'Machines cannot run here': 'ここではマシンを実行できません',
  'kernel {v}': 'カーネル {v}',
  '{n} GB free': '空き {n} GB',
  'No connection through {route}': '{route} 経由で接続できません',
  'the proxy': 'プロキシ',
  'the WireGuard tunnel': 'WireGuard トンネル',
  'The server does not let the app in': 'サーバーがアプリの接続を拒否しました',
  'Not Linux': 'Linux ではありません',
  'Machines run on Linux servers only.': 'マシンは Linux サーバー上でのみ実行できます。',
  'Another processor': '非対応プロセッサ',
  'Machines run on x86_64 and arm64 servers.': 'マシンは x86_64 および arm64 サーバーで実行できます。',
  'No KVM': 'KVM なし',
  'The server has no /dev/kvm: a VPS without nested virtualization cannot run machines. Choose a dedicated server or a plan with KVM.':
    'サーバーに /dev/kvm がありません。ネスト仮想化のない VPS ではマシンを実行できません。専用サーバーまたは KVM 対応プランを選んでください。',
  'KVM not allowed': 'KVM の権限がありません',
  'No systemd for the user': 'ユーザー用 systemd がありません',
  'Little free space': '空き容量不足',
  'Free at least 10 GB in the user’s home.': 'ユーザーのホームディレクトリに最低 10 GB の空き容量を確保してください。',
  'A Linux KVM server for isolated microVMs, or any standard Linux VPS (no KVM) for Direct VPS mode.':
    '分離されたマイクロ VM を実行する KVM 対応 Linux サーバー、または Direct VPS モード用の通常の Linux VPS（KVM 不要）。',
  'Host': 'ホスト',
  'Port': 'ポート',
  'Key': '鍵',
  'New key in the Keychain': 'キーチェーンに新しい鍵を作成',
  'Add this key to ~/.ssh/authorized_keys of {user} on the server, then check it:':
    'この鍵をサーバーの {user} の ~/.ssh/authorized_keys に追加してから確認してください：',
  'Location': '実行場所',
  'Encrypt environment': '環境を暗号化',
  'Environment encryption': '環境の暗号化',
  'AES-256 encrypted container on this computer; key kept in the vault.':
    'このコンピュータ上の AES-256 暗号化コンテナ。鍵はボールトに保管されます。',
  "Encrypts this profile's disk on the server with gocryptfs; the key stays in this computer's secret store.":
    'gocryptfs でサーバー上のこのプロファイルのディスクを暗号化します。鍵はこのコンピュータのシークレットストアに保管されます。',
  'Encrypted': '暗号化済み',
  'Connected': '接続済み',
  'Server not reachable since {time}: the machine keeps running': '{time} からサーバーに到達できません：マシンは稼働を継続しています',
  'Server’s key': 'サーバー鍵',
  'Pinned at the first connection. On the server, ssh-keygen -lf on its host key prints the same.':
    '初回接続時に固定されました。サーバー上でホスト鍵に ssh-keygen -lf を実行すると同じ値が表示されます。',
  'This is not available on a server yet.': 'サーバー上ではまだ利用できません。',
  'This server is not there any more.': 'このサーバーはもう存在しません。',
  'Machines cannot run on «{name}»: check the server first.': '「{name}」ではマシンを実行できません。先にサーバーを確認してください。',
  'Profiles live on this server ({profiles}): delete them first.':
    'このサーバー上にプロファイル（{profiles}）があります。先に削除してください。',
  'The host is a name or an address: letters, digits, «.», «-» or «:».':
    'ホストにはホスト名またはアドレス（英数字・「.」・「-」・「:」）を入力してください。',
  'The user starts with a letter or «_» and has up to 32 lowercase letters, digits, «-» or «_».':
    'ユーザー名は英字または「_」で始まり、英小文字・数字・「-」・「_」で最大 32 文字です。',
  'A server name is 1–40 characters.': 'サーバー名は 1〜40 文字で入力してください。',
  'Choose a key from the list.': '一覧から鍵を選択してください。',
  'The port is a number from 1 to 65535.': 'ポートは 1〜65535 の数値で指定してください。',
  'A server is reached directly or through an HTTP proxy, SOCKS5 proxy, or WireGuard tunnel.':
    'サーバーへは直接接続、HTTP / SOCKS5 プロキシ、または WireGuard トンネル経由で接続します。',
  'Choose the WireGuard configuration file again.': 'WireGuard 設定ファイルをもう一度選択してください。',
  'Local disk encryption is not available on this computer.':
    'このコンピュータではローカルディスク暗号化を利用できません。',
  'The disk encryption key is missing from the secret store.':
    'シークレットストアにディスク暗号化鍵が見つかりません。',
  'The encrypted disk container could not be opened or locked.':
    '暗号化ディスクコンテナを開くかロックできませんでした。',
  'Server «{name}» does not have gocryptfs and FUSE available.':
    'サーバー「{name}」では gocryptfs と FUSE を利用できません。',
  'Root login is not used for machines': 'root ログインではマシンを実行しません',
  'anclav does not run machines as root. Create a dedicated anclav user without sudo, add it to kvm, enable lingering, copy this server’s key, and switch login to anclav.':
    'anclav は root でマシンを実行しません。sudo 権限なしの専用ユーザー anclav を作成し、kvm グループに追加して lingering を有効にし、このサーバーの鍵をコピーしてログインを anclav に切り替えます。',
  'Create anclav user': 'anclav ユーザーを作成',
  'Hosted profiles': 'このサーバー上のプロファイル',
  'Delete the profiles on this server before removing it.': 'このサーバーを削除する前に、上のプロファイルを削除してください。',
  'On {server}': '{server} 上',
  "Sites see the server's IP address and its provider.": 'サイトにはこのサーバーの IP アドレスとプロバイダーが見えます。',
  'Found on this computer': 'このコンピュータで検出',
  'Refresh discovered servers': '検出されたサーバーを更新',
  'Discovered servers pages': '検出されたサーバーのページ',
  'Custom CPU identity unavailable (requires arm64 Linux 6.15+).':
    'カスタム CPU ID は利用できません（arm64 Linux 6.15 以降が必要）。',
  '«{name}» does not support custom CPU identity (requires arm64 Linux 6.15+).':
    '「{name}」はカスタム CPU ID に対応していません（arm64 Linux 6.15 以降が必要）。',
  'Install server part': 'サーバー部品をインストール',
  'Add {user} to the kvm group, then log in again:': '{user} を kvm グループに追加してから再度ログインしてください：',
  'Machines run as the user’s services. Enable lingering for {user}:': 'マシンはユーザーサービスとして動作します。{user} の lingering を有効にしてください：',
  '«Install» turns lingering on; if the server refuses, run for {user}:': '「インストール」で lingering が有効になります。サーバーが拒否した場合は {user} に対して次を実行してください：',
  'Connect a remote server': 'リモートサーバーを接続',
  'No local VM runtime installed. Remote servers work without it.':
    'ローカル VM ランタイムは未インストールです。リモートサーバーはこれなしで利用できます。',
  'No VM runtime installed yet. Finish setup or connect a remote server.':
    'VM ランタイムがまだインストールされていません。セットアップを完了するかリモートサーバーを接続してください。',
  'KVM · MicroVMs': 'KVM · マイクロ VM',
  'Direct VPS': 'Direct VPS',
  'Direct VPS · 1 profile': 'Direct VPS · 1 プロファイル',
  'Direct VPS network · Host Vault proxy': 'Direct VPS ネットワーク · ホスト Vault プロキシ',
  'Server': 'サーバー',
  '1 profile per VPS': '1 VPS = 1 プロファイル',
  'Host hardware': 'ホストハードウェア',
  'Uses VPS CPU, RAM, and disk directly. MicroVM resource sizing and microVM disk encryption require KVM.':
    'VPS の CPU・RAM・ディスクを直接使用します。マイクロ VM のリソース調整とディスク暗号化には KVM が必要です。',
  'Direct VPS network': 'Direct VPS ネットワーク',
  'VPS address': 'VPS アドレス',
  'Outbound traffic uses the VPS network directly (no smoltcp fail-closed virtual NIC).':
    '外向き通信は VPS ネットワークを直接使用します（smoltcp fail-closed 仮想 NIC なし）。',
  'Host Vault proxy': 'ホスト Vault プロキシ',
  'API keys stay strictly in host RAM and are injected over an authenticated SSH reverse tunnel.':
    'API キーはホストの RAM 内にのみ保持され、認証済み SSH リバーストンネル経由で注入されます。',
  'Bridge listening TCP servers on the VPS to 127.0.0.1 on this computer over SSH.':
    'VPS 上で待機中の TCP サーバーを SSH 経由でこのコンピュータの 127.0.0.1 へ転送します。',
  'Open Ports': 'ポートを開く',
  'Per-VM WireGuard, SOCKS5, and Tor fail-closed exits require a KVM microVM.':
    'VM ごとの WireGuard・SOCKS5・Tor の fail-closed 出口には KVM マイクロ VM が必要です。',
  'One-way SSH tunnel (this computer 127.0.0.1 → VPS loopback). The VPS still cannot reach this computer or its network.':
    '片方向 SSH トンネル（このコンピュータの 127.0.0.1 → VPS ループバック）。VPS からこのコンピュータやそのネットワークには到達できません。',
  'Requires microVM (KVM)': 'マイクロ VM (KVM) が必要',
  'Direct VPS mode: browser traffic exits directly through the VPS network (no smoltcp fail-closed exit). Hardware MIDR_EL1 and Font ISO mounts require a KVM microVM.':
    'Direct VPS モード：ブラウザ通信は VPS ネットワークから直接出ます（smoltcp fail-closed 出口なし）。ハードウェア MIDR_EL1 と Font ISO マウントには KVM マイクロ VM が必要です。',
  'Direct VPS mode (no /dev/kvm)': 'Direct VPS モード（/dev/kvm なし）',
  'Direct VPS mode (Advanced)': 'Direct VPS モード（詳細設定）',
  'Run 1 profile directly on this server without a KVM microVM.':
    'KVM マイクロ VM を使わず、このサーバー上で 1 プロファイルを直接実行します。',
  'Remote servers support full KVM microVMs or Direct VPS mode (1 profile per standard Linux VPS without /dev/kvm).':
    'リモートサーバーは完全な KVM マイクロ VM または Direct VPS モード（/dev/kvm なしの通常 Linux VPS で 1 プロファイル）に対応します。',
  'No servers yet. Connect a Linux KVM server for multiple isolated microVMs, or any Linux VPS without KVM for Direct VPS mode (1 profile per VPS).':
    'サーバーはまだありません。複数の隔離マイクロ VM には Linux KVM サーバー、KVM なしの通常 Linux VPS には Direct VPS モード（1 VPS = 1 プロファイル）を接続できます。',
  '1 VPS = 1 profile. Active: VPS isolation, .git/hooks quarantine, host Vault proxy & Request journal, Terminal, Files, Projects, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Unavailable: multi-profile microVMs, VM sizing/encryption, fail-closed smoltcp exit & hardware Device Identity.':
    '1 VPS = 1 プロファイル。有効：VPS 隔離、.git/hooks 検疫、ホスト Vault プロキシとリクエスト履歴、ターミナル、ファイル、プロジェクト、ポート、プロセス、Vault、AI エージェント、ユーザー空間 Camoufox ブラウザ。非対応：複数マイクロ VM、VM リソース/暗号化、fail-closed smoltcp 出口、ハードウェア Device Identity。',
  'Direct VPS mode (1 profile per VPS): runs directly on the server with host Vault proxy & Request journal, .git/hooks quarantine, Terminal, Files, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Uses the VPS network directly; microVM sizing, disk encryption & hardware Device Identity require KVM.':
    'Direct VPS モード（1 VPS = 1 プロファイル）：ホスト Vault プロキシとリクエスト履歴、.git/hooks 検疫、ターミナル、ファイル、ポート、プロセス、Vault、AI エージェント、ユーザー空間 Camoufox ブラウザを備えてサーバー上で直接動作します。VPS ネットワークを直接使用し、マイクロ VM リソース設定・ディスク暗号化・ハードウェア Device Identity には KVM が必要です。',
  '«{name}» runs in Direct VPS mode and already hosts «{existing}» (1 profile per VPS).':
    '「{name}」は Direct VPS モードで稼働しており、すでに「{existing}」が配置されています（1 VPS = 1 プロファイル）。',
  '{feature} is not available in Direct VPS mode.':
    '{feature} は Direct VPS モードでは利用できません。',
  'Connected as root': 'root で接続中',
  'Machines can run as root, or you can create a dedicated non-root anclav user without sudo.':
    'マシンは root のまま実行できますが、sudo 権限のない専用の anclav ユーザーを作成することもできます。',
  'Edit server': 'サーバーを編集',
  'Keep current key': '現在の鍵をそのまま使う',
  'Changing host, port, user, or key resets the connection check.':
    'ホスト、ポート、ユーザー、または鍵を変更すると接続チェックがリセットされます。',
  'No ready servers yet': '利用可能なサーバーはまだありません',
  'Delete the profiles on this server before changing its address or login.':
    'アドレスやログインを変更する前に、このサーバー上のプロファイルを削除してください。',
  'Add server…': 'サーバーを追加…',
  'Requires KVM microVM (unavailable in Direct VPS mode).':
    'KVM マイクロ VM が必要です（Direct VPS モードでは利用できません）。',
  'Requires gocryptfs on this server.': 'このサーバーに gocryptfs が必要です。',
  'Search saved proxies…': '保存済みプロキシを検索…',
  'No matching proxies': '一致するプロキシがありません',
}
