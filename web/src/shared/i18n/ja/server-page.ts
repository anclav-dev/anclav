/* Japanese for a server's page and its new profile (part of `../ja.ts`):
   connection ways, swap, the server part's version, Direct VPS users. */
export const jaServerPage: Record<string, string> = {
  'A proxy URL or host:port:user:pass; it is saved to your proxy list.':
    'プロキシの URL または host:port:user:pass。プロキシ一覧に保存されます。',
  'A server can go through another of your servers that is reached without a further server, and not through itself.':
    'サーバーは、別のサーバーを経由せずに接続できる自分の別のサーバーを経由できます。自分自身は経由できません。',
  'A server is reached directly, through Tor, a proxy, a WireGuard tunnel, or another of your servers.':
    'サーバーへは直接、Tor、プロキシ、WireGuard トンネル、または別のサーバー経由で接続します。',
  'Add new…':
    '新規追加…',
  'Check for update':
    '更新を確認',
  'Choose a proxy':
    'プロキシを選択',
  'Choose a server':
    'サーバーを選択',
  'Could not turn swap off on «{name}».':
    '「{name}」で swap をオフにできませんでした。',
  'No other servers yet':
    'ほかのサーバーはまだありません',
  'Other servers are reached through this one ({servers}): change how they connect first.':
    'ほかのサーバーがこのサーバーを経由しています（{servers}）。先にそれらの接続方法を変更してください。',
  'The app connects to your other server first and goes on from there: this server sees that server’s address.':
    'アプリはまず別のサーバーに接続し、そこからこのサーバーへ進みます。このサーバーにはそのサーバーのアドレスが見えます。',
  'The app’s own Tor client: the server sees a Tor exit’s address. The first connection can take a minute.':
    'アプリ内蔵の Tor クライアント。サーバーには Tor の出口のアドレスが見えます。最初の接続には 1 分ほどかかることがあります。',
  'The server sees the proxy’s address, not this computer’s. Proxies come from your proxy list.':
    'サーバーにはこのコンピューターではなくプロキシのアドレスが見えます。プロキシはプロキシ一覧から選びます。',
  'The server’s identity changed: compare it again.':
    'サーバーの識別情報が変わりました。もう一度照合してください。',
  'This key has a passphrase, so the app cannot use it for this login. Pick another key or use the password.':
    'この鍵にはパスフレーズがあるため、アプリはこのログインに使えません。別の鍵を選ぶか、パスワードを使ってください。',
  'This profile runs directly on the server, without its own virtual machine: one profile per server.':
    'このプロファイルは専用の仮想マシンなしでサーバー上で直接動きます。1 台のサーバーに 1 プロファイルです。',
  'Through Tor':
    'Tor 経由',
  'Through a proxy':
    'プロキシ経由',
  'Through another server (SSH)':
    '別のサーバー経由（SSH）',
  'Through server':
    '経由するサーバー',
  'Turn swap off':
    'swap をオフにする',
  'Turn swap off on «{name}»?':
    '「{name}」の swap をオフにしますか？',
  'Update to {v}':
    '{v} に更新',
  'Version {v} is installed: it is the latest.':
    'バージョン {v} がインストールされています。最新です。',
  'Version {v} is installed; {next} is available.':
    'バージョン {v} がインストールされています。{next} が利用できます。',
  'has a passphrase: not usable here':
    'パスフレーズ付き：ここでは使えません',
  'the other server':
    'もう一方のサーバー',
  'typed in':
    '手入力',
  '«{name}» logs in as root, so this profile will run as root on the server. A separate user is safer.':
    '「{name}」は root でログインするため、このプロファイルはサーバー上で root として動きます。別ユーザーのほうが安全です。',
  '«{name}» logs in as {user}, but a Direct VPS profile runs under a separate user. Create that user on the server, or pick another server.':
    '「{name}」は {user} でログインしますが、Direct VPS のプロファイルは別ユーザーで動きます。サーバーにそのユーザーを作成するか、別のサーバーを選んでください。',
  '«{name}» logs in without administrator rights, so the app cannot change this. Run the command under «More» on the server yourself.':
    '「{name}」は管理者権限なしでログインするため、アプリはこれを変更できません。「詳細」にあるコマンドをサーバーでご自身で実行してください。',
  '«{name}» logs in without administrator rights, so the app cannot turn swap off. Run this on the server:':
    '「{name}」は管理者権限なしでログインするため、アプリは swap をオフにできません。サーバーで次を実行してください：',
  '«{name}» logs in without administrator rights, so the app cannot finish wiping the swap files. Run this on the server:':
    '「{name}」は管理者権限なしでログインするため、アプリはスワップファイルの消去を完了できません。サーバーで次を実行してください：',
  'First through a proxy of your list, then to the exit':
    'まず一覧のプロキシを通り、その後出口へ',
  'On «{name}», {inSwap} MB is in swap and only {free} MB of memory is free: turning swap off now could stop programs there. Stop something on the server first, then try again.':
    '「{name}」では swap に {inSwap} MB あり、空きメモリは {free} MB しかありません。今 swap をオフにするとプログラムが止まるおそれがあります。サーバーで何かを止めてから、もう一度お試しください。',
  'Swap is off':
    'swap をオフにしました',
  'The app checks that what is in swap fits in memory, turns swap off now and keeps it off after restarts: the swap lines in /etc/fstab are commented out (a dated copy is kept), and swap files are wiped and removed. What a swap partition held stays on the disk; the app shows how to wipe it.':
    'アプリは swap の中身がメモリに収まることを確認してから、swap を今すぐオフにし、再起動後もオフのままにします。/etc/fstab の swap 行はコメントアウトされ（日付付きのコピーを保存）、swap ファイルは消去して削除されます。swap パーティションの中身はディスクに残ります。消去の方法はアプリが表示します。',
  'What was in swap is still on these partitions of the server’s disk. To wipe one (everything on it is erased), run on the server:':
    'swap の中身はまだサーバーのディスクのこれらのパーティションに残っています。消去するには（中身はすべて消えます）、サーバーで次を実行してください：',
  'Not set: reaches nothing':
    '未設定：どこにも届きません',
  'No way to reach this server is set, so the app reaches nothing there: pick one.':
    'このサーバーへの接続方法が設定されていないため、アプリは接続しません。方法を選んでください。',
  '«{name}» is one of your servers and is reached only through its route: its key is not read from here.':
    '«{name}» はあなたのサーバーで、そのルートを通してのみ接続されます。鍵はここからは読みません。',
  'Use «{name}»': '«{name}» を使う',
  'Only a Direct VPS profile runs as root; this profile runs in a machine of its own, so its user cannot be root.':
    'root で動くのは Direct VPS のプロファイルだけです。このプロファイルは専用のマシンで動くため、ユーザーを root にはできません。',
  'Swap files not wiped yet':
    'スワップファイルの消去が未完了',
  'Turning swap off stopped before its files were wiped: what was in memory is still on the server’s disk.':
    'スワップの停止がファイルの消去前に止まりました。メモリにあった内容がまだサーバーのディスクに残っています。',
  'Finish wiping':
    '消去を完了',

  // Remote connection progress stages.
  'Connecting over SSH…': 'SSH で接続中…',
  'Connecting over SSH': 'SSH で接続',
  'Checking server part…': 'サーバーコンポーネントを確認中…',
  'Loading profile state…': 'プロファイル状態を読み込み中…',
  'Loading profile state': 'プロファイル状態の読み込み',
  'Starting environment…': '環境を起動中…',
  'Forwarding local channels…': 'ローカルチャネルを転送中…',
  'Connecting to remote server…': 'リモートサーバーに接続中…',
}
