/* Korean for the person's servers: Settings → Servers, "Add server", a new
   profile's location and the servers' errors (part of `../ko.ts`). */
export const koServers: Record<string, string> = {
  'Servers': '서버',
  'Beta': '베타',
  'Remote KVM servers are currently in Beta. All features remain active while remote management continues to mature.':
    '원격 KVM 서버는 현재 베타 단계입니다. 모든 기능은 정상 작동하며 원격 관리 기능은 계속 개선되고 있습니다.',
  'Add server': '서버 추가',
  "Couldn't load the servers": '서버를 불러오지 못했습니다',
  'Loading the servers': '서버 불러오는 중',
  'No servers yet. A profile made on a server runs there around the clock; the server needs Linux with KVM.':
    '등록된 서버가 없습니다. 서버에 만든 프로필은 그곳에서 24시간 실행되며, KVM이 활성화된 Linux가 필요합니다.',
  'State': '상태',
  'Login': '로그인',
  'Key «{name}» from ~/.ssh': '~/.ssh의 “{name}” 키',
  'A key kept in the Keychain; add its public half to the server’s ~/.ssh/authorized_keys:':
    '키체인에 보관되는 키입니다. 공개 키를 서버의 ~/.ssh/authorized_keys에 추가하세요:',
  'Start machines again after a reboot': '재부팅 후 머신 자동 시작',
  'When the app reaches the server after it restarted, the machines that ran start again.':
    '서버가 재시작된 뒤 앱이 다시 연결되면, 이전에 실행 중이던 머신을 다시 시작합니다.',
  'Server «{name}» restarted — {n} machine was running.|Server «{name}» restarted — {n} machines were running.':
    '서버 “{name}”이(가) 재시작되었습니다 — {n}대의 머신이 실행 중이었습니다.',
  'Start them': '모두 시작',
  'Dismiss': '닫기',
  'Remove server': '서버 제거',
  'Machines would stop at logout': '로그아웃 시 머신이 중지될 수 있음',
  'Swap is on': '스왑(Swap)이 켜져 있음',
  'The machines’ memory, with their keys, may be written to the server’s disk: turn swap off.':
    '키를 포함한 머신 메모리가 서버 디스크에 기록될 수 있습니다. 스왑을 끄세요.',
  'Server part': '서버 구성 요소',
  'Checking the server…': '서버 확인 중…',
  'Uploading: {n}%': '업로드 중: {n}%',
  'Uploading…': '업로드 중…',
  'Unpacking…': '압축 해제 중…',
  'Removing…': '제거 중…',
  'Version {v} is installed.': '버전 {v}이(가) 설치되어 있습니다.',
  'Not installed: machines need it to run on this server.': '설치되지 않음: 이 서버에서 머신을 실행하려면 필요합니다.',
  'Remove from the server': '서버에서 제거',
  'Uninstall the server part from «{name}»?': '“{name}”에서 서버 구성 요소를 제거할까요?',
  'anclav’s programs and the machines’ service go from the server; the profiles’ folders stay.':
    '서버에서 anclav 프로그램과 머신 서비스가 제거됩니다. 프로필 폴더는 유지됩니다.',
  'This build of anclav has no server part for {arch} servers.': '이 anclav 빌드에는 {arch} 서버용 구성 요소가 없습니다.',
  'Remove server «{name}»?': '서버 “{name}”을(를) 제거할까요?',
  'The app forgets the server and its key. Nothing on the server is changed.':
    '앱에서 서버와 해당 키가 삭제됩니다. 실제 서버에는 아무 변경도 일어나지 않습니다.',
  'Connection': '연결',
  'Directly': '직접 연결',
  'Through a SOCKS5 proxy or Tor': 'SOCKS5 프록시 또는 Tor 경유',
  'Tor: 127.0.0.1:9150 (Tor Browser) or 127.0.0.1:9050.': 'Tor: 127.0.0.1:9150 (Tor Browser) 또는 127.0.0.1:9050.',
  'Through an HTTP proxy': 'HTTP 프록시 경유',
  'Through a WireGuard tunnel': 'WireGuard 터널 경유',
  'The server sees this computer’s address.': '서버에 이 컴퓨터의 주소가 보입니다.',
  'The server sees the WireGuard peer’s address, not this computer’s.':
    '서버에는 이 컴퓨터가 아닌 WireGuard 피어의 주소가 보입니다.',
  'The server will see the proxy’s or VPN’s address, not this computer’s.':
    '서버에는 이 컴퓨터가 아닌 프록시 또는 VPN의 주소가 보입니다.',
  'Machines cannot run here': '여기서 머신을 실행할 수 없습니다',
  'kernel {v}': '커널 {v}',
  '{n} GB free': '{n} GB 여유',
  'No connection through {route}': '{route}을(를) 통해 연결할 수 없습니다',
  'the proxy': '프록시',
  'the WireGuard tunnel': 'WireGuard 터널',
  'The server does not let the app in': '서버가 앱의 접속을 거부했습니다',
  'Not Linux': 'Linux 아님',
  'Machines run on Linux servers only.': '머신은 Linux 서버에서만 실행됩니다.',
  'Another processor': '지원되지 않는 프로세서',
  'Machines run on x86_64 and arm64 servers.': '머신은 x86_64 및 arm64 서버에서만 실행됩니다.',
  'No KVM': 'KVM 없음',
  'The server has no /dev/kvm: a VPS without nested virtualization cannot run machines. Choose a dedicated server or a plan with KVM.':
    '서버에 /dev/kvm이 없습니다. 중첩 가상화가 없는 VPS에서는 머신을 실행할 수 없습니다. 전용 서버 또는 KVM 지원 플랜을 사용하세요.',
  'KVM not allowed': 'KVM 권한 없음',
  'No systemd for the user': '사용자 systemd 없음',
  'Little free space': '여유 공간 부족',
  'Free at least 10 GB in the user’s home.': '사용자 홈 폴더에 최소 10 GB의 여유 공간을 확보하세요.',
  'A Linux KVM server for isolated microVMs, or any standard Linux VPS (no KVM) for Direct VPS mode.':
    '격리된 마이크로 VM을 위한 Linux KVM 서버 또는 Direct VPS 모드용 일반 Linux VPS(KVM 불필요)입니다.',
  'Host': '호스트',
  'Port': '포트',
  'Key': '키',
  'New key in the Keychain': '키체인에 새 키 생성',
  'Add this key to ~/.ssh/authorized_keys of {user} on the server, then check it:':
    '이 키를 서버의 {user} 계정 ~/.ssh/authorized_keys에 추가한 뒤 확인하세요:',
  'Location': '실행 위치',
  'Encrypt environment': '환경 암호화',
  'Environment encryption': '환경 암호화',
  'AES-256 encrypted container on this computer; key kept in the vault.':
    '이 컴퓨터의 AES-256 암호화 컨테이너이며 키는 볼트에 보관됩니다.',
  "Encrypts this profile's disk on the server with gocryptfs; the key stays in this computer's secret store.":
    'gocryptfs로 서버의 이 프로필 디스크를 암호화합니다. 키는 이 컴퓨터의 비밀 저장소에 보관됩니다.',
  'Encrypted': '암호화됨',
  'Connected': '연결됨',
  'Server not reachable since {time}: the machine keeps running': '{time}부터 서버에 연결할 수 없음: 머신은 계속 실행 중입니다',
  'Server’s key': '서버 키',
  'Pinned at the first connection. On the server, ssh-keygen -lf on its host key prints the same.':
    '최초 연결 시 고정됩니다. 서버에서 호스트 키에 ssh-keygen -lf를 실행하면 동일한 값이 출력됩니다.',
  'This is not available on a server yet.': '아직 서버에서는 사용할 수 없습니다.',
  'This server is not there any more.': '이 서버는 더 이상 존재하지 않습니다.',
  'Machines cannot run on «{name}»: check the server first.': '“{name}”에서 머신을 실행할 수 없습니다. 먼저 서버를 확인하세요.',
  'Profiles live on this server ({profiles}): delete them first.':
    '이 서버에 프로필({profiles})이 있습니다. 먼저 삭제하세요.',
  'The host is a name or an address: letters, digits, «.», «-» or «:».':
    '호스트는 이름 또는 주소여야 하며 영문자, 숫자, “.”, “-”, “:”만 사용할 수 있습니다.',
  'The user starts with a letter or «_» and has up to 32 lowercase letters, digits, «-» or «_».':
    '사용자 이름은 영문자 또는 “_”로 시작하며 소문자, 숫자, “-”, “_”만 최대 32자까지 사용할 수 있습니다.',
  'A server name is 1–40 characters.': '서버 이름은 1~40자여야 합니다.',
  'Choose a key from the list.': '목록에서 키를 선택하세요.',
  'The port is a number from 1 to 65535.': '포트는 1에서 65535 사이의 숫자여야 합니다.',
  'A server is reached directly or through an HTTP proxy, SOCKS5 proxy, or WireGuard tunnel.':
    '서버는 직접 연결하거나 HTTP 프록시, SOCKS5 프록시 또는 WireGuard 터널을 통해 연결할 수 있습니다.',
  'Choose the WireGuard configuration file again.': 'WireGuard 구성 파일을 다시 선택하세요.',
  'Local disk encryption is not available on this computer.':
    '이 컴퓨터에서는 로컬 디스크 암호화를 사용할 수 없습니다.',
  'The disk encryption key is missing from the secret store.':
    '비밀 저장소에 디스크 암호화 키가 없습니다.',
  'The encrypted disk container could not be opened or locked.':
    '암호화된 디스크 컨테이너를 열거나 잠글 수 없습니다.',
  'Server «{name}» does not have gocryptfs and FUSE available.':
    '서버 “{name}”에서 gocryptfs와 FUSE를 사용할 수 없습니다.',
  'Root login is not used for machines': 'root 로그인으로는 머신을 실행하지 않습니다',
  'anclav does not run machines as root. Create a dedicated anclav user without sudo, add it to kvm, enable lingering, copy this server’s key, and switch login to anclav.':
    'anclav는 root 권한으로 머신을 실행하지 않습니다. sudo 권한이 없는 전용 anclav 사용자를 만들고, kvm 그룹에 추가한 뒤 lingering을 활성화하고, 이 서버의 키를 복사해 로그인을 anclav로 전환합니다.',
  'Create anclav user': 'anclav 사용자 만들기',
  'Hosted profiles': '이 서버의 프로필',
  'Delete the profiles on this server before removing it.': '이 서버를 제거하기 전에 서버의 프로필을 먼저 삭제하세요.',
  'On {server}': '{server}에서',
  "Sites see the server's IP address and its provider.": '사이트에는 이 서버의 IP 주소와 제공업체가 표시됩니다.',
  'Found on this computer': '이 컴퓨터에서 발견됨',
  'Refresh discovered servers': '발견된 서버 새로고침',
  'Discovered servers pages': '발견된 서버 페이지',
  'Custom CPU identity unavailable (requires arm64 Linux 6.15+).':
    '사용자 지정 CPU ID를 사용할 수 없습니다(arm64 Linux 6.15+ 필요).',
  '«{name}» does not support custom CPU identity (requires arm64 Linux 6.15+).':
    '“{name}”은(는) 사용자 지정 CPU ID를 지원하지 않습니다(arm64 Linux 6.15+ 필요).',
  'Install server part': '서버 구성 요소 설치',
  'Add {user} to the kvm group, then log in again:': '{user}을(를) kvm 그룹에 추가한 다음 다시 로그인하세요:',
  'Machines run as the user’s services. Enable lingering for {user}:': '머신은 사용자 서비스로 실행됩니다. {user}의 lingering을 활성화하세요:',
  '«Install» turns lingering on; if the server refuses, run for {user}:': '«설치»가 lingering을 켭니다. 서버가 거부하면 {user}에 대해 다음을 실행하세요:',
  'Connect a remote server': '원격 서버 연결',
  'No local VM runtime installed. Remote servers work without it.':
    '로컬 VM 런타임이 설치되지 않았습니다. 원격 서버는 없이도 사용할 수 있습니다.',
  'No VM runtime installed yet. Finish setup or connect a remote server.':
    '아직 VM 런타임이 설치되지 않았습니다. 설정을 완료하거나 원격 서버를 연결하세요.',
  'KVM · MicroVMs': 'KVM · 마이크로 VM',
  'Direct VPS': 'Direct VPS',
  'Direct VPS · 1 profile': 'Direct VPS · 1개 프로필',
  'Direct VPS network · Host Vault proxy': 'Direct VPS 네트워크 · 호스트 Vault 프록시',
  'Server': '서버',
  '1 profile per VPS': 'VPS당 1개 프로필',
  'Host hardware': '호스트 하드웨어',
  'Uses VPS CPU, RAM, and disk directly. MicroVM resource sizing and microVM disk encryption require KVM.':
    'VPS의 CPU, RAM, 디스크를 직접 사용합니다. 마이크로 VM 리소스 설정과 디스크 암호화는 KVM이 필요합니다.',
  'Direct VPS network': 'Direct VPS 네트워크',
  'VPS address': 'VPS 주소',
  'Outbound traffic uses the VPS network directly (no smoltcp fail-closed virtual NIC).':
    '외부 트래픽이 VPS 네트워크를 직접 사용합니다(smoltcp fail-closed 가상 NIC 없음).',
  'Host Vault proxy': '호스트 Vault 프록시',
  'API keys stay strictly in host RAM and are injected over an authenticated SSH reverse tunnel.':
    'API 키는 호스트 RAM에만 보관되며 인증된 SSH 리버스 터널을 통해 주입됩니다.',
  'Bridge listening TCP servers on the VPS to 127.0.0.1 on this computer over SSH.':
    'VPS에서 수신 중인 TCP 서버를 SSH를 통해 이 컴퓨터의 127.0.0.1로 전달합니다.',
  'Open Ports': '포트 열기',
  'Per-VM WireGuard, SOCKS5, and Tor fail-closed exits require a KVM microVM.':
    'VM별 WireGuard, SOCKS5, Tor fail-closed 출구는 KVM 마이크로 VM이 필요합니다.',
  'One-way SSH tunnel (this computer 127.0.0.1 → VPS loopback). The VPS still cannot reach this computer or its network.':
    '단방향 SSH 터널(이 컴퓨터 127.0.0.1 → VPS 루프백). VPS는 이 컴퓨터나 그 네트워크에 접근할 수 없습니다.',
  'Requires microVM (KVM)': '마이크로 VM (KVM) 필요',
  'Direct VPS mode: browser traffic exits directly through the VPS network (no smoltcp fail-closed exit). Hardware MIDR_EL1 and Font ISO mounts require a KVM microVM.':
    'Direct VPS 모드: 브라우저 트래픽이 VPS 네트워크를 통해 직접 나갑니다(smoltcp fail-closed 출구 없음). 하드웨어 MIDR_EL1 및 Font ISO 마운트는 KVM 마이크로 VM이 필요합니다.',
  'Direct VPS mode (no /dev/kvm)': 'Direct VPS 모드 (/dev/kvm 없음)',
  'Direct VPS mode (Advanced)': 'Direct VPS 모드 (고급)',
  'Run 1 profile directly on this server without a KVM microVM.':
    'KVM 마이크로 VM 없이 이 서버에서 1개 프로필을 직접 실행합니다.',
  'Remote servers support full KVM microVMs or Direct VPS mode (1 profile per standard Linux VPS without /dev/kvm).':
    '원격 서버는 전체 KVM 마이크로 VM 또는 Direct VPS 모드(/dev/kvm 없는 일반 Linux VPS당 1개 프로필)를 지원합니다.',
  'No servers yet. Connect a Linux KVM server for multiple isolated microVMs, or any Linux VPS without KVM for Direct VPS mode (1 profile per VPS).':
    '아직 서버가 없습니다. 여러 격리 마이크로 VM에는 Linux KVM 서버를, KVM이 없는 일반 Linux VPS에는 Direct VPS 모드(VPS당 1개 프로필)를 연결하세요.',
  '1 VPS = 1 profile. Active: VPS isolation, .git/hooks quarantine, host Vault proxy & Request journal, Terminal, Files, Projects, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Unavailable: multi-profile microVMs, VM sizing/encryption, fail-closed smoltcp exit & hardware Device Identity.':
    '1 VPS = 1개 프로필. 활성: VPS 격리, .git/hooks 격리, 호스트 Vault 프록시 및 요청 저널, 터미널, 파일, 프로젝트, 포트, 프로세스, Vault, AI 에이전트 및 사용자 공간 Camoufox 브라우저. 미지원: 다중 마이크로 VM, VM 리소스/암호화, fail-closed smoltcp 출구 및 하드웨어 Device Identity.',
  'Direct VPS mode (1 profile per VPS): runs directly on the server with host Vault proxy & Request journal, .git/hooks quarantine, Terminal, Files, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Uses the VPS network directly; microVM sizing, disk encryption & hardware Device Identity require KVM.':
    'Direct VPS 모드(VPS당 1개 프로필): 호스트 Vault 프록시 및 요청 저널, .git/hooks 격리, 터미널, 파일, 포트, 프로세스, Vault, AI 에이전트 및 사용자 공간 Camoufox 브라우저와 함께 서버에서 직접 실행됩니다. VPS 네트워크를 직접 사용하며 마이크로 VM 리소스 설정, 디스크 암호화 및 하드웨어 Device Identity는 KVM이 필요합니다.',
  '«{name}» runs in Direct VPS mode and already hosts «{existing}» (1 profile per VPS).':
    '“{name}”은(는) Direct VPS 모드로 실행 중이며 이미 “{existing}”을(를) 호스팅하고 있습니다(VPS당 1개 프로필).',
  '{feature} is not available in Direct VPS mode.':
    '{feature}은(는) Direct VPS 모드에서 사용할 수 없습니다.',
  'Connected as root': 'root로 연결됨',
  'Machines can run as root, or you can create a dedicated non-root anclav user without sudo.':
    '머신을 root로 실행할 수 있으며, 원하면 sudo 권한이 없는 전용 anclav 사용자를 만들 수도 있습니다.',
  'Edit server': '서버 편집',
  'Keep current key': '현재 키 유지',
  'Changing host, port, user, or key resets the connection check.':
    '호스트, 포트, 사용자 또는 키를 변경하면 연결 검사가 초기화됩니다.',
  'No ready servers yet': '준비된 서버가 아직 없습니다',
  'Delete the profiles on this server before changing its address or login.':
    '주소나 로그인을 변경하기 전에 이 서버의 프로필을 먼저 삭제하세요.',
  'Add server…': '서버 추가…',
  'Requires KVM microVM (unavailable in Direct VPS mode).':
    'KVM 마이크로 VM이 필요합니다(Direct VPS 모드에서는 사용할 수 없음).',
  'Requires gocryptfs on this server.': '이 서버에 gocryptfs가 필요합니다.',
  'Search saved proxies…': '저장된 프록시 검색…',
  'No matching proxies': '일치하는 프록시가 없습니다',
}
