/* Korean for the core's failures (`shared/core-errors.ts`; part of `../ko.ts`). */
export const koErrors: Record<string, string> = {
  'Something went wrong.': '문제가 발생했습니다.',
  'Something went wrong inside the app.': '앱 내부에서 문제가 발생했습니다.',
  'This profile is not there any more.': '이 프로필은 더 이상 존재하지 않습니다.',
  'A profile named «{name}» exists already.': '“{name}” 이름의 프로필이 이미 있습니다.',
  'Give the profile a name.': '프로필 이름을 입력하세요.',
  'A profile name is at most {max} characters.': '프로필 이름은 최대 {max}자입니다.',
  'A profile name cannot hold line breaks or other control characters.':
    '프로필 이름에는 줄바꿈이나 기타 제어 문자를 포함할 수 없습니다.',
  'Up to 63 lowercase letters, digits and «-», not first or last.':
    '소문자, 숫자, “-”만 최대 63자까지 사용할 수 있으며, “-”로 시작하거나 끝날 수 없습니다.',
  'Up to 32 lowercase letters, digits, «-» and «_», starting with a letter.':
    '문자로 시작하며 소문자, 숫자, “-”, “_”만 최대 32자까지 사용할 수 있습니다.',
  '«{name}» is a system account: choose another name.': '“{name}”은(는) 시스템 계정입니다. 다른 이름을 선택하세요.',
  'Not a time zone, such as Europe/Berlin or UTC.': '유효한 시간대가 아닙니다. 예: Europe/Berlin 또는 UTC.',
  'Not a language setting, such as en_US.UTF-8.': '유효한 언어 설정이 아닙니다. 예: en_US.UTF-8.',
  'Cores must be between 1 and {max}.': '코어 수는 1에서 {max} 사이여야 합니다.',
  'Memory must be between {min} and {max}.': '메모리는 {min}에서 {max} 사이여야 합니다.',
  'The disk must be between {min} and {max}.': '디스크 크기는 {min}에서 {max} 사이여야 합니다.',
  'The disk is {have} and cannot shrink to {want}: what was written to it stays.':
    '디스크가 {have}이므로 {want}(으)로 줄일 수 없습니다. 기록된 데이터는 유지됩니다.',
  'This CPU model is not in the list.': '목록에 없는 CPU 모델입니다.',
  'Implementer 0x61 is Apple: the machine would show who made this computer.':
    '제조사 코드 0x61은 Apple입니다. 머신에 이 컴퓨터 제조사가 노출됩니다.',
  'The machine is running: stop it first.': '머신이 실행 중입니다. 먼저 중지하세요.',
  'The machine is stopped: start it first.': '머신이 중지되어 있습니다. 먼저 시작하세요.',
  'The machine did not answer in time.': '머신이 제시간에 응답하지 않았습니다.',
  'The machine is already starting or stopping.': '머신이 이미 시작 중이거나 중지 중입니다.',
  'The machine takes this change only when it starts again. Nothing was changed.': '이 변경은 머신이 다시 시작될 때만 적용됩니다. 아무것도 바뀌지 않았습니다.',
  'The machine was started by an older version of anclav: it can do this once it starts again (on a server, once its server part is updated in Settings → Integrations → Remote servers).':
    '이 머신은 이전 버전의 anclav로 시작되었습니다. 다시 시작하면 이 작업을 할 수 있습니다(서버에서는 설정 → 연동 → 원격 서버에서 서버 구성 요소를 업데이트한 뒤).',
  'This machine was started by an older version of anclav. Restart it to open the browser.':
    '이 머신은 이전 버전의 anclav로 시작되었습니다. 브라우저를 열려면 다시 시작하세요.',
  'The browser is not installed in this profile: install it in its Browser tab.':
    '이 프로필에 브라우저가 설치되어 있지 않습니다. 브라우저 탭에서 설치하세요.',
  'The machine started without the browser: restart it to use the browser.':
    '머신이 브라우저 없이 시작되었습니다. 브라우저를 사용하려면 재시작하세요.',
  'The part of anclav that runs machines is missing ({path}). Install anclav again.':
    '머신을 실행하는 anclav 구성 요소가 누락되었습니다({path}). anclav를 다시 설치하세요.',
  'A part of anclav that ssh needs is missing ({path}). Install anclav again.':
    'ssh에 필요한 anclav 구성 요소가 누락되었습니다({path}). anclav를 다시 설치하세요.',
  'The machine did not start.': '머신이 시작되지 않았습니다.',
  'The last sync of {projects} did not finish: its newest changes are only on the machine’s disk. Start and stop the machine to sync them.':
    '{projects}의 마지막 동기화가 완료되지 않았습니다. 최신 변경 사항은 머신 디스크에만 있습니다. 머신을 시작했다가 중지하여 동기화하세요.',
  'anclav cannot tell whether this profile’s last project sync finished: its disk is encrypted and locked. Start the machine and stop it to sync, then delete it. To delete it anyway, run «anclav rm {id} --force» in a terminal: changes not yet synced to this computer are lost.':
    '이 프로필의 디스크가 암호화되어 잠겨 있어 마지막 프로젝트 동기화가 끝났는지 anclav가 알 수 없습니다. 머신을 시작했다가 중지해 동기화한 뒤 삭제하세요. 그래도 삭제하려면 터미널에서 «anclav rm {id} --force»를 실행하세요. 이 컴퓨터로 아직 동기화되지 않은 변경 사항은 사라집니다.',
  'This data was changed by a newer anclav (data format {format}; this one knows up to {own}), so nothing was changed. Update anclav. To go back to this version on purpose, run «anclav doctor --downgrade-data» in a terminal: what only the newer version knows is then lost.':
    '이 데이터는 더 새로운 anclav가 변경했습니다(데이터 형식 {format}, 이 버전은 {own}까지 지원). 그래서 아무것도 변경하지 않았습니다. anclav를 업데이트하세요. 이 버전으로 일부러 되돌리려면 터미널에서 «anclav doctor --downgrade-data»를 실행하세요. 새 버전만 아는 내용은 사라집니다.',
  'anclav cannot read its settings file ({file}), so machines are not started and their routes are not checked. Fix the file (a copy is kept beside it), or update anclav if a newer version wrote it. Removing it instead turns the global entry hop and every other setting back to the defaults.':
    'anclav가 설정 파일({file})을 읽을 수 없어 머신을 시작하지 않고 경로도 확인하지 않습니다. 파일을 고치거나(옆에 사본이 보관됨), 더 새로운 버전이 쓴 경우 anclav를 업데이트하세요. 대신 파일을 삭제하면 전역 진입 홉과 다른 모든 설정이 기본값으로 돌아갑니다.',
  'Another anclav is moving your secrets or changing how they are kept. Try again when it finishes.':
    '다른 anclav 프로세스가 비밀 정보를 옮기거나 보관 방식을 바꾸고 있습니다. 끝난 뒤 다시 시도하세요.',
  'Some profile folders cannot be read ({folders}), so nothing was removed.':
    '일부 프로필 폴더({folders})를 읽을 수 없어 아무것도 제거하지 않았습니다.',
  'There is no project «{name}» any more.': '프로젝트 “{name}”이(가) 더 이상 존재하지 않습니다.',
  'A project name is 1–64 letters, digits, «.», «_» or «-», not starting with «.».':
    '프로젝트 이름은 “.”으로 시작하지 않는 1~64자의 영문자, 숫자, “.”, “_”, “-”여야 합니다.',
  'The project’s folder must be a full path.': '프로젝트 폴더는 전체 경로여야 합니다.',
  '«{path}» is not there any more.': '“{path}”이(가) 더 이상 존재하지 않습니다.',
  '«{path}» is not a folder.': '“{path}”은(는) 폴더가 아닙니다.',
  'A name to skip is a name, *.ext or prefix*, without «/».': '건너뛸 이름은 “/” 없이 이름, *.ext 또는 prefix* 형식이어야 합니다.',
  'The profile has a project named «{name}» already.': '프로필에 “{name}” 이름의 프로젝트가 이미 있습니다.',
  '{folder} is inside the folder of project «{project}», or holds it.':
    '{folder}이(가) 프로젝트 “{project}”의 폴더 내부에 있거나 이를 포함합니다.',
  '{folder} holds your whole home folder: choose a folder inside it.':
    '{folder}에 홈 폴더 전체가 포함되어 있습니다. 그 안의 하위 폴더를 선택하세요.',
  'A project cannot be inside anclav’s own data or hold it.':
    '프로젝트는 anclav 자체 데이터 폴더 내부에 있거나 이를 포함할 수 없습니다.',
  '{folder} holds keys or the system’s data: choose another folder.':
    '{folder}에 키 또는 시스템 데이터가 들어 있습니다. 다른 폴더를 선택하세요.',
  'Choose the folder again.': '폴더를 다시 선택하세요.',
  '«{path}» is not a file of the project.': '“{path}”은(는) 이 프로젝트의 파일이 아닙니다.',
  'Finder could not show it.': 'Finder에서 표시할 수 없습니다.',
  'File Explorer could not show it.': '파일 탐색기에서 표시할 수 없습니다.',
  'The file manager could not show it.': '파일 관리자에서 표시할 수 없습니다.',
  'No «*.» needed: {host} blocks every name under it already.': '“*.”는 필요 없습니다. {host}가 하위 도메인 전체를 이미 차단합니다.',
  'Type a host name of two parts or more, such as telemetry.example.com.':
    'telemetry.example.com처럼 두 부분 이상으로 된 호스트명을 입력하세요.',
  '{host} is too broad to block: it is a public suffix or holds a coding tool’s own service. Name the telemetry host itself.':
    '{host}은(는) 범위가 너무 넓어 차단할 수 없습니다(공용 접미사이거나 코딩 도구 자체 서비스). 텔레메트리 호스트를 직접 지정하세요.',
  'An environment variable is NAME=value in plain characters.':
    '환경 변수는 일반 문자로 된 NAME=value 형식이어야 합니다.',
  '{host} is blocked by the {preset} preset: turn the preset off to allow it.':
    '{host}은(는) {preset} 프리셋에 의해 차단됩니다. 허용하려면 해당 프리셋을 끄세요.',
  '{host} is not on the block list.': '{host}은(는) 차단 목록에 없습니다.',
  'Type the proxy’s address as host:port.': '프록시 주소를 host:port 형식으로 입력하세요.',
  'The proxy’s host must be a host name or an IP address.': '프록시 호스트는 호스트명 또는 IP 주소여야 합니다.',
  'The proxy’s port must be between 1 and 65535.': '프록시 포트는 1에서 65535 사이여야 합니다.',
  'The user and password must be 1–255 characters without control characters.':
    '사용자와 비밀번호는 제어 문자 없이 1~255자여야 합니다.',
  'Type the password for this user.': '이 사용자의 비밀번호를 입력하세요.',
  'Paste a proxy line: there is nothing to read.': '프록시 문자열을 붙여 넣으세요. 읽을 내용이 없습니다.',
  'Paste one line: the text has several.': '한 줄만 붙여 넣으세요. 텍스트가 여러 줄입니다.',
  'The proxy type must be http://, socks5://, socks5h:// or socks://.':
    '프록시 유형은 http://, socks5://, socks5h:// 또는 socks://여야 합니다.',
  'https:// proxies are not supported: use http:// or socks5://.':
    'https:// 프록시는 지원되지 않습니다. http:// 또는 socks5://를 사용하세요.',
  'The line has no port: add it as host:port.': '포트가 없습니다. host:port 형식으로 추가하세요.',
  'A % in the user or password needs two hex digits after it; a % itself is %25.':
    '사용자나 비밀번호의 % 뒤에는 16진수 두 자리가 와야 합니다. % 문자 자체는 %25로 작성하세요.',
  'The line is not like host:port, user:pass@host:port or host:port:user:pass.':
    'host:port, user:pass@host:port 또는 host:port:user:pass 형식이 아닙니다.',
  'The password was given twice.': '비밀번호가 두 번 입력되었습니다.',
  'The exit’s password or keys are missing from the secret store: set the exit again.':
    '시크릿 저장소에 출구의 비밀번호나 키가 없습니다. 출구를 다시 설정하세요.',
  'This WireGuard file cannot be used: {problem}': '이 WireGuard 파일은 사용할 수 없습니다: {problem}',
  'This screen size is not one the browser offers.': '브라우저가 지원하는 화면 크기가 아닙니다.',
  'A page to open must be an http or https address.': '열려는 페이지는 http 또는 https 주소여야 합니다.',
  'The browser’s screen is closed.': '브라우저 화면이 닫혀 있습니다.',
  'An API key is 8–512 letters, digits and «_ - . : /», on one line.':
    'API 키는 한 줄로 된 8~512자의 영문자, 숫자 및 “_ - . : /”여야 합니다.',
  '{harness} reads no API key: it can only sign in.': '{harness}은(는) API 키를 사용하지 않으며 로그인만 지원합니다.',
  '{harness} is not installed in this profile.': '이 프로필에 {harness}이(가) 설치되어 있지 않습니다.',
  'The terminal has ended.': '터미널이 종료되었습니다.',
  'Terminal did not open.': '터미널이 열리지 않았습니다.',
  'The clipboard could not be read.': '클립보드를 읽지 못했습니다.',
  'Keep the log at least a day.': '로그는 최소 하루 이상 보관해야 합니다.',
  'The machine has no way out to the network.': '머신에 네트워크 출구가 없습니다.',
  'The machine could not be set up.': '머신을 설정하지 못했습니다.',
  'The machine’s network stopped: nothing it sends gets out. Restart the machine.':
    '머신의 네트워크가 중지되어 외부로 나가는 트래픽이 없습니다. 머신을 재시작하세요.',
  'The part of anclav that runs the machine stopped unexpectedly. Restart the machine.':
    '머신을 실행하는 anclav 구성 요소가 예기치 않게 중지되었습니다. 머신을 재시작하세요.',
  'The system in the machine did not answer as it started. Restart the machine.':
    '머신 내부 시스템이 시작 중 응답하지 않았습니다. 머신을 재시작하세요.',
  'The system in the machine could not start what anclav needs. Restart the machine.':
    '머신 내부 시스템이 anclav에 필요한 항목을 시작하지 못했습니다. 머신을 재시작하세요.',
  'The machine stopped as it started.': '머신이 시작 도중 중지되었습니다.',
  'anclav could not read how this machine stands.': 'anclav가 이 머신의 상태를 읽지 못했습니다.',
  'The project is larger than its limit of {limit} GB.': '프로젝트가 제한 크기({limit} GB)를 초과했습니다.',
  'This computer’s disk is nearly full: the sync waits for space.':
    '이 컴퓨터의 디스크 공간이 거의 가득 찼습니다. 공간이 확보될 때까지 동기화가 대기합니다.',
  '«{path}» changed differently on both sides: settle it with git on one side.':
    '“{path}”이(가) 양쪽에서 다르게 변경되었습니다. 한쪽에서 git으로 정리하세요.',
  'The sync cannot reach the machine; it tries again.': '동기화가 머신에 연결할 수 없어 다시 시도합니다.',
  'The sync with the machine broke off; it tries again.': '머신과의 동기화가 끊어져 다시 시도합니다.',
  'The sync stopped working. Restart the machine.': '동기화가 작동하지 않습니다. 머신을 재시작하세요.',
  'The project folder on this computer is missing or empty: nothing is synced, and nothing in the machine is deleted, until it is back.':
    '이 컴퓨터의 프로젝트 폴더가 없거나 비어 있습니다. 돌아올 때까지 아무것도 동기화되지 않고 머신의 파일도 삭제되지 않습니다.',
  'Another folder, without most of the project’s files, is where the project folder was on this computer: nothing is synced, and nothing in the machine is deleted, until the project folder is back.':
    '이 컴퓨터에서 프로젝트 폴더가 있던 자리에 프로젝트 파일 대부분이 없는 다른 폴더가 있습니다. 프로젝트 폴더가 돌아올 때까지 아무것도 동기화되지 않고 머신의 파일도 삭제되지 않습니다.',
  '«{path}» from this computer is not in the machine yet, so the git objects it replaces are kept there until it is.':
    '이 컴퓨터의 «{path}»이(가) 아직 머신에 없어서, 그것이 대체하는 git 객체는 도착할 때까지 머신에 남습니다.',
  '«{path}» from the machine is not on this computer yet, so the git objects it replaces are kept here until it is.':
    '머신의 «{path}»이(가) 아직 이 컴퓨터에 없어서, 그것이 대체하는 git 객체는 도착할 때까지 이 컴퓨터에 남습니다.',
  '{n} file deleted on this computer is not deleted in the machine yet: so much at once may be a folder not fully there. If it stays deleted for 10 minutes, the machine follows.|{n} files deleted on this computer are not deleted in the machine yet: so many at once may be a folder not fully there. If they stay deleted for 10 minutes, the machine follows.':
    '이 컴퓨터에서 삭제한 파일 {n}개가 아직 머신에서는 삭제되지 않았습니다. 한 번에 이렇게 많으면 폴더가 다 보이지 않는 것일 수 있습니다. 10분 동안 삭제된 상태로 남으면 머신도 따라갑니다.',
  '{n} file the machine deleted is not deleted on this computer yet: so much at once may be a project being cloned again. If it stays deleted for 10 minutes, this computer follows, keeping a copy in the project’s recovery folder.|{n} files the machine deleted are not deleted on this computer yet: so many at once may be a project being cloned again. If they stay deleted for 10 minutes, this computer follows, keeping copies in the project’s recovery folder.':
    '머신이 삭제한 파일 {n}개가 아직 이 컴퓨터에서는 삭제되지 않았습니다. 한 번에 이렇게 많으면 프로젝트를 다시 클론하는 중일 수 있습니다. 10분 동안 삭제된 상태로 남으면 이 컴퓨터도 따라가며, 사본은 프로젝트의 복구 폴더에 남습니다.',
  '«{path}» could not be synced: the machine’s disk is full. It is tried again later.':
    '«{path}»을(를) 동기화하지 못했습니다: 머신의 디스크가 가득 찼습니다. 나중에 다시 시도합니다.',
  '«{path}» could not be synced: this computer’s disk is full. It is tried again later.':
    '«{path}»을(를) 동기화하지 못했습니다: 이 컴퓨터의 디스크가 가득 찼습니다. 나중에 다시 시도합니다.',
  '«{path}» could not be synced: its name is too long for the machine. Rename it on this computer.':
    '«{path}»을(를) 동기화하지 못했습니다: 이름이 머신에 비해 너무 깁니다. 이 컴퓨터에서 이름을 바꾸세요.',
  '«{path}» could not be synced: its name is too long for this computer. Rename it in the machine.':
    '«{path}»을(를) 동기화하지 못했습니다: 이름이 이 컴퓨터에 비해 너무 깁니다. 머신에서 이름을 바꾸세요.',
  '«{path}» could not be synced: the machine may not write there.':
    '«{path}»을(를) 동기화하지 못했습니다: 머신이 그 위치에 쓸 수 없습니다.',
  '«{path}» could not be synced: this computer does not allow writing there.':
    '«{path}»을(를) 동기화하지 못했습니다: 이 컴퓨터가 그 위치에 쓰기를 허용하지 않습니다.',
  '«{path}» was not deleted or replaced on this computer: the copies kept of what the machine changed in the last day are full. Look at them in the project’s recovery folder.':
    '«{path}»이(가) 이 컴퓨터에서 삭제되거나 교체되지 않았습니다: 머신이 지난 하루 동안 바꾼 것의 사본 공간이 가득 찼습니다. 프로젝트의 복구 폴더에서 확인하세요.',
  '«{path}» was not deleted or replaced on this computer: it is larger than the copies kept of what the machine changes may be, so it could not be kept. If that is what you meant, delete or replace it on this computer yourself.':
    '«{path}»이(가) 이 컴퓨터에서 삭제되거나 교체되지 않았습니다: 머신이 바꾸는 것의 사본이 차지할 수 있는 공간보다 커서 사본을 남길 수 없습니다. 의도한 것이라면 이 컴퓨터에서 직접 삭제하거나 교체하세요.',
  '«{path}» could not be synced; it is tried again later.':
    '«{path}»을(를) 동기화하지 못했습니다. 나중에 다시 시도합니다.',
  'Your account on this computer could not be read, so nothing is synced.':
    '이 컴퓨터의 사용자 계정을 읽을 수 없어 동기화되지 않습니다.',
  'A name is 1–32 lower-case letters, digits and «-», starting with a letter.':
    '이름은 문자로 시작하는 1~32자의 소문자, 숫자, “-”여야 합니다.',
  'The address must be https, without a login, query or fragment.': '주소는 로그인 정보, 쿼리, 프래그먼트 없는 https여야 합니다.',
  'This address is on this computer or its network: choose that place.':
    '이 주소는 이 컴퓨터 또는 로컬 네트워크에 있습니다. 해당 위치를 선택하세요.',
  'Plain http only to a server on this computer or in its network, with its port.':
    '일반 http는 포트가 지정된 이 컴퓨터 또는 로컬 네트워크의 서버에만 허용됩니다.',
  'The address is not where the chosen place says.': '주소가 선택한 위치와 일치하지 않습니다.',
  'A model id is letters, digits and «. _ : / @ + -».': '모델 ID는 영문자, 숫자 및 “. _ : / @ + -”만 사용할 수 있습니다.',
  'Too many models for one endpoint.': '단일 엔드포인트에 모델이 너무 많습니다.',
  'Too many endpoints in this profile.': '이 프로필에 엔드포인트가 너무 많습니다.',
  'The profile already has an endpoint with this name.': '프로필에 이 이름의 엔드포인트가 이미 있습니다.',
  'Another server of this computer or its network uses this port.': '이 컴퓨터 또는 네트워크의 다른 서버가 이 포트를 사용 중입니다.',
  'Claude Code speaks only the Anthropic API.': 'Claude Code는 Anthropic API만 지원합니다.',
  'A header name uses letters, digits and «-»; its value must be plain ASCII.': '헤더 이름은 영문자, 숫자, «-»만 허용되며 값은 일반 ASCII여야 합니다.',
  'Too many custom headers for one endpoint.': '하나의 엔드포인트에 사용자 지정 헤더가 너무 많습니다.',
  'The endpoint answered with something that is not a model list.': '엔드포인트가 모델 목록 형식이 아닌 응답을 반환했습니다.',
  'No such endpoint.': '해당 엔드포인트가 없습니다.',
  'Claude Code uses this endpoint: switch it to Anthropic first.':
    'Claude Code가 이 엔드포인트를 사용 중입니다. 먼저 Anthropic으로 전환하세요.',
  'A name is capital letters, digits and «_», starting with a letter.':
    '이름은 문자로 시작하는 대문자, 숫자, “_”여야 합니다.',
  'This variable belongs to the system: choose another name.': '시스템 변수입니다. 다른 이름을 선택하세요.',
  'This variable is set by a provider’s or an endpoint’s key.': '프로바이더 또는 엔드포인트의 키로 설정되는 변수입니다.',
  'A value is visible characters on one line, without spaces.': '값은 공백 없이 한 줄의 표시 가능한 문자여야 합니다.',
  'This folder is not there any more.': '이 폴더는 더 이상 존재하지 않습니다.',
  'A folder named «{name}» exists already.': '“{name}” 이름의 폴더가 이미 있습니다.',
  'Give the folder a name.': '폴더 이름을 입력하세요.',
  'A folder name is at most {max} characters.': '폴더 이름은 최대 {max}자입니다.',
  'A folder name cannot hold line breaks or other control characters.':
    '폴더 이름에는 줄바꿈이나 기타 제어 문자를 포함할 수 없습니다.',
  'Choose one of the folder colours.': '폴더 색상을 선택하세요.',
  'You can keep at most {max} folders.': '폴더는 최대 {max}개까지 만들 수 있습니다.',
  'This template is not there any more.': '이 템플릿은 더 이상 존재하지 않습니다.',
  'A template named «{name}» exists already.': '“{name}” 이름의 템플릿이 이미 있습니다.',
  'Give the template a name.': '템플릿 이름을 입력하세요.',
  'A template name is at most {max} characters.': '템플릿 이름은 최대 {max}자입니다.',
  'A template name cannot hold line breaks or other control characters.':
    '템플릿 이름에는 줄바꿈이나 기타 제어 문자를 포함할 수 없습니다.',
  'You can keep at most {max} templates.': '템플릿은 최대 {max}개까지 저장할 수 있습니다.',
  'The pinned IP must be a valid IPv4 or IPv6 address.': '고정할 IP는 유효한 IPv4 또는 IPv6 주소여야 합니다.',
  'The pinned country must be a two-letter country code.': '고정할 국가는 두 글자 국가 코드여야 합니다.',
  'The computer bridge trust digest must be 64 lowercase hexadecimal characters.': '컴퓨터 브리지 신뢰 다이제스트는 64자의 소문자 16진수여야 합니다.',
  'Build scripts changed since the last scan. Review the updated scripts and approve again.': '마지막 스캔 이후 빌드 스크립트가 변경되었습니다. 업데이트된 스크립트를 확인한 뒤 다시 승인하세요.',
  '«{tool}» is not a program name.': '«{tool}»은(는) 프로그램 이름이 아닙니다.',
  'The target address must be an http or https address.': '대상 주소는 http 또는 https 주소여야 합니다.',
  'Too many cookies in the session transfer.': '세션 전송에 포함된 쿠키가 너무 많습니다.',
  'The session transfer payload is too large.': '세션 전송 데이터가 너무 큽니다.',
  'The session transfer contains an invalid cookie.': '세션 전송에 유효하지 않은 쿠키가 포함되어 있습니다.',
  'The profile’s browser did not close in time for cookie import.': '쿠키를 가져오는 시간 내에 프로필 브라우저가 닫히지 않았습니다.',
  'A Chrome extension ID must be 32 lowercase letters from a to p.': 'Chrome 확장 프로그램 ID는 a부터 p까지의 소문자 32자여야 합니다.',
  'A Firefox add-on ID must be name@domain or a UUID in curly braces.': 'Firefox 부가 기능 ID는 name@domain 형식이거나 중괄호로 묶인 UUID여야 합니다.',
  'A WireGuard exit cannot be chained over a TCP entry hop.': 'WireGuard 출구는 TCP 진입 홉을 거쳐 연결할 수 없습니다.',
  'A WireGuard exit cannot be chained over a WireGuard entry hop.': 'WireGuard 출구는 WireGuard 진입 홉을 거쳐 연결할 수 없습니다.',
  'An SSH server entry hop is not available for remote profiles.': '원격 프로필에서는 SSH 서버 진입 홉을 사용할 수 없습니다.',
  'A server identifier must be 16 lowercase hexadecimal characters.':
    '서버 식별자는 16자의 소문자 16진수여야 합니다.',
  'The SSH public key must be a single line starting with ssh-ed25519.':
    'SSH 공개 키는 ssh-ed25519로 시작하는 한 줄이어야 합니다.',
  'Could not prepare «{name}» for the server part.':
    '“{name}”에서 서버 구성 요소 설치를 준비할 수 없습니다.',
  'Could not upload the server part to «{name}».':
    '“{name}”에 서버 구성 요소를 업로드할 수 없습니다.',
  'Could not unpack the server part on «{name}».':
    '“{name}”에서 서버 구성 요소의 압축을 풀 수 없습니다.',
  'Could not install the server part on «{name}».':
    '“{name}”에 서버 구성 요소를 설치할 수 없습니다.',
  'Could not remove the server part from «{name}».':
    '“{name}”에서 서버 구성 요소를 제거할 수 없습니다.',
  'Could not create the anclav user on «{name}».':
    '“{name}”에 anclav 사용자를 만들 수 없습니다.',
  'The project contains a symlink pointing outside the project folder. Remove or replace it, then try again.':
    '프로젝트에 프로젝트 폴더 외부를 가리키는 심볼릭 링크가 포함되어 있습니다. 제거하거나 교체한 뒤 다시 시도하세요.',
  'The project contains a hard-linked file, which cannot be approved for the computer bridge. Replace it with a regular copy, then try again.':
    '프로젝트에 하드 링크된 파일이 포함되어 있어 컴퓨터 브리지로 승인할 수 없습니다. 일반 복사본으로 교체한 뒤 다시 시도하세요.',
  'The project contains a special file such as a socket or device node. Remove it from the project folder, then try again.':
    '프로젝트에 소켓이나 장치 노드 같은 특수 파일이 포함되어 있습니다. 프로젝트 폴더에서 제거한 뒤 다시 시도하세요.',
  'The project folder path is not valid for the computer bridge. Re-add the project folder and try again.':
    '프로젝트 폴더 경로가 컴퓨터 브리지에 유효하지 않습니다. 프로젝트 폴더를 다시 추가한 뒤 시도하세요.',
  'The project’s build scripts could not be read. Check that the project folder exists and is accessible, then try again.':
    '프로젝트의 빌드 스크립트를 읽을 수 없습니다. 프로젝트 폴더가 존재하고 접근 가능한지 확인한 뒤 다시 시도하세요.',
  'This external app is not supported.': '지원되지 않는 외부 앱입니다.',
  '{name} is not installed on this computer.': '이 컴퓨터에 {name}이(가) 설치되어 있지 않습니다.',
  'The folder path inside the machine is not valid.': '머신 내부의 폴더 경로가 올바르지 않습니다.',
  'Move anclav.app to Applications before connecting external apps over SSH.':
    '외부 앱을 SSH로 연결하기 전에 anclav.app을 응용 프로그램 폴더로 옮기세요.',
  'Move the anclav AppImage to a folder of your own before connecting other apps.':
    '다른 앱을 연결하기 전에 anclav AppImage를 본인 전용 폴더로 옮기세요.',
  'Start anclav from its AppImage file before connecting other apps.':
    '다른 앱을 연결하기 전에 AppImage 파일에서 anclav를 실행하세요.',
  'anclav could not write its launcher in its data folder. Make sure the folder can be written, then restart anclav.':
    'anclav가 데이터 폴더에 실행기를 쓰지 못했습니다. 폴더에 쓸 수 있는지 확인한 뒤 anclav를 다시 시작하세요.',
  'Could not open {name}.': '{name}을(를) 열 수 없습니다.',
  'Could not open the external app.': '외부 앱을 열 수 없습니다.',
  'A Hardware ID is a 32-bit hex value whose architecture digit is f, such as 0x413fd0c1.': '하드웨어 ID는 아키텍처 자릿수가 f인 32비트 16진수 값입니다(예: 0x413fd0c1).',
  'There is no VM runtime yet: import one in Settings → Machines.': '아직 VM 런타임이 없습니다. 설정 → 머신에서 가져오세요.',
  'The VM runtime was built for another version of anclav: import the new one in Settings → Machines.': '이 VM 런타임은 다른 버전의 anclav용으로 빌드되었습니다. 설정 → 머신에서 새 런타임을 가져오세요.',
  'This machine’s VM runtime has no Browser component: import the new VM runtime in Settings → Machines, then restart the machine.': '이 머신의 VM 런타임에는 브라우저 구성 요소가 없습니다. 설정 → 머신에서 새 VM 런타임을 가져온 뒤 머신을 재시작하세요.',
  'The downloaded VM runtime failed its check and was not used. Try again later.': '다운로드한 VM 런타임이 검증에 실패하여 사용되지 않았습니다. 나중에 다시 시도하세요.',
  'Not enough free disk space for the VM runtime: {need} needed, {free} free.': 'VM 런타임을 위한 디스크 여유 공간이 부족합니다(필요: {need}, 여유: {free}).',
  'Browser releases could not be found on GitHub.': 'GitHub에서 브라우저 릴리스를 찾을 수 없습니다.',
  'The browser download exceeded the allowed size limit.': '브라우저 다운로드가 허용된 크기 제한을 초과했습니다.',
  'The downloaded browser package failed its checksum check and was not used.': '다운로드한 브라우저 패키지가 체크섬 검증에 실패하여 사용되지 않았습니다.',
  'The downloaded browser file is not a valid archive.': '다운로드한 브라우저 파일은 올바른 아카이브가 아닙니다.',
  'This name belongs to a provider or an AI agent: choose another.': '이 이름은 공급자 또는 AI 에이전트가 사용 중입니다. 다른 이름을 선택하세요.',
  '{folder} holds files already: choose another place.': '{folder}에 이미 파일이 있습니다. 다른 위치를 선택하세요.',
}
