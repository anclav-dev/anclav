/* Japanese for the core's failures (`shared/core-errors.ts`; part of `../ja.ts`). */
export const jaErrors: Record<string, string> = {
  'Something went wrong.': '問題が発生しました。',
  'Something went wrong inside the app.': 'アプリ内部で問題が発生しました。',
  'This profile is not there any more.': 'このプロファイルはもう存在しません。',
  'A profile named «{name}» exists already.': '「{name}」という名前のプロファイルはすでに存在します。',
  'Give the profile a name.': 'プロファイル名を入力してください。',
  'A profile name is at most {max} characters.': 'プロファイル名は最大 {max} 文字です。',
  'A profile name cannot hold line breaks or other control characters.':
    'プロファイル名に改行やその他の制御文字は使用できません。',
  'Up to 63 lowercase letters, digits and «-», not first or last.':
    '英小文字・数字・「-」で最大 63 文字（先頭と末尾に「-」は不可）。',
  'Up to 32 lowercase letters, digits, «-» and «_», starting with a letter.':
    '英字で始まり、英小文字・数字・「-」・「_」で最大 32 文字。',
  '«{name}» is a system account: choose another name.': '「{name}」はシステムアカウントのため、別の名前を選んでください。',
  'Not a time zone, such as Europe/Berlin or UTC.': 'タイムゾーンの形式ではありません（例：Europe/Berlin、UTC）。',
  'Not a language setting, such as en_US.UTF-8.': '言語設定の形式ではありません（例：en_US.UTF-8）。',
  'Cores must be between 1 and {max}.': 'コア数は 1〜{max} の範囲で指定してください。',
  'Memory must be between {min} and {max}.': 'メモリは {min}〜{max} の範囲で指定してください。',
  'The disk must be between {min} and {max}.': 'ディスクは {min}〜{max} の範囲で指定してください。',
  'The disk is {have} and cannot shrink to {want}: what was written to it stays.':
    'ディスクは現在 {have} のため {want} に縮小できません。書き込まれた領域は維持されます。',
  'This CPU model is not in the list.': 'この CPU モデルは一覧にありません。',
  'Implementer 0x61 is Apple: the machine would show who made this computer.':
    '実装者 0x61 は Apple です。このコンピュータの製造元がマシンから見えてしまいます。',
  'The machine is running: stop it first.': 'マシンは稼働中です。先に停止してください。',
  'The machine is stopped: start it first.': 'マシンは停止中です。先に起動してください。',
  'The machine did not answer in time.': 'マシンが時間内に応答しませんでした。',
  'The machine is already starting or stopping.': 'マシンはすでに起動中または停止中です。',
  'The machine takes this change only when it starts again. Nothing was changed.': 'この変更はマシンを次に起動したときにのみ反映されます。何も変更されていません。',
  'The machine was started by an older version of anclav: it can do this once it starts again (on a server, once its server part is updated in Settings → Integrations → Remote servers).':
    'このマシンは古いバージョンの anclav で起動されました。次に起動したときにこの操作ができます（サーバーでは、設定 → 連携 → リモートサーバー でサーバー部分を更新した後）。',
  'This machine was started by an older version of anclav. Restart it to open the browser.':
    'このマシンは古いバージョンの anclav で起動されました。ブラウザを開くには再起動してください。',
  'The browser is not installed in this profile: install it in its Browser tab.':
    'このプロファイルにブラウザがインストールされていません。「ブラウザ」タブからインストールしてください。',
  'The machine started without the browser: restart it to use the browser.':
    'マシンはブラウザなしで起動しています。ブラウザを使うには再起動してください。',
  'The part of anclav that runs machines is missing ({path}). Install anclav again.':
    'マシンを実行する anclav のコンポーネントが見つかりません（{path}）。anclav を再インストールしてください。',
  'A part of anclav that ssh needs is missing ({path}). Install anclav again.':
    'SSH に必要な anclav のコンポーネントが見つかりません（{path}）。anclav を再インストールしてください。',
  'The machine did not start.': 'マシンを起動できませんでした。',
  'The last sync of {projects} did not finish: its newest changes are only on the machine’s disk. Start and stop the machine to sync them.':
    '{projects} の前回の同期が完了していません。最新の変更はマシンのディスクにのみあります。マシンを起動して停止すると同期されます。',
  'anclav cannot tell whether this profile’s last project sync finished: its disk is encrypted and locked. Start the machine and stop it to sync, then delete it. To delete it anyway, run «anclav rm {id} --force» in a terminal: changes not yet synced to this computer are lost.':
    'このプロファイルのディスクは暗号化されてロックされているため、前回のプロジェクト同期が完了したか anclav には分かりません。マシンを起動して停止し同期してから削除してください。それでも削除するには、ターミナルで「anclav rm {id} --force」を実行してください。このコンピューターにまだ同期されていない変更は失われます。',
  'This data was changed by a newer anclav (data format {format}; this one knows up to {own}), so nothing was changed. Update anclav. To go back to this version on purpose, run «anclav doctor --downgrade-data» in a terminal: what only the newer version knows is then lost.':
    'このデータは新しい anclav によって変更されました（データ形式 {format}、このバージョンは {own} まで対応）。そのため何も変更していません。anclav を更新してください。意図的にこのバージョンへ戻す場合は、ターミナルで「anclav doctor --downgrade-data」を実行してください。新しいバージョンだけが知る内容は失われます。',
  'anclav cannot read its settings file ({file}), so machines are not started and their routes are not checked. Fix the file (a copy is kept beside it), or update anclav if a newer version wrote it. Removing it instead turns the global entry hop and every other setting back to the defaults.':
    'anclav が設定ファイル（{file}）を読み込めないため、マシンを起動せず、経路も確認しません。ファイルを修正するか（隣にコピーを保存済み）、新しいバージョンが書き込んだ場合は anclav を更新してください。ファイルを削除すると、グローバルの入口ホップとその他すべての設定が既定値に戻ります。',
  'Another anclav is moving your secrets or changing how they are kept. Try again when it finishes.':
    '別の anclav プロセスがシークレットを移動しているか、保存方法を変更しています。完了してからもう一度お試しください。',
  'Some profile folders cannot be read ({folders}), so nothing was removed.':
    '一部のプロファイルフォルダを読み取れないため（{folders}）、何も削除されませんでした。',
  'There is no project «{name}» any more.': 'プロジェクト「{name}」はもう存在しません。',
  'A project name is 1–64 letters, digits, «.», «_» or «-», not starting with «.».':
    'プロジェクト名は英数字・「.」・「_」・「-」の 1〜64 文字（先頭に「.」は不可）。',
  'The project’s folder must be a full path.': 'プロジェクトフォルダはフルパスで指定してください。',
  '«{path}» is not there any more.': '「{path}」はもう存在しません。',
  '«{path}» is not a folder.': '「{path}」はフォルダではありません。',
  'A name to skip is a name, *.ext or prefix*, without «/».': '除外する名前はファイル名、*.ext、prefix* 形式で指定します（「/」は不可）。',
  'The profile has a project named «{name}» already.': 'このプロファイルにはすでにプロジェクト「{name}」があります。',
  '{folder} is inside the folder of project «{project}», or holds it.':
    '{folder} はプロジェクト「{project}」のフォルダ内にあるか、それを含んでいます。',
  '{folder} holds your whole home folder: choose a folder inside it.':
    '{folder} にはホームフォルダ全体が含まれています。その中のフォルダを選択してください。',
  'A project cannot be inside anclav’s own data or hold it.':
    'プロジェクトを anclav 自身のデータ内に置くことや、それを含めることはできません。',
  '{folder} holds keys or the system’s data: choose another folder.':
    '{folder} には鍵やシステムデータが含まれています。別のフォルダを選択してください。',
  'Choose the folder again.': 'フォルダをもう一度選択してください。',
  '«{path}» is not a file of the project.': '「{path}」はプロジェクトのファイルではありません。',
  'Finder could not show it.': 'Finder で表示できませんでした。',
  'File Explorer could not show it.': 'エクスプローラーで表示できませんでした。',
  'The file manager could not show it.': 'ファイルマネージャーで表示できませんでした。',
  'No «*.» needed: {host} blocks every name under it already.': '「*.」は不要です。{host} は配下のすべてのホスト名をすでにブロックします。',
  'Type a host name of two parts or more, such as telemetry.example.com.':
    '2 つ以上のパートからなるホスト名を入力してください（例：telemetry.example.com）。',
  '{host} is too broad to block: it is a public suffix or holds a coding tool’s own service. Name the telemetry host itself.':
    '{host} は範囲が広すぎるためブロックできません（パブリックサフィックスまたはコーディングツールの本体サービスです）。テレメトリ用ホスト自体を指定してください。',
  'An environment variable is NAME=value in plain characters.':
    '環境変数は半角文字の NAME=value 形式で指定してください。',
  '{host} is blocked by the {preset} preset: turn the preset off to allow it.':
    '{host} は {preset} プリセットでブロックされています。許可するにはプリセットをオフにしてください。',
  '{host} is not on the block list.': '{host} はブロック一覧にありません。',
  'Type the proxy’s address as host:port.': 'プロキシアドレスは host:port 形式で入力してください。',
  'The proxy’s host must be a host name or an IP address.': 'プロキシのホストにはホスト名または IP アドレスを指定してください。',
  'The proxy’s port must be between 1 and 65535.': 'プロキシのポートは 1〜65535 の範囲で指定してください。',
  'The user and password must be 1–255 characters without control characters.':
    'ユーザー名とパスワードは制御文字を除く 1〜255 文字で指定してください。',
  'Type the password for this user.': 'このユーザーのパスワードを入力してください。',
  'Paste a proxy line: there is nothing to read.': 'プロキシ行を貼り付けてください。読み取る内容がありません。',
  'Paste one line: the text has several.': '複数行含まれています。1 行だけ貼り付けてください。',
  'The proxy type must be http://, socks5://, socks5h:// or socks://.':
    'プロキシ種別は http://、socks5://、socks5h://、socks:// のいずれかにしてください。',
  'https:// proxies are not supported: use http:// or socks5://.':
    'https:// プロキシには対応していません。http:// または socks5:// を使用してください。',
  'The line has no port: add it as host:port.': 'ポートが含まれていません。host:port 形式で追加してください。',
  'A % in the user or password needs two hex digits after it; a % itself is %25.':
    'ユーザー名やパスワード内の % の後ろには 16 進数 2 桁が必要です。% 自体は %25 と記述します。',
  'The line is not like host:port, user:pass@host:port or host:port:user:pass.':
    'host:port、user:pass@host:port、または host:port:user:pass の形式ではありません。',
  'The password was given twice.': 'パスワードが二重に指定されています。',
  'The exit’s password or keys are missing from the secret store: set the exit again.':
    '出口のパスワードまたは鍵がシークレットストアに見つかりません。出口を再設定してください。',
  'This WireGuard file cannot be used: {problem}': 'この WireGuard ファイルは使用できません：{problem}',
  'This screen size is not one the browser offers.': 'この画面サイズはブラウザの選択肢にありません。',
  'A page to open must be an http or https address.': '開くページは http または https のアドレスである必要があります。',
  'The browser’s screen is closed.': 'ブラウザの画面が閉じています。',
  'An API key is 8–512 letters, digits and «_ - . : /», on one line.':
    'API キーは 1 行の英数字および「_ - . : /」で 8〜512 文字です。',
  '{harness} reads no API key: it can only sign in.': '{harness} は API キーを読み取れません。サインインのみ対応しています。',
  '{harness} is not installed in this profile.': '{harness} はこのプロファイルにインストールされていません。',
  'The terminal has ended.': 'ターミナルが終了しました。',
  'Terminal did not open.': 'ターミナルを開けませんでした。',
  'The clipboard could not be read.': 'クリップボードを読み取れませんでした。',
  'Keep the log at least a day.': 'ログの保存期間は最低 1 日にしてください。',
  'The machine has no way out to the network.': 'マシンにネットワークへの出口がありません。',
  'The machine could not be set up.': 'マシンをセットアップできませんでした。',
  'The machine’s network stopped: nothing it sends gets out. Restart the machine.':
    'マシンのネットワークが停止したため外部へ送信できません。マシンを再起動してください。',
  'The part of anclav that runs the machine stopped unexpectedly. Restart the machine.':
    'マシンを実行している anclav のコンポーネントが予期せず停止しました。マシンを再起動してください。',
  'The system in the machine did not answer as it started. Restart the machine.':
    'マシン内のシステムが起動時に応答しませんでした。マシンを再起動してください。',
  'The system in the machine could not start what anclav needs. Restart the machine.':
    'マシン内のシステムが anclav に必要なサービスを起動できませんでした。マシンを再起動してください。',
  'The machine stopped as it started.': 'マシンが起動途中で停止しました。',
  'anclav could not read how this machine stands.': 'anclav がこのマシンの状態を読み取れませんでした。',
  'The project is larger than its limit of {limit} GB.': 'プロジェクトが上限の {limit} GB を超えています。',
  'This computer’s disk is nearly full: the sync waits for space.':
    'このコンピュータのディスク空き容量が不足しているため、同期が待機しています。',
  '«{path}» changed differently on both sides: settle it with git on one side.':
    '「{path}」が両側で異なる変更をされました。片側で git を使って解決してください。',
  'The sync cannot reach the machine; it tries again.': '同期処理がマシンへ到達できません。再試行しています。',
  'The sync with the machine broke off; it tries again.': 'マシンとの同期が途切れました。再試行しています。',
  'The sync stopped working. Restart the machine.': '同期が停止しました。マシンを再起動してください。',
  'The project folder on this computer is missing or empty: nothing is synced, and nothing in the machine is deleted, until it is back.':
    'このコンピュータのプロジェクトフォルダが見つからないか空です。戻るまで何も同期されず、マシン内のものも削除されません。',
  'Another folder, without most of the project’s files, is where the project folder was on this computer: nothing is synced, and nothing in the machine is deleted, until the project folder is back.':
    'このコンピュータのプロジェクトフォルダがあった場所に、プロジェクトのファイルの大半がない別のフォルダがあります。プロジェクトフォルダが戻るまで何も同期されず、マシン内のものも削除されません。',
  '«{path}» from this computer is not in the machine yet, so the git objects it replaces are kept there until it is.':
    'このコンピュータの «{path}» はまだマシンにないため、それが置き換える git オブジェクトは届くまでマシンに残ります。',
  '«{path}» from the machine is not on this computer yet, so the git objects it replaces are kept here until it is.':
    'マシンの «{path}» はまだこのコンピュータにないため、それが置き換える git オブジェクトは届くまでこのコンピュータに残ります。',
  '{n} file deleted on this computer is not deleted in the machine yet: so much at once may be a folder not fully there. If it stays deleted for 10 minutes, the machine follows.|{n} files deleted on this computer are not deleted in the machine yet: so many at once may be a folder not fully there. If they stay deleted for 10 minutes, the machine follows.':
    'このコンピュータで削除された {n} 個のファイルは、まだマシン内では削除されていません。一度にこれほど多いのは、フォルダが完全に見えていないためかもしれません。10 分間削除されたままなら、マシンでも削除されます。',
  '{n} file the machine deleted is not deleted on this computer yet: so much at once may be a project being cloned again. If it stays deleted for 10 minutes, this computer follows, keeping a copy in the project’s recovery folder.|{n} files the machine deleted are not deleted on this computer yet: so many at once may be a project being cloned again. If they stay deleted for 10 minutes, this computer follows, keeping copies in the project’s recovery folder.':
    'マシンが削除した {n} 個のファイルは、まだこのコンピュータでは削除されていません。一度にこれほど多いのは、プロジェクトをクローンし直しているためかもしれません。10 分間削除されたままなら、このコンピュータでも削除され、控えはプロジェクトの復元フォルダに残ります。',
  '«{path}» could not be synced: the machine’s disk is full. It is tried again later.':
    '«{path}» を同期できませんでした：マシンのディスクがいっぱいです。後で再試行します。',
  '«{path}» could not be synced: this computer’s disk is full. It is tried again later.':
    '«{path}» を同期できませんでした：このコンピュータのディスクがいっぱいです。後で再試行します。',
  '«{path}» could not be synced: its name is too long for the machine. Rename it on this computer.':
    '«{path}» を同期できませんでした：名前がマシンには長すぎます。このコンピュータで名前を変更してください。',
  '«{path}» could not be synced: its name is too long for this computer. Rename it in the machine.':
    '«{path}» を同期できませんでした：名前がこのコンピュータには長すぎます。マシン内で名前を変更してください。',
  '«{path}» could not be synced: the machine may not write there.':
    '«{path}» を同期できませんでした：マシンはその場所に書き込めません。',
  '«{path}» could not be synced: this computer does not allow writing there.':
    '«{path}» を同期できませんでした：このコンピュータはその場所への書き込みを許可していません。',
  '«{path}» was not deleted or replaced on this computer: the copies kept of what the machine changed in the last day are full. Look at them in the project’s recovery folder.':
    '«{path}» はこのコンピュータで削除・置換されませんでした：マシンが直近 1 日に変更したものの控えがいっぱいです。プロジェクトの復元フォルダで確認してください。',
  '«{path}» was not deleted or replaced on this computer: it is larger than the copies kept of what the machine changes may be, so it could not be kept. If that is what you meant, delete or replace it on this computer yourself.':
    '«{path}» はこのコンピュータで削除・置換されませんでした：マシンの変更の控えに使える容量より大きいため、控えを残せません。意図したことであれば、このコンピュータでご自身で削除または置換してください。',
  '«{path}» could not be synced; it is tried again later.':
    '«{path}» を同期できませんでした。後で再試行します。',
  'Your account on this computer could not be read, so nothing is synced.':
    'このコンピュータ上のアカウント情報を読み取れないため、同期は行われません。',
  'A name is 1–32 lower-case letters, digits and «-», starting with a letter.':
    '名前は英小文字で始まり、英小文字・数字・「-」で 1〜32 文字です。',
  'The address must be https, without a login, query or fragment.': 'アドレスはログイン情報・クエリ・フラグメントのない https である必要があります。',
  'This address is on this computer or its network: choose that place.':
    'このアドレスはこのコンピュータまたはローカルネットワーク上にあります。該当する場所を選択してください。',
  'Plain http only to a server on this computer or in its network, with its port.':
    '通常の http は、このコンピュータまたはローカルネットワーク上のサーバー（ポート指定あり）にのみ使用できます。',
  'The address is not where the chosen place says.': 'アドレスが選択した場所と一致しません。',
  'A model id is letters, digits and «. _ : / @ + -».': 'モデル ID には英数字と「. _ : / @ + -」が使用できます。',
  'Too many models for one endpoint.': '1 つのエンドポイントに対するモデル数が多すぎます。',
  'Too many endpoints in this profile.': 'このプロファイルのエンドポイント数が多すぎます。',
  'The profile already has an endpoint with this name.': 'このプロファイルには同じ名前のエンドポイントがすでにあります。',
  'Another server of this computer or its network uses this port.': 'このコンピュータまたはネットワーク上の別のサーバーがこのポートを使用しています。',
  'Claude Code speaks only the Anthropic API.': 'Claude Code は Anthropic API にのみ対応しています。',
  'A header name uses letters, digits and «-»; its value must be plain ASCII.': 'ヘッダー名は英数字と「-」のみ、値は通常の ASCII にしてください。',
  'Too many custom headers for one endpoint.': '1 つのエンドポイントに対するカスタムヘッダーが多すぎます。',
  'The endpoint answered with something that is not a model list.': 'エンドポイントからの応答がモデル一覧の形式ではありません。',
  'No such endpoint.': 'そのようなエンドポイントはありません。',
  'Claude Code uses this endpoint: switch it to Anthropic first.':
    'Claude Code がこのエンドポイントを使用しています。先に Anthropic へ切り替えてください。',
  'A name is capital letters, digits and «_», starting with a letter.':
    '名前は英字で始まり、英大文字・数字・「_」で構成してください。',
  'This variable belongs to the system: choose another name.': 'この変数はシステム用です。別の名前を選んでください。',
  'This variable is set by a provider’s or an endpoint’s key.': 'この変数はプロバイダーまたはエンドポイントのキーによって設定されます。',
  'A value is visible characters on one line, without spaces.': '値は空白を含まない 1 行の表示可能文字にしてください。',
  'This folder is not there any more.': 'このフォルダはもう存在しません。',
  'A folder named «{name}» exists already.': '「{name}」という名前のフォルダはすでに存在します。',
  'Give the folder a name.': 'フォルダ名を入力してください。',
  'A folder name is at most {max} characters.': 'フォルダ名は最大 {max} 文字です。',
  'A folder name cannot hold line breaks or other control characters.':
    'フォルダ名に改行やその他の制御文字は使用できません。',
  'Choose one of the folder colours.': 'フォルダの色を選択してください。',
  'You can keep at most {max} folders.': '作成できるフォルダは最大 {max} 個です。',
  'This template is not there any more.': 'このテンプレートはもう存在しません。',
  'A template named «{name}» exists already.': '「{name}」という名前のテンプレートはすでに存在します。',
  'Give the template a name.': 'テンプレート名を入力してください。',
  'A template name is at most {max} characters.': 'テンプレート名は最大 {max} 文字です。',
  'A template name cannot hold line breaks or other control characters.':
    'テンプレート名に改行やその他の制御文字は使用できません。',
  'You can keep at most {max} templates.': '保存できるテンプレートは最大 {max} 個です。',
  'The pinned IP must be a valid IPv4 or IPv6 address.': '固定 IP には有効な IPv4 または IPv6 アドレスを指定してください。',
  'The pinned country must be a two-letter country code.': '固定する国には 2 文字の国コードを指定してください。',
  'The computer bridge trust digest must be 64 lowercase hexadecimal characters.': '本機ブリッジの信頼ダイジェストは 64 文字の小文字 16 進数である必要があります。',
  'Build scripts changed since the last scan. Review the updated scripts and approve again.': '前回のスキャン以降にビルドスクリプトが変更されました。更新されたスクリプトを確認して再度承認してください。',
  '«{tool}» is not a program name.': '「{tool}」はプログラム名ではありません。',
  'The target address must be an http or https address.': '対象アドレスは http または https で始まる必要があります。',
  'Too many cookies in the session transfer.': 'セッション転送に含まれる Cookie が多すぎます。',
  'The session transfer payload is too large.': 'セッション転送のデータサイズが大きすぎます。',
  'The session transfer contains an invalid cookie.': 'セッション転送に無効な Cookie が含まれています。',
  'The profile’s browser did not close in time for cookie import.': 'Cookie をインポートする時間内にプロファイルのブラウザが終了しませんでした。',
  'A Chrome extension ID must be 32 lowercase letters from a to p.': 'Chrome 拡張機能 ID は a〜p の小文字 32 文字である必要があります。',
  'A Firefox add-on ID must be name@domain or a UUID in curly braces.': 'Firefox アドオン ID は name@domain または波括弧で囲んだ UUID である必要があります。',
  'A WireGuard exit cannot be chained over a TCP entry hop.': 'WireGuard 出口は TCP エントリホップ経由で連結できません。',
  'A WireGuard exit cannot be chained over a WireGuard entry hop.': 'WireGuard 出口は WireGuard エントリホップ経由で連結できません。',
  'An SSH server entry hop is not available for remote profiles.': 'リモートプロファイルでは SSH サーバーのエントリホップは利用できません。',
  'A server identifier must be 16 lowercase hexadecimal characters.':
    'サーバー識別子は 16 文字の小文字 16 進数である必要があります。',
  'The SSH public key must be a single line starting with ssh-ed25519.':
    'SSH 公開鍵は ssh-ed25519 で始まる 1 行である必要があります。',
  'Could not prepare «{name}» for the server part.':
    '「{name}」でサーバーコンポーネントのインストール準備ができませんでした。',
  'Could not upload the server part to «{name}».':
    '「{name}」にサーバーコンポーネントをアップロードできませんでした。',
  'Could not unpack the server part on «{name}».':
    '「{name}」でサーバーコンポーネントを展開できませんでした。',
  'Could not install the server part on «{name}».':
    '「{name}」にサーバーコンポーネントをインストールできませんでした。',
  'Could not remove the server part from «{name}».':
    '「{name}」からサーバーコンポーネントを削除できませんでした。',
  'Could not create the anclav user on «{name}».':
    '「{name}」に anclav ユーザーを作成できませんでした。',
  'The project contains a symlink pointing outside the project folder. Remove or replace it, then try again.':
    'プロジェクトにプロジェクトフォルダ外を指すシンボリックリンクが含まれています。削除または置き換えてから再試行してください。',
  'The project contains a hard-linked file, which cannot be approved for the computer bridge. Replace it with a regular copy, then try again.':
    'プロジェクトにハードリンクされたファイルが含まれているため、本機ブリッジに承認できません。通常のコピーに置き換えてから再試行してください。',
  'The project contains a special file such as a socket or device node. Remove it from the project folder, then try again.':
    'プロジェクトにソケットやデバイスノードなどの特殊ファイルが含まれています。プロジェクトフォルダから削除して再試行してください。',
  'The project folder path is not valid for the computer bridge. Re-add the project folder and try again.':
    'プロジェクトフォルダのパスは本機ブリッジに使用できません。プロジェクトフォルダを追加し直して再試行してください。',
  'The project’s build scripts could not be read. Check that the project folder exists and is accessible, then try again.':
    'プロジェクトのビルドスクリプトを読み取れませんでした。プロジェクトフォルダが存在しアクセス可能か確認して再試行してください。',
  'This external app is not supported.': 'この外部アプリには対応していません。',
  '{name} is not installed on this computer.': '{name} はこのコンピュータにインストールされていません。',
  'The folder path inside the machine is not valid.': 'マシン内のフォルダパスが無効です。',
  'Move anclav.app to Applications before connecting external apps over SSH.':
    '外部アプリを SSH で接続する前に、anclav.app をアプリケーションフォルダへ移動してください。',
  'Move the anclav AppImage to a folder of your own before connecting other apps.':
    '他のアプリを接続する前に、anclav の AppImage を自分専用のフォルダに移動してください。',
  'Start anclav from its AppImage file before connecting other apps.':
    '他のアプリを接続する前に、AppImage ファイルから anclav を起動してください。',
  'anclav could not write its launcher in its data folder. Make sure the folder can be written, then restart anclav.':
    'anclav はデータフォルダにランチャーを書き込めませんでした。フォルダに書き込めることを確認してから anclav を再起動してください。',
  'Could not open {name}.': '{name} を開けませんでした。',
  'Could not open the external app.': '外部アプリを開けませんでした。',
  'A Hardware ID is a 32-bit hex value whose architecture digit is f, such as 0x413fd0c1.': 'ハードウェア ID はアーキテクチャ桁が f の 32 ビット 16 進値です（例: 0x413fd0c1）。',
  'There is no VM runtime yet: import one in Settings → Machines.': 'VM ランタイムがまだありません。設定 → マシンから読み込んでください。',
  'The VM runtime was built for another version of anclav: import the new one in Settings → Machines.': 'この VM ランタイムは別バージョンの anclav 用にビルドされています。設定 → マシンで新しいものを読み込んでください。',
  'This machine’s VM runtime has no Browser component: import the new VM runtime in Settings → Machines, then restart the machine.': 'このマシンの VM ランタイムにはブラウザコンポーネントが含まれていません。設定 → マシンで新しい VM ランタイムを読み込み、マシンを再起動してください。',
  'The downloaded VM runtime failed its check and was not used. Try again later.': 'ダウンロードした VM ランタイムは検証に失敗したため使用されませんでした。後でもう一度お試しください。',
  'Not enough free disk space for the VM runtime: {need} needed, {free} free.': 'VM ランタイム用の空きディスク容量が不足しています（必要: {need}、空き: {free}）。',
  'Browser releases could not be found on GitHub.': 'GitHub でブラウザのリリースが見つかりませんでした。',
  'The browser download exceeded the allowed size limit.': 'ブラウザのダウンロードが許容サイズ上限を超えました。',
  'The downloaded browser package failed its checksum check and was not used.': 'ダウンロードしたブラウザパッケージはチェックサム検証に失敗したため使用されませんでした。',
  'The downloaded browser file is not a valid archive.': 'ダウンロードしたブラウザファイルは有効なアーカイブではありません。',
  'This name belongs to a provider or an AI agent: choose another.': 'この名前はプロバイダーまたは AI エージェントに予約されています。別の名前を選んでください。',
  '{folder} holds files already: choose another place.': '{folder} にはすでにファイルがあります。別の場所を選んでください。',
}
