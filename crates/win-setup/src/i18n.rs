#![cfg_attr(not(windows), allow(dead_code))]
//! Six-locale UI strings (`en`, `ru`, `es`, `zh`, `ja`, `ko`) for the Windows installer.

use serde::Serialize;
use serde_json::{Map, Value};

const SUPPORTED: &[&str] = &["en", "ru", "es", "zh", "ja", "ko"];

/// Supported UI language codes in display order.
pub fn supported_langs() -> &'static [&'static str] {
    SUPPORTED
}

/// Normalizes an arbitrary language tag (`"ru-RU"`, `"zh_CN"`, `"EN"`) to a supported locale code.
pub fn normalize_lang(lang: &str) -> &'static str {
    let prefix = lang.split(['-', '_']).next().unwrap_or("");
    if prefix.eq_ignore_ascii_case("ru") {
        "ru"
    } else if prefix.eq_ignore_ascii_case("es") {
        "es"
    } else if prefix.eq_ignore_ascii_case("zh") {
        "zh"
    } else if prefix.eq_ignore_ascii_case("ja") {
        "ja"
    } else if prefix.eq_ignore_ascii_case("ko") {
        "ko"
    } else {
        "en"
    }
}

/// Returns all UI strings for `lang` as a JSON object.
pub fn strings_value(lang: &str) -> Value {
    let bundle = bundle_for(normalize_lang(lang));
    serde_json::to_value(bundle).unwrap_or_else(|_| Value::Object(Map::new()))
}

fn bundle_for(code: &str) -> &'static LocaleStrings {
    match code {
        "ru" => &RU,
        "es" => &ES,
        "zh" => &ZH,
        "ja" => &JA,
        "ko" => &KO,
        _ => &EN,
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
struct LocaleStrings {
    fresh_title: &'static str,
    fresh_sub: &'static str,
    installed_title: &'static str,
    upgrade_title: &'static str,
    downgrade_title: &'static str,
    installed_badge: &'static str,
    data_preserved: &'static str,
    location_label: &'static str,
    change_btn: &'static str,
    browse_btn: &'static str,
    customize_show: &'static str,
    customize_hide: &'static str,
    customize_installed: &'static str,
    drive_free: &'static str,
    auto_append_note: &'static str,
    opt_start_menu: &'static str,
    opt_desktop: &'static str,
    opt_cli_path: &'static str,
    opt_autostart: &'static str,
    opt_launch_after: &'static str,
    btn_install: &'static str,
    btn_update: &'static str,
    btn_reinstall: &'static str,
    btn_open: &'static str,
    btn_uninstall: &'static str,
    btn_cancel: &'static str,
    btn_close: &'static str,
    btn_back: &'static str,
    uninstall_title: &'static str,
    uninstall_sub: &'static str,
    uninstall_purge: &'static str,
    uninstall_purge_warn: &'static str,
    stage_stopping: &'static str,
    stage_verifying: &'static str,
    stage_extracting: &'static str,
    stage_configuring: &'static str,
    stage_removing: &'static str,
    stage_done: &'static str,
    done_install_title: &'static str,
    done_install_sub: &'static str,
    done_uninstall_title: &'static str,
    done_uninstall_sub: &'static str,
    error_title: &'static str,
    err_empty_path: &'static str,
    err_invalid_path: &'static str,
    err_system_path: &'static str,
    err_reparse_blocked: &'static str,
    err_insufficient_space: &'static str,
    err_not_writable: &'static str,
    err_no_payload: &'static str,
    err_not_installed: &'static str,
}

const EN: LocaleStrings = LocaleStrings {
    fresh_title: "Install anclav",
    fresh_sub: "Isolated workspaces for Windows. No admin rights needed.",
    installed_title: "anclav v{ver} is installed",
    upgrade_title: "Update anclav to v{ver}",
    downgrade_title: "Install anclav v{ver}",
    installed_badge: "Installed v{ver}",
    data_preserved: "Your profiles and WSL2 data will be kept.",
    location_label: "Install location", change_btn: "Change...", browse_btn: "Browse...",
    customize_show: "Customize", customize_hide: "Hide options",
    customize_installed: "Change location & options",
    drive_free: "{drive} • {free} free", auto_append_note: "Will install to {path}",
    opt_start_menu: "Start Menu shortcut", opt_desktop: "Desktop shortcut",
    opt_cli_path: "Add anclav CLI to PATH", opt_autostart: "Launch on Windows startup",
    opt_launch_after: "Launch anclav after install",
    btn_install: "Install", btn_update: "Update", btn_reinstall: "Reinstall",
    btn_open: "Open anclav", btn_uninstall: "Uninstall",
    btn_cancel: "Cancel", btn_close: "Close", btn_back: "Back",
    uninstall_title: "Uninstall anclav?",
    uninstall_sub: "Removes the desktop app, CLI shim, and shortcuts.",
    uninstall_purge: "Also remove local data (WSL2 engine, profiles and vault)",
    uninstall_purge_warn: "Permanently deletes all local workspaces, profiles, and vault secrets.",
    stage_stopping: "Stopping running anclav...", stage_verifying: "Verifying package...",
    stage_extracting: "Installing files...", stage_configuring: "Configuring shortcuts & settings...",
    stage_removing: "Removing anclav...", stage_done: "Finishing up...",
    done_install_title: "anclav is ready", done_install_sub: "Installed to {path}",
    done_uninstall_title: "anclav has been removed", done_uninstall_sub: "You can close this window.",
    error_title: "Setup could not complete",
    err_empty_path: "Choose an install folder.",
    err_invalid_path: "Enter a valid local drive path (e.g. D:\\Apps\\anclav).",
    err_system_path: "Cannot install directly into a Windows system folder.",
    err_reparse_blocked: "Symlinks and NTFS junctions are not allowed in the install path.",
    err_insufficient_space: "Not enough free disk space on this drive.",
    err_not_writable: "This folder is not writable. Choose a user-accessible location.",
    err_no_payload: "Installer package is missing embedded application files.",
    err_not_installed: "anclav does not appear to be installed on this PC.",
};

const RU: LocaleStrings = LocaleStrings {
    fresh_title: "Установить anclav",
    fresh_sub: "Изолированные окружения для Windows. Без прав администратора.",
    installed_title: "anclav v{ver} уже установлен",
    upgrade_title: "Обновить anclav до v{ver}",
    downgrade_title: "Установить anclav v{ver}",
    installed_badge: "Установлен v{ver}",
    data_preserved: "Ваши профили и данные WSL2 будут сохранены.",
    location_label: "Папка установки", change_btn: "Изменить...", browse_btn: "Обзор...",
    customize_show: "Настроить", customize_hide: "Скрыть настройки",
    customize_installed: "Изменить папку и параметры",
    drive_free: "{drive} • свободно {free}", auto_append_note: "Установка в {path}",
    opt_start_menu: "Ярлык в меню «Пуск»", opt_desktop: "Ярлык на рабочем столе",
    opt_cli_path: "Добавить anclav CLI в PATH", opt_autostart: "Запускать вместе с Windows",
    opt_launch_after: "Запустить anclav после установки",
    btn_install: "Установить", btn_update: "Обновить", btn_reinstall: "Переустановить",
    btn_open: "Открыть anclav", btn_uninstall: "Удалить",
    btn_cancel: "Отмена", btn_close: "Закрыть", btn_back: "Назад",
    uninstall_title: "Удалить anclav?",
    uninstall_sub: "Удалит приложение, CLI и ярлыки.",
    uninstall_purge: "Также удалить локальные данные (WSL2-движок, профили и vault)",
    uninstall_purge_warn: "Безвозвратно удалит все локальные окружения, профили и секреты.",
    stage_stopping: "Остановка запущенного anclav...", stage_verifying: "Проверка пакета...",
    stage_extracting: "Копирование файлов...", stage_configuring: "Создание ярлыков и настроек...",
    stage_removing: "Удаление anclav...", stage_done: "Завершение...",
    done_install_title: "anclav установлен", done_install_sub: "Установлено в {path}",
    done_uninstall_title: "anclav удалён", done_uninstall_sub: "Это окно можно закрыть.",
    error_title: "Не удалось завершить установку",
    err_empty_path: "Выберите папку для установки.",
    err_invalid_path: "Укажите корректный путь на локальном диске (например, D:\\Apps\\anclav).",
    err_system_path: "Нельзя устанавливать напрямую в системную папку Windows.",
    err_reparse_blocked: "Символические ссылки и NTFS-junction в пути запрещены.",
    err_insufficient_space: "Недостаточно свободного места на выбранном диске.",
    err_not_writable: "Нет прав на запись в эту папку. Выберите другую директорию.",
    err_no_payload: "В установщике отсутствуют встроенные файлы приложения.",
    err_not_installed: "anclav не найден среди установленных программ.",
};

const ES: LocaleStrings = LocaleStrings {
    fresh_title: "Instalar anclav",
    fresh_sub: "Entornos aislados para Windows. Sin permisos de administrador.",
    installed_title: "anclav v{ver} ya está instalado",
    upgrade_title: "Actualizar anclav a v{ver}",
    downgrade_title: "Instalar anclav v{ver}",
    installed_badge: "Instalado v{ver}",
    data_preserved: "Tus perfiles y datos de WSL2 se conservarán.",
    location_label: "Ubicación de instalación", change_btn: "Cambiar...", browse_btn: "Examinar...",
    customize_show: "Personalizar", customize_hide: "Ocultar opciones",
    customize_installed: "Cambiar ubicación y opciones",
    drive_free: "{drive} • {free} libres", auto_append_note: "Se instalará en {path}",
    opt_start_menu: "Acceso directo en Inicio", opt_desktop: "Acceso directo en Escritorio",
    opt_cli_path: "Añadir anclav CLI a PATH", opt_autostart: "Iniciar al arrancar Windows",
    opt_launch_after: "Abrir anclav tras instalar",
    btn_install: "Instalar", btn_update: "Actualizar", btn_reinstall: "Reinstalar",
    btn_open: "Abrir anclav", btn_uninstall: "Desinstalar",
    btn_cancel: "Cancelar", btn_close: "Cerrar", btn_back: "Volver",
    uninstall_title: "¿Desinstalar anclav?",
    uninstall_sub: "Elimina la aplicación, el CLI y los accesos directos.",
    uninstall_purge: "Eliminar también los datos locales (motor WSL2, perfiles y bóveda)",
    uninstall_purge_warn: "Elimina permanentemente todos los entornos, perfiles y secretos locales.",
    stage_stopping: "Deteniendo anclav...", stage_verifying: "Verificando paquete...",
    stage_extracting: "Instalando archivos...", stage_configuring: "Configurando accesos y ajustes...",
    stage_removing: "Eliminando anclav...", stage_done: "Finalizando...",
    done_install_title: "anclav está listo", done_install_sub: "Instalado en {path}",
    done_uninstall_title: "anclav se ha eliminado", done_uninstall_sub: "Puedes cerrar esta ventana.",
    error_title: "No se pudo completar la instalación",
    err_empty_path: "Elige una carpeta de instalación.",
    err_invalid_path: "Introduce una ruta local válida (p. ej., D:\\Apps\\anclav).",
    err_system_path: "No se puede instalar directamente en una carpeta del sistema.",
    err_reparse_blocked: "No se permiten enlaces simbólicos ni junctions NTFS en la ruta.",
    err_insufficient_space: "No hay suficiente espacio libre en esta unidad.",
    err_not_writable: "No se puede escribir en esta carpeta. Elige otra ubicación.",
    err_no_payload: "Al instalador le faltan los archivos integrados de la aplicación.",
    err_not_installed: "anclav no parece estar instalado en este equipo.",
};

const ZH: LocaleStrings = LocaleStrings {
    fresh_title: "安装 anclav",
    fresh_sub: "适用于 Windows 的隔离工作空间，无需管理员权限。",
    installed_title: "已安装 anclav v{ver}",
    upgrade_title: "更新 anclav 至 v{ver}",
    downgrade_title: "安装 anclav v{ver}",
    installed_badge: "已安装 v{ver}",
    data_preserved: "您的配置文件和 WSL2 数据将被保留。",
    location_label: "安装位置", change_btn: "更改...", browse_btn: "浏览...",
    customize_show: "自定义", customize_hide: "收起选项",
    customize_installed: "更改位置与选项",
    drive_free: "{drive} • 可用 {free}", auto_append_note: "将安装到 {path}",
    opt_start_menu: "创建开始菜单快捷方式", opt_desktop: "创建桌面快捷方式",
    opt_cli_path: "将 anclav CLI 添加到 PATH", opt_autostart: "随 Windows 启动",
    opt_launch_after: "安装完成后打开 anclav",
    btn_install: "安装", btn_update: "更新", btn_reinstall: "重新安装",
    btn_open: "打开 anclav", btn_uninstall: "卸载",
    btn_cancel: "取消", btn_close: "关闭", btn_back: "返回",
    uninstall_title: "卸载 anclav？",
    uninstall_sub: "将移除桌面应用、CLI 工具和快捷方式。",
    uninstall_purge: "同时删除本地数据（WSL2 引擎、配置文件和密钥库）",
    uninstall_purge_warn: "此操作将永久删除所有本地工作空间、配置和密钥。",
    stage_stopping: "正在停止运行中的 anclav...", stage_verifying: "正在校验安装包...",
    stage_extracting: "正在安装文件...", stage_configuring: "正在创建快捷方式和设置...",
    stage_removing: "正在移除 anclav...", stage_done: "即将完成...",
    done_install_title: "anclav 已就绪", done_install_sub: "已安装到 {path}",
    done_uninstall_title: "anclav 已卸载", done_uninstall_sub: "您现在可以关闭此窗口。",
    error_title: "安装未能完成",
    err_empty_path: "请选择安装目录。",
    err_invalid_path: "请输入有效的本地磁盘路径（例如 D:\\Apps\\anclav）。",
    err_system_path: "不能直接安装到 Windows 系统目录。",
    err_reparse_blocked: "安装路径中不允许包含符号链接或 NTFS 联接。",
    err_insufficient_space: "所选磁盘剩余空间不足。",
    err_not_writable: "该目录不可写，请选择用户可访问的位置。",
    err_no_payload: "安装程序缺少内嵌的应用程序文件。",
    err_not_installed: "此电脑上似乎未安装 anclav。",
};

const JA: LocaleStrings = LocaleStrings {
    fresh_title: "anclav をインストール",
    fresh_sub: "Windows 向けの隔離ワークスペース。管理者権限は不要です。",
    installed_title: "anclav v{ver} はインストール済みです",
    upgrade_title: "anclav を v{ver} に更新",
    downgrade_title: "anclav v{ver} をインストール",
    installed_badge: "インストール済み v{ver}",
    data_preserved: "プロファイルと WSL2 データは保持されます。",
    location_label: "インストール先", change_btn: "変更...", browse_btn: "参照...",
    customize_show: "カスタマイズ", customize_hide: "オプションを隠す",
    customize_installed: "場所とオプションを変更",
    drive_free: "{drive} • 空き {free}", auto_append_note: "{path} にインストールされます",
    opt_start_menu: "スタートメニューにショートカットを作成", opt_desktop: "デスクトップにショートカットを作成",
    opt_cli_path: "anclav CLI を PATH に追加", opt_autostart: "Windows 起動時に自動起動",
    opt_launch_after: "インストール後に anclav を開く",
    btn_install: "インストール", btn_update: "更新", btn_reinstall: "再インストール",
    btn_open: "anclav を開く", btn_uninstall: "アンインストール",
    btn_cancel: "キャンセル", btn_close: "閉じる", btn_back: "戻る",
    uninstall_title: "anclav をアンインストールしますか？",
    uninstall_sub: "デスクトップアプリ、CLI、ショートカットを削除します。",
    uninstall_purge: "ローカルデータも削除（WSL2 エンジン、プロファイル、vault）",
    uninstall_purge_warn: "すべてのローカル環境、プロファイル、シークレットが完全に削除されます。",
    stage_stopping: "実行中の anclav を停止しています...", stage_verifying: "パッケージを検証しています...",
    stage_extracting: "ファイルをインストールしています...", stage_configuring: "ショートカットと設定を構成しています...",
    stage_removing: "anclav を削除しています...", stage_done: "完了処理中...",
    done_install_title: "anclav の準備ができました", done_install_sub: "{path} にインストールされました",
    done_uninstall_title: "anclav を削除しました", done_uninstall_sub: "このウィンドウを閉じることができます。",
    error_title: "セットアップを完了できませんでした",
    err_empty_path: "インストール先フォルダーを選択してください。",
    err_invalid_path: "有効なローカルドライブのパスを入力してください（例: D:\\Apps\\anclav）。",
    err_system_path: "Windows システムフォルダーには直接インストールできません。",
    err_reparse_blocked: "パスにシンボリックリンクや NTFS ジャンクションは使用できません。",
    err_insufficient_space: "このドライブの空き容量が不足しています。",
    err_not_writable: "このフォルダーに書き込めません。別の場所を選択してください。",
    err_no_payload: "インストーラーにアプリファイルが含まれていません。",
    err_not_installed: "この PC に anclav はインストールされていないようです。",
};

const KO: LocaleStrings = LocaleStrings {
    fresh_title: "anclav 설치",
    fresh_sub: "Windows용 격리 워크스페이스. 관리자 권한이 필요하지 않습니다.",
    installed_title: "anclav v{ver}이(가) 설치되어 있습니다",
    upgrade_title: "anclav를 v{ver}(으)로 업데이트",
    downgrade_title: "anclav v{ver} 설치",
    installed_badge: "설치됨 v{ver}",
    data_preserved: "프로필과 WSL2 데이터는 그대로 유지됩니다.",
    location_label: "설치 위치", change_btn: "변경...", browse_btn: "찾아보기...",
    customize_show: "사용자 지정", customize_hide: "옵션 숨기기",
    customize_installed: "위치 및 옵션 변경",
    drive_free: "{drive} • {free} 사용 가능", auto_append_note: "{path}에 설치됩니다",
    opt_start_menu: "시작 메뉴 바로 가기", opt_desktop: "바탕 화면 바로 가기",
    opt_cli_path: "PATH에 anclav CLI 추가", opt_autostart: "Windows 시작 시 자동 실행",
    opt_launch_after: "설치 후 anclav 열기",
    btn_install: "설치", btn_update: "업데이트", btn_reinstall: "다시 설치",
    btn_open: "anclav 열기", btn_uninstall: "제거",
    btn_cancel: "취소", btn_close: "닫기", btn_back: "뒤로",
    uninstall_title: "anclav를 제거할까요?",
    uninstall_sub: "데스크톱 앱, CLI 및 바로 가기를 제거합니다.",
    uninstall_purge: "로컬 데이터도 함께 삭제 (WSL2 엔진, 프로필 및 볼트)",
    uninstall_purge_warn: "모든 로컬 워크스페이스, 프로필 및 비밀 정보가 영구적으로 삭제됩니다.",
    stage_stopping: "실행 중인 anclav 중지 중...", stage_verifying: "패키지 확인 중...",
    stage_extracting: "파일 설치 중...", stage_configuring: "바로 가기 및 설정 구성 중...",
    stage_removing: "anclav 제거 중...", stage_done: "마무리 중...",
    done_install_title: "anclav 준비 완료", done_install_sub: "{path}에 설치되었습니다",
    done_uninstall_title: "anclav가 제거되었습니다", done_uninstall_sub: "이 창을 닫으셔도 됩니다.",
    error_title: "설치를 완료할 수 없습니다",
    err_empty_path: "설치 폴더를 선택하세요.",
    err_invalid_path: "유효한 로컬 드라이브 경로를 입력하세요 (예: D:\\Apps\\anclav).",
    err_system_path: "Windows 시스템 폴더에는 직접 설치할 수 없습니다.",
    err_reparse_blocked: "설치 경로에 심볼릭 링크 또는 NTFS 정션은 허용되지 않습니다.",
    err_insufficient_space: "이 드라이브에 여유 공간이 부족합니다.",
    err_not_writable: "이 폴더에 쓸 수 없습니다. 다른 위치를 선택하세요.",
    err_no_payload: "설치 프로그램에 내장된 앱 파일이 없습니다.",
    err_not_installed: "이 PC에 anclav가 설치되어 있지 않은 것 같습니다.",
};

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn all_six_locales_share_identical_non_empty_keys() {
        let langs = supported_langs();
        assert_eq!(langs, &["en", "ru", "es", "zh", "ja", "ko"]);

        let baseline = strings_value("en");
        let base_map = baseline.as_object().expect("en bundle is JSON object");
        let base_keys: BTreeSet<&str> = base_map.keys().map(String::as_str).collect();
        assert!(base_keys.len() >= 45);

        for &code in langs {
            let val = strings_value(code);
            let map = val.as_object().expect("locale bundle is JSON object");
            let keys: BTreeSet<&str> = map.keys().map(String::as_str).collect();
            assert_eq!(keys, base_keys, "key mismatch for locale {code}");
            for (k, v) in map {
                let text = v.as_str().expect("translation value is string");
                assert!(!text.trim().is_empty(), "empty value for {code}.{k}");
                assert!(!text.contains("Anclav"), "non-lowercase brand in {code}.{k}");
            }
        }
    }

    #[test]
    fn normalize_lang_handles_variants_and_fallbacks() {
        assert_eq!(normalize_lang("ru-RU"), "ru");
        assert_eq!(normalize_lang("ZH_cn"), "zh");
        assert_eq!(normalize_lang("ja-JP"), "ja");
        assert_eq!(normalize_lang("ko"), "ko");
        assert_eq!(normalize_lang("es-MX"), "es");
        assert_eq!(normalize_lang("fr-FR"), "en");
        assert_eq!(normalize_lang(""), "en");
    }
}
