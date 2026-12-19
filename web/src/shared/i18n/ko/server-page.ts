/* Korean for a server's page and its new profile (part of `../ko.ts`):
   connection ways, swap, the server part's version, Direct VPS users. */
export const koServerPage: Record<string, string> = {
  'A proxy URL or host:port:user:pass; it is saved to your proxy list.':
    '프록시 URL 또는 host:port:user:pass — 프록시 목록에 저장됩니다.',
  'A server can go through another of your servers that is reached without a further server, and not through itself.':
    '서버는 다른 서버를 거치지 않고 연결되는 본인의 다른 서버를 거칠 수 있으며, 자기 자신은 거칠 수 없습니다.',
  'A server is reached directly, through Tor, a proxy, a WireGuard tunnel, or another of your servers.':
    '서버에는 직접, Tor, 프록시, WireGuard 터널 또는 다른 서버를 거쳐 연결합니다.',
  'Add new…':
    '새로 추가…',
  'Check for update':
    '업데이트 확인',
  'Choose a proxy':
    '프록시 선택',
  'Choose a server':
    '서버 선택',
  'Could not turn swap off on «{name}».':
    '«{name}»에서 swap을 끌 수 없습니다.',
  'No other servers yet':
    '다른 서버가 아직 없습니다',
  'Other servers are reached through this one ({servers}): change how they connect first.':
    '다른 서버가 이 서버를 거쳐 연결됩니다({servers}). 먼저 그 서버들의 연결 방식을 바꾸세요.',
  'The app connects to your other server first and goes on from there: this server sees that server’s address.':
    '앱이 먼저 다른 서버에 연결한 뒤 거기서 이 서버로 갑니다. 이 서버에는 그 서버의 주소가 보입니다.',
  'The app’s own Tor client: the server sees a Tor exit’s address. The first connection can take a minute.':
    '앱 내장 Tor 클라이언트: 서버에는 Tor 출구의 주소가 보입니다. 첫 연결에는 1분 정도 걸릴 수 있습니다.',
  'The server sees the proxy’s address, not this computer’s. Proxies come from your proxy list.':
    '서버에는 이 컴퓨터가 아니라 프록시의 주소가 보입니다. 프록시는 프록시 목록에서 고릅니다.',
  'The server’s identity changed: compare it again.':
    '서버의 식별 정보가 바뀌었습니다. 다시 비교하세요.',
  'This key has a passphrase, so the app cannot use it for this login. Pick another key or use the password.':
    '이 키에는 암호 문구가 있어 앱이 이번 로그인에 사용할 수 없습니다. 다른 키를 고르거나 비밀번호를 쓰세요.',
  'This profile runs directly on the server, without its own virtual machine: one profile per server.':
    '이 프로필은 별도의 가상 머신 없이 서버에서 바로 실행됩니다. 서버당 프로필 하나입니다.',
  'Through Tor':
    'Tor를 거쳐',
  'Through a proxy':
    '프록시를 거쳐',
  'Through another server (SSH)':
    '다른 서버를 거쳐(SSH)',
  'Through server':
    '거칠 서버',
  'Turn swap off':
    'swap 끄기',
  'Turn swap off on «{name}»?':
    '«{name}»에서 swap을 끌까요?',
  'Update to {v}':
    '{v}(으)로 업데이트',
  'Version {v} is installed: it is the latest.':
    '버전 {v}이(가) 설치되어 있습니다. 최신입니다.',
  'Version {v} is installed; {next} is available.':
    '버전 {v}이(가) 설치되어 있습니다. {next}을(를) 사용할 수 있습니다.',
  'has a passphrase: not usable here':
    '암호 문구 있음: 여기서는 쓸 수 없음',
  'the other server':
    '다른 서버',
  'typed in':
    '직접 입력',
  '«{name}» logs in as root, so this profile will run as root on the server. A separate user is safer.':
    '«{name}»은(는) root로 로그인하므로 이 프로필은 서버에서 root로 실행됩니다. 별도의 사용자가 더 안전합니다.',
  '«{name}» logs in as {user}, but a Direct VPS profile runs under a separate user. Create that user on the server, or pick another server.':
    '«{name}»은(는) {user}(으)로 로그인하지만 Direct VPS 프로필은 별도의 사용자로 실행됩니다. 서버에 그 사용자를 만들거나 다른 서버를 고르세요.',
  '«{name}» logs in without administrator rights, so the app cannot change this. Run the command under «More» on the server yourself.':
    '«{name}»은(는) 관리자 권한 없이 로그인하므로 앱이 이를 바꿀 수 없습니다. 「더 보기」의 명령을 서버에서 직접 실행하세요.',
  '«{name}» logs in without administrator rights, so the app cannot turn swap off. Run this on the server:':
    '«{name}»은(는) 관리자 권한 없이 로그인하므로 앱이 swap을 끌 수 없습니다. 서버에서 다음을 실행하세요:',
  '«{name}» logs in without administrator rights, so the app cannot finish wiping the swap files. Run this on the server:':
    '«{name}»은(는) 관리자 권한 없이 로그인하므로 앱이 스왑 파일 지우기를 마칠 수 없습니다. 서버에서 다음을 실행하세요:',
  'First through a proxy of your list, then to the exit':
    '먼저 목록의 프록시를 거친 뒤 출구로',
  'On «{name}», {inSwap} MB is in swap and only {free} MB of memory is free: turning swap off now could stop programs there. Stop something on the server first, then try again.':
    '«{name}»의 swap에 {inSwap} MB가 있고 여유 메모리는 {free} MB뿐입니다. 지금 swap을 끄면 그곳의 프로그램이 멈출 수 있습니다. 서버에서 무언가를 먼저 멈춘 뒤 다시 시도하세요.',
  'Swap is off':
    'swap이 꺼졌습니다',
  'The app checks that what is in swap fits in memory, turns swap off now and keeps it off after restarts: the swap lines in /etc/fstab are commented out (a dated copy is kept), and swap files are wiped and removed. What a swap partition held stays on the disk; the app shows how to wipe it.':
    '앱은 swap의 내용이 메모리에 들어가는지 확인한 뒤 swap을 지금 끄고 재시작 후에도 꺼 둡니다. /etc/fstab의 swap 줄은 주석 처리되고(날짜가 붙은 사본 보관), swap 파일은 지운 뒤 삭제됩니다. swap 파티션의 내용은 디스크에 남으며, 앱이 지우는 방법을 보여 줍니다.',
  'What was in swap is still on these partitions of the server’s disk. To wipe one (everything on it is erased), run on the server:':
    'swap에 있던 내용이 서버 디스크의 이 파티션들에 아직 남아 있습니다. 지우려면(그 안의 모든 것이 지워집니다) 서버에서 다음을 실행하세요:',
  'Not set: reaches nothing':
    '설정 안 됨: 연결 불가',
  'No way to reach this server is set, so the app reaches nothing there: pick one.':
    '이 서버에 연결하는 방법이 설정되지 않아 앱이 연결하지 않습니다. 방법을 고르세요.',
  '«{name}» is one of your servers and is reached only through its route: its key is not read from here.':
    '«{name}»은(는) 내 서버이며 해당 경로로만 연결됩니다. 키는 여기서 읽지 않습니다.',
  'Use «{name}»': '«{name}» 사용',
  'Only a Direct VPS profile runs as root; this profile runs in a machine of its own, so its user cannot be root.':
    'root로 실행되는 것은 Direct VPS 프로필뿐입니다. 이 프로필은 자체 머신에서 실행되므로 사용자를 root로 할 수 없습니다.',
  'Swap files not wiped yet':
    '스왑 파일이 아직 지워지지 않음',
  'Turning swap off stopped before its files were wiped: what was in memory is still on the server’s disk.':
    '스왑 끄기가 파일을 지우기 전에 멈췄습니다. 메모리에 있던 내용이 아직 서버 디스크에 남아 있습니다.',
  'Finish wiping':
    '마저 지우기',

  // Remote connection progress stages.
  'Connecting over SSH…': 'SSH로 연결 중…',
  'Connecting over SSH': 'SSH로 연결',
  'Checking server part…': '서버 구성 요소 확인 중…',
  'Loading profile state…': '프로필 상태 불러오는 중…',
  'Loading profile state': '프로필 상태 불러오기',
  'Starting environment…': '환경 시작 중…',
  'Forwarding local channels…': '로컬 채널 포워딩 중…',
  'Connecting to remote server…': '원격 서버에 연결 중…',
}
