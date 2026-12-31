/* Korean for what the computer really gives the machines: a profile's
   Resources tab, its usage, idle machines, old images. */
export const koResources: Record<string, string> = {
  // Old guest images (Settings → Guest image).
  'Delete old images': '이전 이미지 삭제',
  'Delete old images automatically': '이전 이미지 자동 삭제',
  'After an import, images no machine and no profile needs are deleted.':
    '이미지를 가져온 후 어떤 머신이나 프로필도 사용하지 않는 이전 이미지를 삭제합니다.',
  'Old images': '이전 이미지',
  'Freed {size}': '{size} 확보됨',
  'Resources': '리소스',
  // Machines nobody uses (Settings → Machines, a row's state).
  'Machines': '머신',
  'Stop unused machines': '미사용 머신 자동 중지',
  'Stops machines automatically after inactivity. Tracks real network, CPU, terminal and SSH I/O, file sync, and installs — idle open terminals or background IDE connections do not keep a machine awake.':
    '일정 시간 활동이 없으면 머신을 자동으로 중지합니다. 실제 네트워크 트래픽, CPU, 터미널 및 SSH 입출력, 파일 동기화, 설치 작업을 감지하며, 켜 두기만 한 터미널이나 백그라운드 IDE 연결 때문에 계속 켜져 있지 않습니다.',
  'Auto-stop': '자동 중지',
  'Idle status': '유휴 상태',
  'Keep awake': '깨어 있는 상태 유지',
  'Keep awake enabled': '자동 중지 예외 적용됨',
  'Idle timer starts when running': '실행되면 유휴 타이머가 시작됩니다',
  'Prevent this machine from stopping automatically while idle.':
    '이 머신이 유휴 상태여도 자동으로 중지되지 않도록 합니다.',
  'Automatic stop does not apply to Direct VPS machines.':
    'Direct VPS 머신에는 자동 중지가 적용되지 않습니다.',
  'Auto-stop ready': '자동 중지 대기 중',
  'Auto-stop off': '자동 중지 꺼짐',
  'Idle': '유휴',
  'Stops in {time}': '{time} 후 중지',
  'Snoozed · stops in {time}': '연장됨 · {time} 후 중지',
  'Stopping in {time}': '{time} 후 중지됩니다',
  'Stopping soon': '곧 중지됩니다',
  'Active\u0004idle': '활성',
  'Active · {reason}': '활성 · {reason}',
  'network traffic': '네트워크 트래픽',
  'CPU {n}%': 'CPU {n}%',
  'CPU load': 'CPU 사용',
  'SSH activity': 'SSH 활동',
  'terminal input': '터미널 입력',
  'browser activity': '브라우저 활동',
  'file sync': '파일 동기화',
  'installing': '설치 중',
  'port traffic': '포트 트래픽',
  'snoozed': '연장됨',
  '{n}s': '{n}초',
  '{n}m': '{n}분',
  '{n}h': '{n}시간',
  '{h}h {m}m': '{h}시간 {m}분',
  '<1m': '1분 미만',
  '+30 min': '+30분',
  'Auto-stop warning': '자동 중지 알림',
  'No activity detected. Extend the timer or keep this machine awake.':
    '활동이 감지되지 않았습니다. 타이머를 연장하거나 깨어 있는 상태를 유지하세요.',
  'Stop after': '중지 대기 시간',
  '{n} minute|{n} minutes': '{n}분',
  'Give memory back': '메모리 반환',
  'After a few minutes unused a machine returns the memory it holds for nothing; the next browser start takes a moment longer.':
    '몇 분간 사용하지 않으면 머신이 유휴 메모리를 반환합니다. 다음 브라우저 시작 시 약간 더 걸릴 수 있습니다.',
  // What machines and the app use now.
  '{memory} · CPU {cpu} %': '{memory} · CPU {cpu}%',
  'Uses now': '현재 사용량',
  'What the machine takes of this computer’s memory and processor right now.':
    '머신이 현재 이 컴퓨터에서 사용 중인 메모리와 프로세서량입니다.',
  'The app {app} · machines {machines}': '앱 {app} · 머신 {machines}',
  // The rows that choose cores, memory and disk.
  'The machine may take the whole processor.': '머신이 전체 프로세서를 사용할 수 있습니다.',
  'More than this computer can give without slowing down.':
    '이 컴퓨터가 느려지지 않고 할당할 수 있는 범위를 초과합니다.',
  'More than this computer has free on its disk: if the machine fills it, the space runs out.':
    '이 컴퓨터의 남은 디스크 공간보다 큽니다. 머신이 디스크를 채우면 공간이 부족해집니다.',
  'Custom value…': '직접 입력…',
  'Enter a number.': '숫자를 입력하세요.',
  'Enter a whole number.': '정수를 입력하세요.',
  'Enter a number above zero.': '0보다 큰 숫자를 입력하세요.',
  'Write the unit as MB or GB.': '단위는 MB 또는 GB로 입력하세요.',
  'From {min} to {max}': '{min}~{max}',
  'At least {min}': '최소 {min}',
  'At most {max}': '최대 {max}',
  'Unit: {unit}': '단위: {unit}',
  'cores': '코어',
  'GB': 'GB',
  'MB': 'MB',
  'A real limit: cores of this computer the machine may use.':
    '실제 제한: 머신이 사용할 수 있는 이 컴퓨터의 코어 수입니다.',
  'A real limit: the most of this computer’s memory the machine may take.':
    '실제 제한: 머신이 사용할 수 있는 이 컴퓨터의 최대 메모리입니다.',
  'This computer: {host} free · Recommended: {recommended}': '이 컴퓨터: {host} 여유 · 권장: {recommended}',
  'Use recommended': '권장값 사용',
  'Recommended: {specs}': '권장: {specs}',
  // In-place local disk encryption (Resources → Environment encryption).
  'Protect this profile’s disk with AES-256 encryption on this computer.':
    '이 컴퓨터에서 이 프로필의 디스크를 AES-256 암호화로 보호합니다.',
  'Encrypt environment…': '환경 암호화…',
  'Enable when creating a server profile.': '서버 프로필을 만들 때 활성화할 수 있습니다.',
  'All files, apps, and browser data in «{name}» are preserved inside an AES-256 encrypted container on this computer.':
    '«{name}»의 모든 파일, 앱, 브라우저 데이터가 이 컴퓨터의 AES-256 암호화 컨테이너 안에 그대로 보존됩니다.',
  'The encryption key is stored automatically in anclav’s vault — no extra password to remember.':
    '암호화 키는 anclav 금고에 자동으로 저장되므로 별도의 비밀번호를 외울 필요가 없습니다.',
  'One-way conversion; if interrupted, your existing disk stays untouched.':
    '단방향 변환입니다. 중간에 중단되더라도 기존 디스크는 그대로 유지됩니다.',
  'Any existing unencrypted snapshots for this profile will be removed after encryption completes.':
    '암호화가 완료되면 이 프로필의 기존 비암호화 스냅샷이 삭제됩니다.',
  'Currently using {size} on disk.': '현재 디스크에서 {size} 사용 중입니다.',
  'Encrypting…': '암호화 중…',
  'Environment encrypted': '환경이 암호화되었습니다',
  'Environment encrypted, but some unencrypted leftovers could not be removed. Check the profile folder.':
    '환경이 암호화되었지만 일부 비암호화 잔여 파일을 삭제하지 못했습니다. 프로필 폴더를 확인하세요.',
  // APFS CoW disk snapshots (Resources → Snapshots).
  'Snapshots': '스냅샷',
  'New snapshot': '새 스냅샷',
  'Instant copy-on-write backup of this profile’s disk.': '이 프로필 디스크의 즉시 copy-on-write 백업입니다.',
  'Snapshot label': '스냅샷 레이블',
  'Taking…': '만드는 중…',
  'Take snapshot': '스냅샷 만들기',
  'Loading snapshots': '스냅샷 불러오는 중',
  'No snapshots yet. Take a snapshot before risky changes to roll back in one click.':
    '아직 스냅샷이 없습니다. 위험한 변경 전에 스냅샷을 만들어 두면 한 번의 클릭으로 되돌릴 수 있습니다.',
  'Restoring…': '복원 중…',
  'Restore': '복원',
  'Delete snapshot': '스냅샷 삭제',
  'Restore snapshot?': '스냅샷을 복원할까요?',
  'Restore snapshot {name}? Current disk changes since then will be replaced.':
    '스냅샷 «{name}»을(를) 복원할까요? 그 이후 디스크에 적용된 변경 사항이 교체됩니다.',
  'Delete snapshot?': '스냅샷을 삭제할까요?',
  'Delete snapshot «{name}»? This cannot be undone.': '스냅샷 «{name}»을(를) 삭제할까요? 이 작업은 되돌릴 수 없습니다.',
  'Snapshot created': '스냅샷이 생성되었습니다',
  'Back up the current disk first?': '현재 디스크를 먼저 백업할까요?',
  'Back up and restore': '백업 후 복원',
  'The older snapshot {name} has no recorded disk size and may be incomplete. anclav will back up the current disk before restoring this snapshot.': '이전 스냅샷 «{name}»에는 디스크 크기가 기록되어 있지 않아 일부 데이터가 누락되었을 수 있습니다. 복원 전에 anclav가 현재 디스크를 백업합니다.',
  'The disk image is empty or its size differs from the snapshot record.': '디스크 이미지가 비어 있거나 크기가 스냅샷 기록과 다릅니다.',
  'Restore did not finish. You can find backup {id} in the snapshot list.': '복원이 완료되지 않았습니다. 스냅샷 목록에서 백업 {id}을 확인하세요.',
  'Snapshot restored. The previous disk is in the snapshot list.': '스냅샷을 복원했습니다. 이전 디스크는 스냅샷 목록에서 확인할 수 있습니다.',
  'Snapshot restored': '스냅샷이 복원되었습니다',
  'Snapshot deleted': '스냅샷이 삭제되었습니다',
  'This snapshot is not there any more.': '이 스냅샷은 더 이상 존재하지 않습니다.',
  'This snapshot identifier is not valid.': '올바르지 않은 스냅샷 식별자입니다.',
  'Give the snapshot a label or leave it blank.': '스냅샷 레이블을 입력하거나 비워 두세요.',
  'A snapshot label is at most {max} characters.': '스냅샷 레이블은 최대 {max}자입니다.',
  'A snapshot label cannot hold control characters.': '스냅샷 레이블에는 제어 문자를 포함할 수 없습니다.',
  'A profile can keep at most {max} snapshots.': '프로필당 최대 {max}개의 스냅샷을 보관할 수 있습니다.',
  'Start the machine once to initialize its disk before creating a snapshot.':
    '스냅샷을 만들기 전에 머신을 한 번 시작해 디스크를 초기화하세요.',
  'This snapshot does not match the profile’s current encryption setting.':
    '이 스냅샷은 프로필의 현재 암호화 설정과 일치하지 않습니다.',
  'The encrypted container is still mounted. Stop the machine and try again.':
    '암호화된 컨테이너가 아직 마운트되어 있습니다. 머신을 중지한 뒤 다시 시도하세요.',
  'Snapshots are only available for local profiles.': '스냅샷은 로컬 프로필에서만 사용할 수 있습니다.',
  'Encryption setting changed since this snapshot.': '이 스냅샷 이후 암호화 설정이 변경되었습니다.',
  'Stop & encrypt': '중지 후 암호화',
  'Wait for the machine to finish changing state.': '머신의 상태 전환이 끝날 때까지 기다리세요.',
  'Stops this machine cleanly and converts its disk to an AES-256 encrypted container.': '이 머신을 안전하게 중지하고 디스크를 AES-256 암호화 컨테이너로 변환합니다.',
  'Stops the machine briefly, takes an instant copy-on-write backup, and starts it again.': '머신을 잠시 중지하고 즉시 복사-온-라이트 스냅샷을 만든 뒤 다시 시작합니다.',
  'Stop & take snapshot': '중지 후 스냅샷 만들기',
  'Stop & restore': '중지 후 복원',
  'Stop the machine and restore snapshot {name}? Current disk changes since then will be replaced.': '머신을 중지하고 스냅샷 {name}을(를) 복원할까요? 그 이후의 디스크 변경 사항은 대체됩니다.',
  'Timed out waiting for the machine to stop.': '머신이 중지되기를 기다리는 시간이 초과되었습니다.',
  // Browser sleep, inactive tab discard & laptop power (ADR 0033 Stage 2).
  'Sleep idle browser': '유휴 브라우저 절전',
  'Closes the profile browser after its window is closed for the chosen time. Tabs restore next time; works on Direct VPS too.':
    '브라우저 창을 닫은 뒤 선택한 시간이 지나면 프로필 브라우저를 종료합니다. 다음 실행 시 탭이 복원되며 Direct VPS에서도 작동합니다.',
  'Sleep browser after': '브라우저 절전 대기',
  'Unload inactive tabs': '비활성 탭 언로드',
  'Unloads background tabs to save memory. Skips pinned, audible, and active call tabs; sleeping tabs show a subtle dashed ring.':
    '백그라운드 탭을 언로드해 메모리를 절약합니다. 고정됨, 소리 재생 중, 통화 중인 탭은 건너뛰며 절전 탭에는 옅은 점선 링이 표시됩니다.',
  'Unload tabs after': '탭 언로드 대기',
  'Power': '전원',
  'Shorter idle timeout on battery': '배터리 사용 시 유휴 시간 단축',
  'Uses a shorter idle timeout for local machines when this computer runs on battery.':
    '이 컴퓨터가 배터리로 작동할 때 로컬 머신의 유휴 자동 중지 시간을 줄입니다.',
  'Turn on Stop unused machines above to use a shorter battery timeout.':
    '배터리 단축 유휴 시간을 사용하려면 위에서 «미사용 머신 중지»를 켜세요.',
  'Stop on battery after': '배터리 사용 시 중지 대기',
  'Stop local machines on low battery': '배터리 부족 시 로컬 머신 중지',
  'Stops local machines without Keep awake when unplugged; remote servers are never affected.':
    '전원이 연결되지 않은 상태에서 깨어 있음 유지가 꺼진 로컬 머신을 중지합니다. 원격 서버는 영향을 받지 않습니다.',
  'Below {n}%': '{n}% 미만',
  // Host resource pressure sidebar notice (ADR 0033 Stage 3).
  'High memory usage': '메모리 사용량 높음',
  'High CPU load': 'CPU 부하 높음',
  'High system load': '시스템 부하 높음',
  'Only {free} free on this computer’s disk. Free up space or stop unused machines to avoid write errors.':
    '이 컴퓨터 디스크의 남은 공간이 {free}뿐입니다. 쓰기 오류를 막으려면 공간을 확보하거나 사용하지 않는 머신을 중지하세요.',
  'This computer’s disk is nearly full. Free up space or stop unused machines to avoid write errors.':
    '이 컴퓨터의 디스크가 거의 가득 찼습니다. 쓰기 오류를 막으려면 공간을 확보하거나 사용하지 않는 머신을 중지하세요.',
  'anclav machines are loading the processor': 'anclav 머신이 프로세서에 부하를 주고 있음',
  'Processor busy with other programs': '다른 프로그램이 프로세서를 사용 중',
  'anclav machines are using a lot of memory': 'anclav 머신이 메모리를 많이 사용 중',
  'Memory taken by other programs': '다른 프로그램이 메모리를 사용 중',
  'This computer’s processor is under sustained heavy load.': '이 컴퓨터의 프로세서에 높은 부하가 계속되고 있습니다.',
  'anclav machines are using {part} of this computer’s processor. Stop one you don’t need to restore responsiveness.':
    'anclav 머신이 이 컴퓨터 프로세서의 {part}를 사용하고 있습니다. 반응 속도를 되찾으려면 필요 없는 머신을 중지하세요.',
  'The processor is loaded both by anclav machines ({part} of it) and by other programs. Stopping a machine you don’t need will help only partly.':
    '프로세서에 anclav 머신({part})과 다른 프로그램이 함께 부하를 주고 있습니다. 필요 없는 머신을 중지해도 일부만 나아집니다.',
  'This computer is loaded by other programs: anclav machines use {part} of the processor. Close programs you don’t need.':
    '이 컴퓨터는 다른 프로그램 때문에 바쁩니다. anclav 머신은 프로세서의 {part}를 사용합니다. 필요 없는 프로그램을 닫으세요.',
  'This computer is running low on memory.': '이 컴퓨터의 메모리가 부족합니다.',
  'anclav machines are holding {part} of this computer’s memory. Stop one you don’t need to free memory.':
    'anclav 머신이 이 컴퓨터 메모리의 {part}를 사용하고 있습니다. 메모리를 확보하려면 필요 없는 머신을 중지하세요.',
  'Memory is taken both by anclav machines ({part} of it) and by other programs. Stopping a machine you don’t need will help only partly.':
    '메모리를 anclav 머신({part})과 다른 프로그램이 함께 사용하고 있습니다. 필요 없는 머신을 중지해도 일부만 나아집니다.',
  'Memory is taken by other programs: anclav machines hold {part} of it. Close programs you don’t need.':
    '다른 프로그램이 메모리를 사용하고 있습니다. anclav 머신은 그중 {part}를 사용합니다. 필요 없는 프로그램을 닫으세요.',
  'less than 1%': '1% 미만',
  '{n}%': '{n}%',
  '{memory} of memory': '메모리 {memory}',
  '{memory} of memory · processor {cpu}': '메모리 {memory} · 프로세서 {cpu}',
  'Dismiss notice': '알림 숨기기',
  'Until it clears': '해소될 때까지',
  'For 1 hour': '1시간 동안',
  'Until tomorrow': '내일까지',
  'bridge to this computer': '이 컴퓨터로의 브리지',
  // Automatic stop reasons, persistent stop notice, and profile resource cards.
  'Stopped due to inactivity': '비활성 상태로 중지됨',
  'Stopped due to low battery': '배터리 부족으로 중지됨',
  'Stopped due to low battery ({percent}%)': '배터리 부족으로 중지됨 ({percent}%)',
  'Stopped with an error': '오류로 중지됨',
  'Stopped due to inactivity; its disk and files are kept': '비활성 상태로 중지되었습니다. 디스크와 파일은 보관됩니다',
  'Stopped due to low battery; its disk and files are kept': '배터리 부족으로 중지되었습니다. 디스크와 파일은 보관됩니다',
  'Stopped due to low battery ({percent}%); its disk and files are kept': '배터리 부족으로 중지되었습니다 ({percent}%). 디스크와 파일은 보관됩니다',
  'Hide this notice': '이 알림 숨기기',
  'It was stopped due to low battery; start it again': '배터리 부족으로 중지되었습니다. 다시 시작합니다',
  'Processor use of this machine over the last 5 minutes': '지난 5분 동안 이 머신의 프로세서 사용량',
  'Memory this machine takes from this computer over the last 5 minutes': '지난 5분 동안 이 머신이 이 컴퓨터에서 사용한 메모리',
  'Space this profile takes on disk out of its limit': '제한 용량 대비 이 프로필이 디스크에서 사용하는 공간',
  'This profile runs directly on your server': '이 프로필은 서버에서 직접 실행됩니다',
  'Snapshot pages': '스냅샷 페이지',
  'Back up the current disk before restoring this older snapshot.':
    '이 이전 스냅샷을 복원하기 전에 현재 디스크를 백업하세요.',
}
