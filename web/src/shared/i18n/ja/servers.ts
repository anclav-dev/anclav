/* Japanese for the person's servers: Settings → Servers, «Add server», a new
   profile's location and the servers' errors (part of `../ja.ts`). */
export const jaServers: Record<string, string> = {
  'Servers': 'サーバー',
  'Beta': 'ベータ',
  'Add server': 'サーバーを追加',
  "Couldn't load the servers": 'サーバーを読み込めませんでした',
  'Loading the servers': 'サーバーを読み込み中',
  'State': '状態',
  'Login': 'ログイン',
  'Key «{name}» from {sshDir}': '{sshDir} の鍵「{name}」',
  'Start machines again after a reboot': '再起動後にマシンを自動起動',
  'When the app reaches the server after it restarted, the machines that ran start again.':
    'サーバー再起動後にアプリが接続すると、稼働していたマシンを再び起動します。',
  'Server «{name}» restarted — {n} machine was running.|Server «{name}» restarted — {n} machines were running.':
    'サーバー「{name}」が再起動しました — {n} 台のマシンが稼働中でした。',
  'Start them': 'まとめて起動',
  'Dismiss': '閉じる',
  'Remove server': 'サーバーを削除',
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
  'Through a WireGuard tunnel': 'WireGuard トンネル経由',
  'The server sees this computer’s address.': 'サーバーにはこのコンピュータのアドレスが見えます。',
  'The server sees the WireGuard peer’s address, not this computer’s.':
    'サーバーにはこのコンピュータではなく、WireGuard ピアのアドレスが見えます。',
  'kernel {v}': 'カーネル {v}',
  '{size} free': '空き {size}',
  'No connection through {route}': '{route} 経由で接続できません',
  'the proxy': 'プロキシ',
  'the WireGuard tunnel': 'WireGuard トンネル',
  'The server does not let the app in': 'サーバーがアプリの接続を拒否しました',
  'Not Linux': 'Linux ではありません',
  'Machines run on Linux servers only.': 'マシンは Linux サーバー上でのみ実行できます。',
  'Another processor': '非対応プロセッサ',
  'Machines run on x86_64 and arm64 servers.': 'マシンは x86_64 および arm64 サーバーで実行できます。',
  'No systemd for the user': 'ユーザー用 systemd がありません',
  'Little free space': '空き容量不足',
  'Free at least 10 GB in the user’s home.': 'ユーザーのホームディレクトリに最低 10 GB の空き容量を確保してください。',
  'A Linux KVM server for isolated microVMs, or any standard Linux VPS (no KVM) for Direct VPS mode.':
    '分離されたマイクロ VM を実行する KVM 対応 Linux サーバー、または Direct VPS モード用の通常の Linux VPS（KVM 不要）。',
  'Host': 'ホスト',
  'Port': 'ポート',
  'Key': '鍵',
  'New key in {store}': '{store} に新しい鍵を作成',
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
  'This is not available on a server yet.': 'サーバー上ではまだ利用できません。',
  'This server is not there any more.': 'このサーバーはもう存在しません。',
  'Machines cannot run on «{name}»: check the server first.': '「{name}」ではマシンを実行できません。先にサーバーを確認してください。',
  '«{name}» cannot make a user for tunnels only (its login is neither root nor allowed sudo without a password), so it is an exit only for profiles on this computer.':
    '«{name}» ではトンネル専用ユーザーを作成できません（ログインが root でも、パスワードなしの sudo も許可されていません）。このコンピューター上のプロファイルの出口としてのみ使えます。',
  'Its server could not remove this profile. If the server is gone for good, «anclav rm {id} --forget-here» removes it from this computer only; what it kept on the server stays there.':
    'サーバーがこのプロファイルを削除できませんでした。サーバーが完全になくなった場合は、«anclav rm {id} --forget-here» でこのコンピューターからのみ削除できます。サーバー上に保存されていたものはそのまま残ります。',
  'Profiles live on this server ({profiles}): delete them first.':
    'このサーバー上にプロファイル（{profiles}）があります。先に削除してください。',
  'This server is the default entry hop: choose another default entry first.':
    'このサーバーはデフォルトのエントリーホップです。先に別のデフォルトのエントリーホップを選んでください。',
  'Profiles use this server as their entry hop ({profiles}): choose another entry for them first.':
    'プロファイル（{profiles}）がこのサーバーをエントリーホップとして使っています。先に別のものを選んでください。',
  'The host is a name or an address: letters, digits, «.», «-» or «:».':
    'ホストにはホスト名またはアドレス（英数字・「.」・「-」・「:」）を入力してください。',
  'The user starts with a letter or «_» and has up to 32 lowercase letters, digits, «-» or «_».':
    'ユーザー名は英字または「_」で始まり、英小文字・数字・「-」・「_」で最大 32 文字です。',
  'A server name is 1–40 characters.': 'サーバー名は 1〜40 文字で入力してください。',
  'Choose a key from the list.': '一覧から鍵を選択してください。',
  'The port is a number from 1 to 65535.': 'ポートは 1〜65535 の数値で指定してください。',
  'Choose the WireGuard configuration file again.': 'WireGuard 設定ファイルをもう一度選択してください。',
  'Local disk encryption is not available on this computer.':
    'このコンピュータではローカルディスク暗号化を利用できません。',
  'The disk encryption key is missing from the secret store.':
    'シークレットストアにディスク暗号化鍵が見つかりません。',
  'The encrypted disk container could not be opened or locked.':
    '暗号化ディスクコンテナを開くかロックできませんでした。',
  'Server «{name}» does not have gocryptfs and FUSE available.':
    'サーバー「{name}」では gocryptfs と FUSE を利用できません。',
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
  '«{name}» has a newer server part ({installed}) than this app ({app}): update anclav.':
    '「{name}」のサーバーパーツ（{installed}）はこのアプリ（{app}）より新しいです：anclav を更新してください。',
  '«{name}» has the server part {installed}, this app carries {app}: update the server part in Settings → Integrations → Remote servers, then start the machine.':
    '「{name}」のサーバーパーツは {installed}、このアプリは {app} を持っています：設定 → 連携 → リモートサーバーでサーバーパーツを更新してから、マシンを起動してください。',
  '«{name}» does not support custom CPU identity (requires arm64 Linux 6.15+).':
    '「{name}」はカスタム CPU ID に対応していません（arm64 Linux 6.15 以降が必要）。',
  'Install server part': 'サーバー部品をインストール',
  'Add {user} to the kvm group, then log in again:': '{user} を kvm グループに追加してから再度ログインしてください：',
  'Machines run as the user’s services. Enable lingering for {user}:': 'マシンはユーザーサービスとして動作します。{user} の lingering を有効にしてください：',
  'Connect a remote server': 'リモートサーバーを接続',
  'No local VM runtime installed. Remote servers work without it.':
    'ローカル VM ランタイムは未インストールです。リモートサーバーはこれなしで利用できます。',
  'No VM runtime installed yet. Finish setup or connect a remote server.':
    'VM ランタイムがまだインストールされていません。セットアップを完了するかリモートサーバーを接続してください。',
  'Direct VPS': 'Direct VPS',
  'Direct VPS · 1 profile': 'Direct VPS · 1 プロファイル',
  '1 profile per VPS': '1 VPS = 1 プロファイル',
  'Server hardware': 'サーバーハードウェア',
  'Uses VPS CPU, RAM, and disk directly. MicroVM resource sizing and microVM disk encryption require KVM.':
    'VPS の CPU・RAM・ディスクを直接使用します。マイクロ VM のリソース調整とディスク暗号化には KVM が必要です。',
  'Direct VPS network': 'Direct VPS ネットワーク',
  'VPS address': 'VPS アドレス',
  'Outbound traffic uses the VPS network directly (no smoltcp fail-closed virtual NIC).':
    '外向き通信は VPS ネットワークを直接使用します（smoltcp fail-closed 仮想 NIC なし）。',
  'Vault proxy on this computer': 'このコンピューター上の Vault プロキシ',
  'API keys stay only in this computer’s memory and are passed in over an authenticated SSH reverse tunnel.':
    'API キーはこのコンピューターのメモリ内にのみ保持され、認証済み SSH リバーストンネル経由で渡されます。',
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
  'Direct VPS mode (Advanced)': 'Direct VPS モード（詳細設定）',
  'Run 1 profile directly on this server without a KVM microVM.':
    'KVM マイクロ VM を使わず、このサーバー上で 1 プロファイルを直接実行します。',
  'Direct VPS mode (1 profile per VPS): runs directly on the server with Vault proxy on this computer & Request journal, .git/hooks quarantine, Terminal, Files, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Uses the VPS network directly; microVM sizing, disk encryption & hardware Device Identity require KVM.':
    'Direct VPS モード（1 VPS = 1 プロファイル）：このコンピューター上の Vault プロキシとリクエスト履歴、.git/hooks 検疫、ターミナル、ファイル、ポート、プロセス、Vault、AI エージェント、ユーザー空間 Camoufox ブラウザを備えてサーバー上で直接動作します。VPS ネットワークを直接使用し、マイクロ VM リソース設定・ディスク暗号化・ハードウェア Device Identity には KVM が必要です。',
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
  'Could not add the app’s key on «{name}».':
    '「{name}」にアプリの鍵を追加できませんでした。',
  'The server did not accept this password.':
    'サーバーがこのパスワードを受け付けませんでした。',
  '«{name}» does not accept passwords. Add the app’s key to ~/.ssh/authorized_keys on the server yourself.':
    '「{name}」はパスワードを受け付けません。アプリの鍵をサーバーの ~/.ssh/authorized_keys にご自身で追加してください。',
  '«{name}» shows a different identity than at the first connection, so the app does not log in. If the server was reinstalled, remove it and add it again.':
    '「{name}」の身元が最初の接続時と異なるため、アプリはログインしません。サーバーを再インストールした場合は、削除してから追加し直してください。',
  'Nothing answers at the address of «{name}». Check the host and the port.':
    '「{name}」のアドレスから応答がありません。ホストとポートを確認してください。',
  'Could not reach «{name}» through its proxy or tunnel.':
    '「{name}」のプロキシまたはトンネル経由で接続できませんでした。',
  'The key was added, but «{name}» still does not accept it. Its SSH settings may read keys from another place.':
    '鍵は追加されましたが、「{name}」はまだ受け付けません。SSH の設定が別の場所から鍵を読んでいる可能性があります。',
  'Enter the password on one line.':
    'パスワードは 1 行で入力してください。',
  'Could not log in to «{name}» to add the app’s key.':
    'アプリの鍵を追加するために「{name}」にログインできませんでした。',
  'The server does not accept the app’s key yet':
    'サーバーはまだアプリの鍵を受け付けていません',
  'The server accepts keys only, and not the app’s key yet':
    'サーバーは鍵のみを受け付け、アプリの鍵はまだありません',
  'The server’s identity changed since the first connection':
    'サーバーの身元が最初の接続時から変わりました',
  'Nothing answers at this address and port':
    'このアドレスとポートから応答がありません',
  'Add the app’s key to the server':
    'アプリの鍵をサーバーに追加',
  'Password of {user} on {host}':
    '{host} の {user} のパスワード',
  'Used for this one login only, never saved.':
    'このログインにのみ使用され、保存されません。',
  'Add key':
    '鍵を追加',
  'The server accepts keys only. Add this key to ~/.ssh/authorized_keys of {user} on the server, then check it:':
    'サーバーは鍵のみを受け付けます。この鍵をサーバー上の {user} の ~/.ssh/authorized_keys に追加してから確認してください：',
  'The server accepts keys only. Add {path} to ~/.ssh/authorized_keys of {user} on the server, then check it.':
    'サーバーは鍵のみを受け付けます。{path} をサーバー上の {user} の ~/.ssh/authorized_keys に追加してから確認してください。',
  'A key kept in {store}; the app adds it to the server itself. Its public half:':
    '{store} に保管された鍵です。アプリが自分でサーバーに追加します。公開部分：',
  'Copy the fingerprint':
    'フィンガープリントをコピー',
  'Compare it with your hosting provider’s console, or run on the server:':
    'ホスティング事業者のコンソールの表示と比べるか、サーバーで次を実行してください：',
  'Copy the command':
    'コマンドをコピー',
  'The app has not reached this server yet: check it first.':
    'アプリはまだこのサーバーに接続していません。まず確認してください。',
  'Is this your server?':
    'これはあなたのサーバーですか？',
  'Confirmed: this is your server':
    '確認済み：あなたのサーバーです',
  'This is my server':
    'これは私のサーバーです',
  'The server does not accept the app’s key yet. The app can log in once and add it.':
    'サーバーはまだアプリの鍵を受け付けていません。アプリが一度ログインして追加できます。',
  'Log in once with':
    '一度だけのログイン方法',
  'My SSH key':
    '自分の SSH 鍵',
  'Logging in to {host} and adding the key…':
    '{host} にログインして鍵を追加しています…',
  'Key pair in {sshDir}':
    '{sshDir} の鍵ペア',
  'No key pairs in {sshDir}':
    '{sshDir} に鍵ペアがありません',
  'Loading…':
    '読み込み中…',
  'Only this key is offered; your SSH agent is not used.':
    'この鍵だけを使います。SSH エージェントは使いません。',
  'System, fixes, the app’s part, login keys and the server’s identity':
    'システム、対処方法、アプリの部品、ログイン鍵、サーバーの身元',
  'Copy the public key':
    '公開鍵をコピー',
  'Server’s identity':
    'サーバーの身元',
  'Its host key, pinned at the first connection: the app talks only to the server that has it.':
    '最初の接続で固定したホスト鍵です。アプリはこの鍵を持つサーバーとだけ通信します。',
  'What the server said':
    'サーバーの応答',
  'On a server with virtualization each profile runs as its own virtual machine; on any other Linux server one profile runs directly (Direct VPS mode).':
    '仮想化に対応したサーバーでは各プロファイルが専用の仮想マシンで動きます。それ以外の Linux サーバーでは 1 つのプロファイルが直接動きます（Direct VPS モード）。',
  'No servers yet. Add a Linux server you rent: with virtualization it runs several profiles, each in its own virtual machine; without it, one profile.':
    'まだサーバーがありません。借りている Linux サーバーを追加してください。仮想化があれば複数のプロファイルをそれぞれの仮想マシンで、なければ 1 つのプロファイルを動かせます。',
  'Add the key':
    '鍵を追加',
  'No hardware virtualization (KVM)':
    'ハードウェア仮想化（KVM）なし',
  'The server has no /dev/kvm, so profiles cannot run as separate virtual machines here; they run in Direct VPS mode instead. For virtual machines, choose a plan with KVM.':
    'サーバーに /dev/kvm がないため、ここではプロファイルを別々の仮想マシンとして動かせません。代わりに Direct VPS モードで動きます。仮想マシンが必要なら KVM 付きのプランを選んでください。',
  'The server has no /dev/kvm: profiles cannot run as separate virtual machines here. Choose a dedicated server or a plan with KVM.':
    'サーバーに /dev/kvm がありません。ここではプロファイルを別々の仮想マシンとして動かせません。専用サーバーか KVM 付きのプランを選んでください。',
  'Virtualization not allowed for {user}':
    '{user} は仮想化を使えません',
  'The server has KVM, but {user} may not use it. Add {user} to the kvm group, then log in again:':
    'サーバーに KVM はありますが、{user} は使えません。{user} を kvm グループに追加して、もう一度ログインしてください：',
  'Machines would stop when you log out':
    'ログアウトするとマシンが止まります',
  'Installing the app’s part turns this off (Linux calls it «lingering»). If the server refuses, run for {user}:':
    'アプリの部品をインストールすると解決します（Linux では「lingering」と呼びます）。サーバーが拒否した場合は {user} に対して実行してください：',
  'Add it once with the server’s password or your SSH key.':
    'サーバーのパスワードか自分の SSH 鍵で一度追加してください。',
  'Add it once with your SSH key.':
    '自分の SSH 鍵で一度追加してください。',
  'If the server was reinstalled, remove it and add it again.':
    'サーバーを再インストールした場合は、削除してから追加し直してください。',
  'Each profile runs here as its own virtual machine.':
    'ここでは各プロファイルが専用の仮想マシンで動きます。',
  'This server has no virtualization, so a profile runs directly on it (Direct VPS mode): one profile per server.':
    'このサーバーには仮想化がないため、プロファイルはサーバー上で直接動きます（Direct VPS モード）：サーバーごとに 1 プロファイル。',
  'Profiles cannot run on this server':
    'このサーバーではプロファイルを動かせません',
  'What to change is under «More».':
    '変更点は「詳細」にあります。',
  'Install the app’s part on the server to run profiles here':
    'ここでプロファイルを動かすには、サーバーにアプリの部品をインストールしてください',
  'Almost ready':
    'もうすぐ準備完了',
  'Ready in Direct VPS mode':
    '準備完了（Direct VPS モード）',
  'Profiles cannot run here':
    'ここではプロファイルを動かせません',
  'Part not installed':
    '部品が未インストール',
  'Ready · Direct VPS':
    '準備完了 · Direct VPS',
  'Confirm that this is your server first: nothing was sent to it.':
    'まずあなたのサーバーであることを確認してください。サーバーには何も送っていません。',
  '«{name}» did not accept this key.':
    '「{name}」はこの鍵を受け付けませんでした。',

  // Remote server updates and profile badges.
  'This server has a newer server part ({installed}) than this app ({app}): update anclav.': 'このサーバーのサーバーパーツ（{installed}）はこのアプリ（{app}）より新しいです：anclav を更新してください。',
  'This server has the server part {installed}, this app carries {app}: update the server part in Settings → Integrations → Remote servers, then start the machine.': 'このサーバーのサーバーパーツは {installed}、このアプリは {app} を持っています：設定 → 連携 → リモートサーバーでサーバーパーツを更新してから、マシンを起動してください。',
  'Remote server': 'リモートサーバー',
  'Remote profile': 'リモートプロファイル',
  'Disk space used on the server hosting this profile': 'このプロファイルをホストするサーバー上の使用ディスク容量',
  'Direct VPS · check server to read disk': 'Direct VPS · ディスクを読み取るにはサーバーを確認',
  'Update server': 'サーバーを更新',
  'Open servers': 'サーバーを開く',
  'Updating…': '更新中…',
  'Check every server for a newer server part': 'すべてのサーバーで新しいサーバーコンポーネントを確認',
  'Server part {v} is available.': 'サーバーコンポーネント {v} が利用可能です。',
  'Server part updated.': 'サーバーコンポーネントを更新しました。',
  'Server part updated. Restarting machine…': 'サーバーコンポーネントを更新しました。マシンを再起動しています…',
  'Update server part and restart machine?': 'サーバーコンポーネントを更新してマシンを再起動しますか？',
  'Update & restart': '更新して再起動',
  'This updates the server part to {version} and restarts {name} automatically right after.': 'サーバーコンポーネントを {version} に更新し、直後に {name} を自動的に再起動します。',
  'The running terminal and active task will stop.': '実行中のターミナルとアクティブなタスクは停止します。',
  'The running terminal will stop.': '実行中のターミナルは停止します。',
  'The active task will stop.': 'アクティブなタスクは停止します。',
  'Server part update available ({version})': 'サーバーコンポーネントのアップデートあり（{version}）',
  'Installed: {installed}. Update before restarting this machine.': 'インストール済み：{installed}。このマシンを再起動する前に更新してください。',
  'Update the server part to match this version of anclav.': 'このバージョンの anclav に合わせてサーバーコンポーネントを更新してください。',
  'Could not reach any server to check for updates.': 'どのサーバーにも接続できず、アップデートを確認できませんでした。',
  'Checked reachable servers: all up to date ({n} unreachable).': '接続可能なサーバーを確認しました：すべて最新です（{n} 台に接続不可）。',
  'All servers are up to date.': 'すべてのサーバーが最新です。',
  '{n} server update available.|{n} server updates available.': '{n} 件のサーバーアップデートがあります。',
  'Server pages': 'サーバーのページ',
}
