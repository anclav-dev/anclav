/* Japanese for the guest image's download (`features/image/`, the
   `imageRelease` errors; part of `../ja.ts`). */
export const jaImage: Record<string, string> = {
  'The download was cancelled.': 'ダウンロードをキャンセルしました。',
  'Download again': 'もう一度ダウンロード',
  'Build locally': 'ローカルでビルド',
  'Finish setup': 'セットアップを完了',
  'The download was stopped; what arrived is kept for the next try.':
    'ダウンロードを停止しました。取得済みのデータは次回の試行のために保持されます。',
  'Downloaded straight from this computer, not through a profile’s exit.':
    'プロファイルの出口ではなく、このコンピュータから直接ダウンロードされます。',
  'Updates': 'アップデート',
  'Download {size}': '{size} をダウンロード',
  'Check for updates': 'アップデートを確認',
  // First-run setup checklist (`app/NoImageScreen.tsx`, `app/SetupChecklistRows.tsx`).
  'Set up anclav': 'anclav をセットアップ',
  'Set up once on this computer before starting your first private machine.':
    '最初のプライベートマシンを起動する前に、このコンピュータで一度だけセットアップします。',
  'Checked automatically before installation. {direct}': 'インストール前に自動で検証されます。{direct}',
  'Retry checking for a release, or import a built image folder.':
    'リリースの確認を再試行するか、ビルド済みイメージのフォルダをインポートしてください。',
  'Unavailable': '利用不可',
  'Manual import': '手動インポート',
  'Downloading…': 'ダウンロード中…',
  'Verifying…': '検証中…',
  'Installing…': 'インストール中…',
  'SSH hosts': 'SSH ホスト',
  'Lets external editors and terminal tools connect directly by profile name. Optional — change anytime in Settings.':
    '外部エディタやターミナルツールからプロファイル名で直接接続できます。任意 — 設定でいつでも変更できます。',
  'Import folder…': 'フォルダをインポート…',
  'Import another folder…': '別のフォルダをインポート…',
  "No administrator password required · This computer's network settings are never modified.":
    '管理者パスワード不要 · このコンピュータのネットワーク設定は一切変更されません。',
  // Camoufox browser release checker.
  'Checks GitHub Releases directly from this computer.': 'このコンピュータから GitHub Releases を直接確認します。',
  'Up to date · {version}': '最新 · {version}',
  'Update available': 'アップデートあり',
  'View changelog': '変更履歴を見る',
  'Current {current}': '現在 {current}',
  'Latest': '最新',
  'Pre-release': 'プレリリース',
  'Published {date}': '公開日：{date}',
  'No release notes provided.': 'リリースノートはありません。',
  'A Linux arm64 asset is not attached to this release yet.': 'このリリースにはまだ Linux arm64 アセットが添付されていません。',
  'Check image update': 'イメージの更新を確認',
  'GitHub Releases rate limit reached. Try again in a few minutes.':
    'GitHub Releases のレート制限に達しました。数分後に再試行してください。',
  'A proxy or filter on this network blocked the request to GitHub Releases.':
    'このネットワークのプロキシまたはフィルターが GitHub Releases へのリクエストをブロックしました。',
  'A proxy or security software on this network intercepts secure connections, so GitHub Releases could not be verified.':
    'このネットワークのプロキシまたはセキュリティソフトが安全な接続を傍受しているため、GitHub Releases を検証できませんでした。',
  'This computer finds its proxy through an automatic configuration, which anclav does not use. In Terminal, run: launchctl setenv ANCLAV_HOST_PROXY http://<proxy>:<port> with the address of your proxy, then quit and reopen anclav.':
    'このコンピュータは自動構成でプロキシを取得していますが、anclav はそれを使いません。ターミナルで launchctl setenv ANCLAV_HOST_PROXY http://<proxy>:<port> をプロキシのアドレスに置き換えて実行し、anclav を終了してから開き直してください。',
  'Checking GitHub Releases timed out. Try again later.': 'GitHub Releases の確認がタイムアウトしました。後で再試行してください。',
  'Could not reach GitHub Releases from this computer. Check your internet connection.':
    'このコンピュータから GitHub Releases に接続できませんでした。インターネット接続を確認してください。',
  'GitHub Releases returned an unreadable response.': 'GitHub Releases から読み取れない応答が返されました。',
  'Download & install': 'ダウンロードしてインストール',
  'Downloads directly from GitHub Releases on this computer, not through a profile’s exit.':
    'プロファイルの出口を経由せず、このコンピュータから GitHub Releases に直接接続してダウンロードします。',
  'Download VM runtime': 'VM ランタイムをダウンロード',
  'Install local runtime': 'ローカルランタイムをインストール',
  'VM runtime': 'VM ランタイム',
  'Local VM runtime ready': 'ローカル VM ランタイム準備完了',
  'VM runtime installed and verified. You are ready to start.': 'VM ランタイムがインストールされ検証されました。開始する準備が整いました。',
  'VM runtime download': 'VM ランタイムのダウンロード',
  'A ready VM runtime is already on this computer ({path}). Install it in one click without downloading.': '準備済みの VM ランタイムがこのコンピュータ（{path}）にあります。ダウンロードせずにワンクリックでインストールできます。',
  'Looking for the VM runtime…': 'VM ランタイムを探しています…',
  'The published VM runtime is for another version of anclav. Update the app, import a folder, or build it locally.': '公開されている VM ランタイムは別バージョンの anclav 用です。アプリを更新するか、フォルダを読み込むか、ローカルでビルドしてください。',
  'No VM runtime is published yet. Import an existing runtime folder or build it locally.': 'VM ランタイムはまだ公開されていません。既存のランタイムフォルダを読み込むか、ローカルでビルドしてください。',
  'VM runtime imported': 'VM ランタイムを読み込みました',
  'A newer VM runtime is published. {direct}': '新しい VM ランタイムが公開されています。{direct}',
  'The VM runtime is up to date.': 'VM ランタイムは最新です。',
  'No VM runtime is published yet: build it yourself and import it.': 'VM ランタイムはまだ公開されていません。ご自身でビルドして読み込んでください。',
  'The published VM runtime is for another version of anclav: update the app.': '公開されている VM ランタイムは別バージョンの anclav 用です。アプリを更新してください。',
  'Newer VM runtimes are downloaded from this computer and checked before use.': '新しい VM ランタイムはこのコンピュータからダウンロードされ、使用前に検証されます。',
  'Downloading the VM runtime… {done} of {total}': 'VM ランタイムをダウンロード中… {done} / {total}',
  'Checking the VM runtime…': 'VM ランタイムを確認中…',
  'Installing the VM runtime…': 'VM ランタイムをインストール中…',
  'VM runtime installed': 'VM ランタイムをインストールしました',
  'Your VM runtime is outdated. Update it before starting a machine.': 'VM ランタイムが古くなっています。マシンを起動する前に更新してください。',
  'No VM runtime installed yet. Finish setup before starting a machine.': 'VM ランタイムがまだインストールされていません。マシンを起動する前にセットアップを完了してください。',
  'Runtime': 'ランタイム',
  'Every machine boots this VM runtime; its disk keeps what you install.': '各マシンはこの VM ランタイムから起動し、インストールした内容はディスクに保持されます。',
  'No VM runtime yet': 'VM ランタイムがまだありません',
  'Machines need one to start: import the folder of a built VM runtime.': 'マシンの起動に必要です。ビルド済みの VM ランタイムフォルダを読み込んでください。',
  'Browser {version} is installed and will be used the next time a machine starts.': 'ブラウザ {version} がインストールされました。次回のマシン起動時から使用されます。',
  'Browser {version} is downloaded and will be used once a VM runtime with the Browser component is installed.': 'ブラウザ {version} がダウンロードされました。ブラウザコンポーネント付きの VM ランタイムをインストールすると使用できます。',
  'Browser download': 'ブラウザのダウンロード',
  'No newer signed VM runtime is published yet. Build or import an updated runtime when ready.': 'より新しい署名済み VM ランタイムはまだ公開されていません。準備ができたらビルドまたは読み込んでください。',
  'Browser updates are delivered inside signed VM runtimes. Checks GitHub Releases directly from this computer.': 'ブラウザの更新は署名済み VM ランタイムに含まれます。このコンピュータから直接 GitHub Releases を確認します。',
  'The browser download was cancelled.': 'ブラウザのダウンロードがキャンセルされました。',
  'No Browser component in the current VM runtime.': '現在の VM ランタイムにはブラウザコンポーネントが含まれていません。',
  'Installing Browser {version}…': 'ブラウザ {version} をインストール中…',
  'Downloading Browser {version}… {done} of {total}': 'ブラウザ {version} をダウンロード中… {done} / {total}',
  'Downloading Browser {version}…': 'ブラウザ {version} をダウンロード中…',
  'Create first profile': '最初のプロファイルを作成',
  'Automatic updates': '自動アップデート',
  'Check for app and system image updates on startup; download signed app updates in the background.':
    '起動時にアプリとシステムイメージの更新を確認し、署名済みアプリの更新をバックグラウンドでダウンロードします。',
  'System image': 'システムイメージ',
  'System image is up to date': 'システムイメージは最新です',
  'New system image ready ({size}). Restart profiles after downloading to apply.':
    '新しいシステムイメージがあります（{size}）。ダウンロード後にプロファイルを再起動すると適用されます。',
  'New system image ready. Restart profiles after downloading to apply.':
    '新しいシステムイメージがあります。ダウンロード後にプロファイルを再起動すると適用されます。',
  'Not installed locally': 'ローカルに未インストール',
  'System image update': 'システムイメージの更新',
  'Restart a profile after updating to apply the new image. Your files, cookies, and settings stay intact.':
    '更新後にプロファイルを再起動すると新しいイメージが適用されます。ファイル、Cookie、設定はそのまま保持されます。',
  'Download image': 'イメージをダウンロード',
  'Downloading image': 'イメージをダウンロード中',
  'Verifying image…': 'イメージを検証中…',
  'Installing image…': 'イメージをインストール中…',
  'Image update failed': 'イメージの更新に失敗しました',
  'System image updated. Restart a profile to apply it.':
    'システムイメージを更新しました。適用するにはプロファイルを再起動してください。',

  // Profile system image update banner.
  'Update image': 'イメージを更新',
  'A newer system image is available': '新しいシステムイメージが利用可能です',
  'Downloading system image ({pct}%)': 'システムイメージをダウンロード中（{pct}%）',
  'The update installs in the background. Restart running machines afterward to apply it.': 'アップデートはバックグラウンドでインストールされます。適用するには、完了後に稼働中のマシンを再起動してください。',
  'Download the latest VM runtime image, then restart this machine to apply it.': '最新の VM ランタイムイメージをダウンロードし、適用するにはこのマシンを再起動してください。',
}
