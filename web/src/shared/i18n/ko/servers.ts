/* Korean for the person's servers: Settings → Servers, "Add server", a new
   profile's location and the servers' errors (part of `../ko.ts`). */
export const koServers: Record<string, string> = {
  'Servers': '서버',
  'Beta': '베타',
  'Add server': '서버 추가',
  "Couldn't load the servers": '서버를 불러오지 못했습니다',
  'Loading the servers': '서버 불러오는 중',
  'State': '상태',
  'Login': '로그인',
  'Key «{name}» from {sshDir}': '{sshDir}의 “{name}” 키',
  'Start machines again after a reboot': '재부팅 후 머신 자동 시작',
  'When the app reaches the server after it restarted, the machines that ran start again.':
    '서버가 재시작된 뒤 앱이 다시 연결되면, 이전에 실행 중이던 머신을 다시 시작합니다.',
  'Server «{name}» restarted — {n} machine was running.|Server «{name}» restarted — {n} machines were running.':
    '서버 “{name}”이(가) 재시작되었습니다 — {n}대의 머신이 실행 중이었습니다.',
  'Start them': '모두 시작',
  'Dismiss': '닫기',
  'Remove server': '서버 제거',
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
  'Through a WireGuard tunnel': 'WireGuard 터널 경유',
  'The server sees this computer’s address.': '서버에 이 컴퓨터의 주소가 보입니다.',
  'The server sees the WireGuard peer’s address, not this computer’s.':
    '서버에는 이 컴퓨터가 아닌 WireGuard 피어의 주소가 보입니다.',
  'kernel {v}': '커널 {v}',
  '{size} free': '{size} 여유',
  'No connection through {route}': '{route}을(를) 통해 연결할 수 없습니다',
  'the proxy': '프록시',
  'the WireGuard tunnel': 'WireGuard 터널',
  'The server does not let the app in': '서버가 앱의 접속을 거부했습니다',
  'Not Linux': 'Linux 아님',
  'Machines run on Linux servers only.': '머신은 Linux 서버에서만 실행됩니다.',
  'Another processor': '지원되지 않는 프로세서',
  'Machines run on x86_64 and arm64 servers.': '머신은 x86_64 및 arm64 서버에서만 실행됩니다.',
  'No systemd for the user': '사용자 systemd 없음',
  'Little free space': '여유 공간 부족',
  'Free at least 10 GB in the user’s home.': '사용자 홈 폴더에 최소 10 GB의 여유 공간을 확보하세요.',
  'A Linux KVM server for isolated microVMs, or any standard Linux VPS (no KVM) for Direct VPS mode.':
    '격리된 마이크로 VM을 위한 Linux KVM 서버 또는 Direct VPS 모드용 일반 Linux VPS(KVM 불필요)입니다.',
  'Host': '호스트',
  'Port': '포트',
  'Key': '키',
  'New key in {store}': '{store}에 새 키 생성',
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
  'This is not available on a server yet.': '아직 서버에서는 사용할 수 없습니다.',
  'This server is not there any more.': '이 서버는 더 이상 존재하지 않습니다.',
  'Machines cannot run on «{name}»: check the server first.': '“{name}”에서 머신을 실행할 수 없습니다. 먼저 서버를 확인하세요.',
  '«{name}» cannot make a user for tunnels only (its login is neither root nor allowed sudo without a password), so it is an exit only for profiles on this computer.':
    '«{name}»에서는 터널 전용 사용자를 만들 수 없습니다(로그인이 root가 아니고 암호 없는 sudo도 허용되지 않음). 이 컴퓨터의 프로필 출구로만 사용할 수 있습니다.',
  'Its server could not remove this profile. If the server is gone for good, «anclav rm {id} --forget-here» removes it from this computer only; what it kept on the server stays there.':
    '서버가 이 프로필을 삭제하지 못했습니다. 서버가 완전히 사라졌다면 «anclav rm {id} --forget-here»로 이 컴퓨터에서만 삭제할 수 있습니다. 서버에 남긴 것은 그대로 남습니다.',
  'Profiles live on this server ({profiles}): delete them first.':
    '이 서버에 프로필({profiles})이 있습니다. 먼저 삭제하세요.',
  'This server is the default entry hop: choose another default entry first.':
    '이 서버는 기본 진입 홉입니다. 먼저 다른 기본 진입 홉을 선택하세요.',
  'Profiles use this server as their entry hop ({profiles}): choose another entry for them first.':
    '프로필({profiles})이 이 서버를 진입 홉으로 사용합니다. 먼저 다른 진입 홉을 선택하세요.',
  'The host is a name or an address: letters, digits, «.», «-» or «:».':
    '호스트는 이름 또는 주소여야 하며 영문자, 숫자, “.”, “-”, “:”만 사용할 수 있습니다.',
  'The user starts with a letter or «_» and has up to 32 lowercase letters, digits, «-» or «_».':
    '사용자 이름은 영문자 또는 “_”로 시작하며 소문자, 숫자, “-”, “_”만 최대 32자까지 사용할 수 있습니다.',
  'A server name is 1–40 characters.': '서버 이름은 1~40자여야 합니다.',
  'Choose a key from the list.': '목록에서 키를 선택하세요.',
  'The port is a number from 1 to 65535.': '포트는 1에서 65535 사이의 숫자여야 합니다.',
  'Choose the WireGuard configuration file again.': 'WireGuard 구성 파일을 다시 선택하세요.',
  'Local disk encryption is not available on this computer.':
    '이 컴퓨터에서는 로컬 디스크 암호화를 사용할 수 없습니다.',
  'The disk encryption key is missing from the secret store.':
    '비밀 저장소에 디스크 암호화 키가 없습니다.',
  'The encrypted disk container could not be opened or locked.':
    '암호화된 디스크 컨테이너를 열거나 잠글 수 없습니다.',
  'Server «{name}» does not have gocryptfs and FUSE available.':
    '서버 “{name}”에서 gocryptfs와 FUSE를 사용할 수 없습니다.',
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
  '«{name}» has a newer server part ({installed}) than this app ({app}): update anclav.':
    '«{name}»의 서버 구성 요소({installed})가 이 앱({app})보다 최신입니다: anclav를 업데이트하세요.',
  '«{name}» has the server part {installed}, this app carries {app}: update the server part in Settings → Integrations → Remote servers, then start the machine.':
    '«{name}»의 서버 구성 요소는 {installed}이고 이 앱은 {app}입니다: 설정 → 연동 → 원격 서버에서 서버 구성 요소를 업데이트한 뒤 머신을 시작하세요.',
  '«{name}» does not support custom CPU identity (requires arm64 Linux 6.15+).':
    '“{name}”은(는) 사용자 지정 CPU ID를 지원하지 않습니다(arm64 Linux 6.15+ 필요).',
  'Install server part': '서버 구성 요소 설치',
  'Add {user} to the kvm group, then log in again:': '{user}을(를) kvm 그룹에 추가한 다음 다시 로그인하세요:',
  'Machines run as the user’s services. Enable lingering for {user}:': '머신은 사용자 서비스로 실행됩니다. {user}의 lingering을 활성화하세요:',
  'Connect a remote server': '원격 서버 연결',
  'No local VM runtime installed. Remote servers work without it.':
    '로컬 VM 런타임이 설치되지 않았습니다. 원격 서버는 없이도 사용할 수 있습니다.',
  'No VM runtime installed yet. Finish setup or connect a remote server.':
    '아직 VM 런타임이 설치되지 않았습니다. 설정을 완료하거나 원격 서버를 연결하세요.',
  'Direct VPS': 'Direct VPS',
  'Direct VPS · 1 profile': 'Direct VPS · 1개 프로필',
  '1 profile per VPS': 'VPS당 1개 프로필',
  'Server hardware': '서버 하드웨어',
  'Uses VPS CPU, RAM, and disk directly. MicroVM resource sizing and microVM disk encryption require KVM.':
    'VPS의 CPU, RAM, 디스크를 직접 사용합니다. 마이크로 VM 리소스 설정과 디스크 암호화는 KVM이 필요합니다.',
  'Direct VPS network': 'Direct VPS 네트워크',
  'VPS address': 'VPS 주소',
  'Outbound traffic uses the VPS network directly (no smoltcp fail-closed virtual NIC).':
    '외부 트래픽이 VPS 네트워크를 직접 사용합니다(smoltcp fail-closed 가상 NIC 없음).',
  'Vault proxy on this computer': '이 컴퓨터의 Vault 프록시',
  'API keys stay only in this computer’s memory and are passed in over an authenticated SSH reverse tunnel.':
    'API 키는 이 컴퓨터의 메모리에만 보관되며 인증된 SSH 리버스 터널을 통해 전달됩니다.',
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
  'Direct VPS mode (Advanced)': 'Direct VPS 모드 (고급)',
  'Run 1 profile directly on this server without a KVM microVM.':
    'KVM 마이크로 VM 없이 이 서버에서 1개 프로필을 직접 실행합니다.',
  'Direct VPS mode (1 profile per VPS): runs directly on the server with Vault proxy on this computer & Request journal, .git/hooks quarantine, Terminal, Files, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Uses the VPS network directly; microVM sizing, disk encryption & hardware Device Identity require KVM.':
    'Direct VPS 모드(VPS당 1개 프로필): 이 컴퓨터의 Vault 프록시 및 요청 저널, .git/hooks 격리, 터미널, 파일, 포트, 프로세스, Vault, AI 에이전트 및 사용자 공간 Camoufox 브라우저와 함께 서버에서 직접 실행됩니다. VPS 네트워크를 직접 사용하며 마이크로 VM 리소스 설정, 디스크 암호화 및 하드웨어 Device Identity는 KVM이 필요합니다.',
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
  'Could not add the app’s key on «{name}».':
    '“{name}”에 앱의 키를 추가하지 못했습니다.',
  'The server did not accept this password.':
    '서버가 이 비밀번호를 받아들이지 않았습니다.',
  '«{name}» does not accept passwords. Add the app’s key to ~/.ssh/authorized_keys on the server yourself.':
    '“{name}”은(는) 비밀번호를 받지 않습니다. 앱의 키를 서버의 ~/.ssh/authorized_keys에 직접 추가하세요.',
  '«{name}» shows a different identity than at the first connection, so the app does not log in. If the server was reinstalled, remove it and add it again.':
    '“{name}”의 신원이 처음 연결했을 때와 달라서 앱이 로그인하지 않습니다. 서버를 다시 설치했다면 서버를 제거한 뒤 다시 추가하세요.',
  'Nothing answers at the address of «{name}». Check the host and the port.':
    '“{name}”의 주소에서 응답이 없습니다. 호스트와 포트를 확인하세요.',
  'Could not reach «{name}» through its proxy or tunnel.':
    '“{name}”의 프록시나 터널을 통해 연결하지 못했습니다.',
  'The key was added, but «{name}» still does not accept it. Its SSH settings may read keys from another place.':
    '키를 추가했지만 “{name}”이(가) 아직 받아들이지 않습니다. SSH 설정이 다른 곳에서 키를 읽고 있을 수 있습니다.',
  'Enter the password on one line.':
    '비밀번호를 한 줄로 입력하세요.',
  'Could not log in to «{name}» to add the app’s key.':
    '앱의 키를 추가하려고 “{name}”에 로그인하지 못했습니다.',
  'The server does not accept the app’s key yet':
    '서버가 아직 앱의 키를 받아들이지 않습니다',
  'The server accepts keys only, and not the app’s key yet':
    '서버가 키만 받으며 아직 앱의 키가 없습니다',
  'The server’s identity changed since the first connection':
    '서버의 신원이 처음 연결 이후 바뀌었습니다',
  'Nothing answers at this address and port':
    '이 주소와 포트에서 응답이 없습니다',
  'Add the app’s key to the server':
    '서버에 앱의 키 추가',
  'Password of {user} on {host}':
    '{host}의 {user} 비밀번호',
  'Used for this one login only, never saved.':
    '이번 로그인에만 쓰이며 저장되지 않습니다.',
  'Add key':
    '키 추가',
  'The server accepts keys only. Add this key to ~/.ssh/authorized_keys of {user} on the server, then check it:':
    '서버는 키만 받습니다. 이 키를 서버에 있는 {user}의 ~/.ssh/authorized_keys에 추가한 뒤 확인하세요:',
  'The server accepts keys only. Add {path} to ~/.ssh/authorized_keys of {user} on the server, then check it.':
    '서버는 키만 받습니다. {path}을(를) 서버에 있는 {user}의 ~/.ssh/authorized_keys에 추가한 뒤 확인하세요.',
  'A key kept in {store}; the app adds it to the server itself. Its public half:':
    '{store}에 보관된 키입니다. 앱이 직접 서버에 추가합니다. 공개 부분:',
  'Copy the fingerprint':
    '지문 복사',
  'Compare it with your hosting provider’s console, or run on the server:':
    '호스팅 업체 콘솔에 표시된 값과 비교하거나 서버에서 실행하세요:',
  'Copy the command':
    '명령 복사',
  'The app has not reached this server yet: check it first.':
    '앱이 아직 이 서버에 연결한 적이 없습니다. 먼저 확인하세요.',
  'Is this your server?':
    '내 서버가 맞나요?',
  'Confirmed: this is your server':
    '확인됨: 내 서버입니다',
  'This is my server':
    '내 서버가 맞습니다',
  'The server does not accept the app’s key yet. The app can log in once and add it.':
    '서버가 아직 앱의 키를 받아들이지 않습니다. 앱이 한 번 로그인해 키를 추가할 수 있습니다.',
  'Log in once with':
    '한 번 로그인할 방법',
  'My SSH key':
    '내 SSH 키',
  'Logging in to {host} and adding the key…':
    '{host}에 로그인해 키를 추가하는 중…',
  'Key pair in {sshDir}':
    '{sshDir}의 키 쌍',
  'No key pairs in {sshDir}':
    '{sshDir}에 키 쌍이 없습니다',
  'Loading…':
    '불러오는 중…',
  'Only this key is offered; your SSH agent is not used.':
    '이 키만 사용하며 SSH 에이전트는 사용하지 않습니다.',
  'System, fixes, the app’s part, login keys and the server’s identity':
    '시스템, 해결 방법, 앱 구성 요소, 로그인 키와 서버 신원',
  'Copy the public key':
    '공개 키 복사',
  'Server’s identity':
    '서버 신원',
  'Its host key, pinned at the first connection: the app talks only to the server that has it.':
    '첫 연결 때 고정한 호스트 키입니다. 앱은 이 키를 가진 서버와만 통신합니다.',
  'What the server said':
    '서버의 응답',
  'On a server with virtualization each profile runs as its own virtual machine; on any other Linux server one profile runs directly (Direct VPS mode).':
    '가상화가 있는 서버에서는 프로필마다 자체 가상 머신에서 실행되고, 다른 Linux 서버에서는 프로필 하나가 직접 실행됩니다(Direct VPS 모드).',
  'No servers yet. Add a Linux server you rent: with virtualization it runs several profiles, each in its own virtual machine; without it, one profile.':
    '아직 서버가 없습니다. 임대한 Linux 서버를 추가하세요. 가상화가 있으면 여러 프로필을 각각의 가상 머신에서, 없으면 프로필 하나를 실행합니다.',
  'Add the key':
    '키 추가',
  'No hardware virtualization (KVM)':
    '하드웨어 가상화(KVM) 없음',
  'The server has no /dev/kvm, so profiles cannot run as separate virtual machines here; they run in Direct VPS mode instead. For virtual machines, choose a plan with KVM.':
    '서버에 /dev/kvm이 없어 여기서는 프로필을 별도의 가상 머신으로 실행할 수 없습니다. 대신 Direct VPS 모드로 실행됩니다. 가상 머신이 필요하면 KVM이 있는 요금제를 고르세요.',
  'The server has no /dev/kvm: profiles cannot run as separate virtual machines here. Choose a dedicated server or a plan with KVM.':
    '서버에 /dev/kvm이 없습니다. 여기서는 프로필을 별도의 가상 머신으로 실행할 수 없습니다. 전용 서버나 KVM이 있는 요금제를 고르세요.',
  'Virtualization not allowed for {user}':
    '{user}에게 가상화가 허용되지 않음',
  'The server has KVM, but {user} may not use it. Add {user} to the kvm group, then log in again:':
    '서버에 KVM이 있지만 {user}는 사용할 수 없습니다. {user}를 kvm 그룹에 추가한 뒤 다시 로그인하세요:',
  'Machines would stop when you log out':
    '로그아웃하면 머신이 멈춥니다',
  'Installing the app’s part turns this off (Linux calls it «lingering»). If the server refuses, run for {user}:':
    '앱 구성 요소를 설치하면 해결됩니다(Linux에서는 “lingering”이라고 합니다). 서버가 거부하면 {user}에 대해 실행하세요:',
  'Add it once with the server’s password or your SSH key.':
    '서버 비밀번호나 내 SSH 키로 한 번 추가하세요.',
  'Add it once with your SSH key.':
    '내 SSH 키로 한 번 추가하세요.',
  'If the server was reinstalled, remove it and add it again.':
    '서버를 다시 설치했다면 삭제한 뒤 다시 추가하세요.',
  'Each profile runs here as its own virtual machine.':
    '여기서는 프로필마다 자체 가상 머신에서 실행됩니다.',
  'This server has no virtualization, so a profile runs directly on it (Direct VPS mode): one profile per server.':
    '이 서버에는 가상화가 없어 프로필이 서버에서 직접 실행됩니다(Direct VPS 모드): 서버당 프로필 하나.',
  'Profiles cannot run on this server':
    '이 서버에서는 프로필을 실행할 수 없습니다',
  'What to change is under «More».':
    '바꿀 내용은 «더 보기»에 있습니다.',
  'Install the app’s part on the server to run profiles here':
    '여기서 프로필을 실행하려면 서버에 앱 구성 요소를 설치하세요',
  'Almost ready':
    '거의 준비됨',
  'Ready in Direct VPS mode':
    'Direct VPS 모드로 준비됨',
  'Profiles cannot run here':
    '여기서는 프로필을 실행할 수 없습니다',
  'Part not installed':
    '구성 요소가 설치되지 않음',
  'Ready · Direct VPS':
    '준비됨 · Direct VPS',
  'Confirm that this is your server first: nothing was sent to it.':
    '먼저 내 서버인지 확인하세요. 서버에 아무것도 보내지 않았습니다.',
  '«{name}» did not accept this key.':
    '«{name}»이(가) 이 키를 받아들이지 않았습니다.',

  // Remote server updates and profile badges.
  'This server has a newer server part ({installed}) than this app ({app}): update anclav.': '이 서버의 서버 구성 요소({installed})가 이 앱({app})보다 최신입니다: anclav를 업데이트하세요.',
  'This server has the server part {installed}, this app carries {app}: update the server part in Settings → Integrations → Remote servers, then start the machine.': '이 서버의 서버 구성 요소는 {installed}이고 이 앱은 {app}입니다: 설정 → 연동 → 원격 서버에서 서버 구성 요소를 업데이트한 뒤 머신을 시작하세요.',
  'Remote server': '원격 서버',
  'Remote profile': '원격 프로필',
  'Disk space used on the server hosting this profile': '이 프로필을 호스팅하는 서버에서 사용 중인 디스크 공간',
  'Direct VPS · check server to read disk': 'Direct VPS · 디스크를 읽으려면 서버 확인',
  'Update server': '서버 업데이트',
  'Open servers': '서버 열기',
  'Updating…': '업데이트 중…',
  'Check every server for a newer server part': '모든 서버에서 새 서버 구성 요소 확인',
  'Server part {v} is available.': '서버 구성 요소 {v}을(를) 사용할 수 있습니다.',
  'Server part updated.': '서버 구성 요소가 업데이트되었습니다.',
  'Server part updated. Restarting machine…': '서버 구성 요소가 업데이트되었습니다. 머신을 재시작하는 중…',
  'Update server part and restart machine?': '서버 구성 요소를 업데이트하고 머신을 재시작할까요?',
  'Update & restart': '업데이트 및 재시작',
  'This updates the server part to {version} and restarts {name} automatically right after.': '서버 구성 요소를 {version}(으)로 업데이트한 직후 {name}을(를) 자동으로 재시작합니다.',
  'The running terminal and active task will stop.': '실행 중인 터미널과 진행 중인 작업이 중지됩니다.',
  'The running terminal will stop.': '실행 중인 터미널이 중지됩니다.',
  'The active task will stop.': '진행 중인 작업이 중지됩니다.',
  'Server part update available ({version})': '서버 구성 요소 업데이트 가능({version})',
  'Installed: {installed}. Update before restarting this machine.': '설치됨: {installed}. 이 머신을 재시작하기 전에 업데이트하세요.',
  'Update the server part to match this version of anclav.': '이 버전의 anclav에 맞게 서버 구성 요소를 업데이트하세요.',
  'Could not reach any server to check for updates.': '업데이트를 확인할 수 있는 서버에 연결하지 못했습니다.',
  'Checked reachable servers: all up to date ({n} unreachable).': '연결 가능한 서버를 확인했습니다: 모두 최신 상태입니다({n}대 연결 불가).',
  'All servers are up to date.': '모든 서버가 최신 상태입니다.',
  '{n} server update available.|{n} server updates available.': '서버 업데이트 {n}개를 사용할 수 있습니다.',
  'Server pages': '서버 페이지',
}
