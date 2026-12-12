#!/usr/bin/env bash
set -euo pipefail

APP=ClutchBox
APP_ID=clutchbox
REPO=1Dragon-0/clutchbox
GITHUB=https://github.com/$REPO
API=https://api.github.com/repos/$REPO
MIN_RUST=1.85

MODE=install
LANG_SEL=
LANG_SET=0
STORAGE=ram
STORAGE_SET=0
CLIPS_DIR=
CLIPS_SET=0
DO_AUTOSTART=0
DO_LAUNCH=0
OPTIONS_SET=0
ASSUME_YES=0
DRY_RUN=0
NO_DEPS=0
REMOVE_CONFIG=0
REMOVE_CLIPS=0
USE_GUI=1
UI=terminal
SOURCE_MODE=auto
RELEASE_TAG=
CHECKOUT=0
ROOT=
VERSION=
DISTRO=
ARCH=
PM=
ATOMIC=0
STEAMOS=0
USER_INSTALL=0
BIN_DIR=
DATA_HOME=
APPS_DIR=
ICONS_DIR=
DOC_DIR=
ENV_FILE=
STEAMOS_DEPS_SCRIPT=
MISSING=()
WORK=
STAGE=
PROGRESS_PID=
TTY=

declare -A T_ES=(
  [lang_title]="ClutchBox — Idioma"
  [lang_text]="Elige el idioma del instalador y de la aplicación."
  [lang_col]="Idioma"
  [welcome_title]="ClutchBox — Instalación"
  [welcome_text]=$'Se instalará ClutchBox en %s.\n\nSistema: %s\nArquitectura: %s\nOrigen: %s\nVersión: %s'
  [deps_title]="Dependencias"
  [deps_none]="Todas las dependencias necesarias ya están instaladas."
  [deps_missing]=$'Faltan estos paquetes:\n\n%s\n\n¿Quieres instalarlos ahora? Se pedirá la contraseña de administrador.'
  [deps_skip]="Se omite la instalación de dependencias. Si faltan bibliotecas, ClutchBox no arrancará."
  [deps_third_title]="Dependencias opcionales"
  [deps_third_text]=$'Fedora necesita paquetes de RPM Fusion para AAC y x264. No se activa ningún repositorio automáticamente.\n\nPaquetes que faltan: %s\n\nEjecuta:\n\nsudo dnf install %s\n\nSin ellos, ClutchBox usará lo que haya disponible.'
  [atomic_text]=$'Este sistema usa una imagen inmutable de Fedora (Silverblue, Kinoite, Bazzite…). El instalador no puede escribir en /usr.\n\nUsa el AppImage o instala ClutchBox dentro de un Toolbox/Distrobox. Para las dependencias del sistema:\n\nsudo rpm-ostree install gstreamer1-plugins-ugly gstreamer1-libav\n\nDespués reinicia el equipo.'
  [steamos_info]=$'SteamOS usa una raíz de solo lectura. ClutchBox se instalará en ~/.local (sobrevive a las actualizaciones) y las dependencias del sistema se instalarán temporalmente con pacman, desbloqueando la imagen y volviendo a bloquearla al terminar.\n\nEsas dependencias se borran con cada actualización de SteamOS: después de actualizar, vuelve a ejecutar el script que se guardará en ~/.local/share/clutchbox/steamos-deps.sh.\n\nUsa el modo Escritorio (KDE); el modo Juego (gamescope) no es compatible.'
  [steamos_done]=$'En SteamOS, si el comando «clutchbox» no aparece todavía, usa ~/.local/bin/clutchbox o vuelve a iniciar sesión.'
  [steamos_deps_saved]="Se guardó %s para reinstalar las dependencias después de una actualización de SteamOS."
  [storage_title]="Búfer de repetición"
  [storage_text]="¿Dónde quieres guardar el búfer de los últimos segundos?"
  [storage_col]="Almacenamiento"
  [storage_ram]="Memoria RAM (recomendado)"
  [storage_disk]="Disco (menos RAM, más escritura)"
  [clips_title]="Carpeta de clips"
  [clips_text]="Elige la carpeta de la biblioteca. Los clips se guardarán en una subcarpeta «Clips»."
  [clips_col]="Carpeta"
  [options_title]="Opciones"
  [options_text]="Marca lo que quieras activar."
  [options_col]="Opciones"
  [options_autostart]="Iniciar ClutchBox al entrar en la sesión"
  [options_launch]="Abrir ClutchBox al terminar"
  [confirm_title]="Resumen"
  [confirm_text]=$'Idioma: %s\nBúfer: %s\nBiblioteca: %s\nAutostart: %s\nAbrir al terminar: %s\nDependencias: %s\nDestino: %s\nOrigen: %s\n\n¿Instalar ahora?'
  [yes]="Sí"
  [no]="No"
  [on]="Sí"
  [off]="No"
  [installing]="Instalando ClutchBox…"
  [compiling]="Compilando ClutchBox. Esto puede tardar varios minutos…"
  [downloading]="Descargando ClutchBox…"
  [deps_progress]="Instalando dependencias…"
  [files_progress]="Copiando archivos…"
  [rust_progress]="Instalando Rust…"
  [done_title]="ClutchBox instalado"
  [done_text]=$'ClutchBox %s se ha instalado correctamente.\n\nEjecuta «clutchbox» o búscalo en el menú de aplicaciones.'
  [launch_fail]="No se pudo abrir ClutchBox. Ejecuta «clutchbox» manualmente."
  [error_title]="Error"
  [cancel]="Cancelar"
  [cancelled]="Instalación cancelada."
  [root_error]="No ejecutes este instalador como root. Usa tu usuario normal; pedirá permisos cuando haga falta."
  [root_needed]="Se necesitan permisos de administrador y no se encontró pkexec ni sudo."
  [unsupported]="No se ha detectado un gestor de paquetes compatible (pacman, apt, dnf o zypper). Instala las dependencias a mano."
  [no_gui]="No hay entorno gráfico ni Zenity. Se usará el modo de terminal."
  [no_python]="No se encontró python3; no se pudieron combinar los ajustes. Se conserva la configuración existente."
  [config_kept]="No se modificó la configuración existente: %s"
  [rust_install]="Rust no está instalado o es anterior a %s. Se instalará rustup en tu usuario."
  [rust_missing]="Rust no está disponible y no se instalarán dependencias (--no-deps). No se puede compilar."
  [summary_language]="Idioma"
  [summary_storage]="Búfer"
  [summary_clips]="Biblioteca"
  [summary_autostart]="Autostart"
  [summary_launch]="Abrir al terminar"
  [summary_target]="Destino"
  [summary_source]="Origen"
  [summary_deps]="Dependencias"
  [source_release]="release oficial"
  [source_compile]="código local (compilar)"
  [dry_run_title]="Simulación"
  [dry_run_text]=$'Modo de prueba: no se instalará nada.\n\n%s'
  [dry_run_plan]=$'Idioma: %s\nBúfer: %s\nBiblioteca: %s\nAutostart: %s\nAbrir al terminar: %s\nDependencias: %s\nDestino: %s\nOrigen: %s\nVersión: %s'
  [uninstall_title]="Desinstalar ClutchBox"
  [uninstall_text]="Se eliminarán los archivos de ClutchBox y el autostart. Los clips y la configuración se conservan salvo que elijas lo contrario."
  [uninstall_confirm]="¿Desinstalar ClutchBox?"
  [uninstall_remove_config]="¿Eliminar también la configuración, el estado y la caché?"
  [uninstall_remove_clips]=$'¿Eliminar también la biblioteca de clips?\n\nEsta acción borra los clips y no se puede deshacer.'
  [uninstall_done]="ClutchBox se ha desinstalado."
  [uninstall_removed]="La configuración, el estado y la caché se han eliminado."
  [uninstall_clips_removed]="La biblioteca de clips se ha eliminado."
  [uninstall_clips_kept]="Los clips se conservan en %s"
  [uninstall_not_installed]="No se encontró una instalación de ClutchBox."
  [uninstall_progress]="Desinstalando ClutchBox…"
  [autostart_written]="Autostart activado."
  [autostart_removed]="Autostart desactivado."
  [dep_install_failed]="No se pudieron instalar las dependencias. Revisa la salida y vuelve a intentarlo."
  [download_failed]="No se pudo descargar el release."
  [checksum_missing]="No se encontró SHA256SUMS; se omite la verificación."
  [checksum_fail]="La verificación SHA256 ha fallado."
  [build_failed]="La compilación ha fallado."
  [need_source]="No se encontró el código fuente de ClutchBox junto al instalador."
  [version_label]="Versión"
  [deps_skipped]="No se instalarán dependencias"
  [packages_missing]="Paquetes que faltan: %s"
  [packages_none]="Ninguna"
  [no_tty]="No hay una terminal interactiva. Usa --yes o ejecuta el instalador desde un escritorio."
  [install_failed]="La instalación ha fallado."
  [clips_failed]="No se pudo crear la carpeta de clips: %s"
  [clips_invalid]="La carpeta de clips no es una ruta segura para borrar."
  [autostart_failed]="No se pudo escribir el autostart: %s"
  [launch_hint]="Puedes iniciar ClutchBox con «clutchbox»."
  [ok]="Aceptar"
  [close]="Cerrar"
)

declare -A T_EN=(
  [lang_title]="ClutchBox — Language"
  [lang_text]="Choose the language for the installer and the application."
  [lang_col]="Language"
  [welcome_title]="ClutchBox — Installation"
  [welcome_text]=$'ClutchBox will be installed in %s.\n\nSystem: %s\nArchitecture: %s\nSource: %s\nVersion: %s'
  [deps_title]="Dependencies"
  [deps_none]="All required dependencies are already installed."
  [deps_missing]=$'These packages are missing:\n\n%s\n\nInstall them now? You will be asked for the administrator password.'
  [deps_skip]="Dependency installation skipped. If libraries are missing, ClutchBox will not start."
  [deps_third_title]="Optional dependencies"
  [deps_third_text]=$'Fedora needs packages from RPM Fusion for AAC and x264. No repository is enabled automatically.\n\nMissing packages: %s\n\nRun:\n\nsudo dnf install %s\n\nWithout them, ClutchBox will use whatever is available.'
  [atomic_text]=$'This system runs an immutable Fedora image (Silverblue, Kinoite, Bazzite…). The installer cannot write to /usr.\n\nUse the AppImage or install ClutchBox inside a Toolbox/Distrobox. For the system dependencies:\n\nsudo rpm-ostree install gstreamer1-plugins-ugly gstreamer1-libav\n\nThen reboot.'
  [steamos_info]=$'SteamOS has a read-only root. ClutchBox will be installed in ~/.local (it survives OS updates) and the system dependencies will be installed temporarily with pacman, unlocking the image and locking it again afterwards.\n\nThose dependencies are erased by every SteamOS update: after updating, run the script saved at ~/.local/share/clutchbox/steamos-deps.sh again.\n\nUse Desktop Mode (KDE); Gaming Mode (gamescope) is not supported.'
  [steamos_done]=$'On SteamOS, if the "clutchbox" command is not available yet, use ~/.local/bin/clutchbox or log in again.'
  [steamos_deps_saved]="Saved %s to reinstall the dependencies after a SteamOS update."
  [storage_title]="Replay buffer"
  [storage_text]="Where should the last seconds be stored?"
  [storage_col]="Storage"
  [storage_ram]="RAM (recommended)"
  [storage_disk]="Disk (less RAM, more writes)"
  [clips_title]="Clips folder"
  [clips_text]="Choose the library folder. Clips will be saved in a «Clips» subfolder."
  [clips_col]="Folder"
  [options_title]="Options"
  [options_text]="Select what you want to enable."
  [options_col]="Options"
  [options_autostart]="Start ClutchBox when logging in"
  [options_launch]="Open ClutchBox when finished"
  [confirm_title]="Summary"
  [confirm_text]=$'Language: %s\nBuffer: %s\nLibrary: %s\nAutostart: %s\nOpen when finished: %s\nDependencies: %s\nTarget: %s\nSource: %s\n\nInstall now?'
  [yes]="Yes"
  [no]="No"
  [on]="Yes"
  [off]="No"
  [installing]="Installing ClutchBox…"
  [compiling]="Compiling ClutchBox. This can take several minutes…"
  [downloading]="Downloading ClutchBox…"
  [deps_progress]="Installing dependencies…"
  [files_progress]="Copying files…"
  [rust_progress]="Installing Rust…"
  [done_title]="ClutchBox installed"
  [done_text]=$'ClutchBox %s was installed successfully.\n\nRun «clutchbox» or find it in the application menu.'
  [launch_fail]="ClutchBox could not be opened. Run «clutchbox» manually."
  [error_title]="Error"
  [cancel]="Cancel"
  [cancelled]="Installation cancelled."
  [root_error]="Do not run this installer as root. Use your normal user; it will ask for permissions when needed."
  [root_needed]="Administrator permissions are required, but pkexec and sudo were not found."
  [unsupported]="No supported package manager was found (pacman, apt, dnf or zypper). Install the dependencies manually."
  [no_gui]="No graphical session or Zenity found. The terminal interface will be used."
  [no_python]="python3 was not found; settings could not be merged. The existing configuration was kept."
  [config_kept]="The existing configuration was not changed: %s"
  [rust_install]="Rust is missing or older than %s. rustup will be installed for your user."
  [rust_missing]="Rust is unavailable and dependency installation is disabled (--no-deps). Cannot compile."
  [summary_language]="Language"
  [summary_storage]="Buffer"
  [summary_clips]="Library"
  [summary_autostart]="Autostart"
  [summary_launch]="Open when finished"
  [summary_target]="Target"
  [summary_source]="Source"
  [summary_deps]="Dependencies"
  [source_release]="official release"
  [source_compile]="local source (compile)"
  [dry_run_title]="Dry run"
  [dry_run_text]=$'Dry run: nothing will be installed.\n\n%s'
  [dry_run_plan]=$'Language: %s\nBuffer: %s\nLibrary: %s\nAutostart: %s\nOpen when finished: %s\nDependencies: %s\nTarget: %s\nSource: %s\nVersion: %s'
  [uninstall_title]="Uninstall ClutchBox"
  [uninstall_text]="ClutchBox files and autostart will be removed. Clips and configuration are kept unless you choose otherwise."
  [uninstall_confirm]="Uninstall ClutchBox?"
  [uninstall_remove_config]="Also remove the configuration, state and cache?"
  [uninstall_remove_clips]=$'Also remove the clip library?\n\nThis deletes your clips and cannot be undone.'
  [uninstall_done]="ClutchBox has been uninstalled."
  [uninstall_removed]="The configuration, state and cache were removed."
  [uninstall_clips_removed]="The clip library was removed."
  [uninstall_clips_kept]="Clips are kept in %s"
  [uninstall_not_installed]="No ClutchBox installation was found."
  [uninstall_progress]="Uninstalling ClutchBox…"
  [autostart_written]="Autostart enabled."
  [autostart_removed]="Autostart disabled."
  [dep_install_failed]="Dependencies could not be installed. Check the output and try again."
  [download_failed]="The release could not be downloaded."
  [checksum_missing]="SHA256SUMS was not found; skipping verification."
  [checksum_fail]="SHA256 verification failed."
  [build_failed]="Compilation failed."
  [need_source]="The ClutchBox source tree was not found next to the installer."
  [version_label]="Version"
  [deps_skipped]="Dependencies will not be installed"
  [packages_missing]="Missing packages: %s"
  [packages_none]="None"
  [no_tty]="No interactive terminal. Use --yes or run the installer from a desktop session."
  [install_failed]="Installation failed."
  [clips_failed]="Could not create the clips folder: %s"
  [clips_invalid]="The clips folder is not a safe path to delete."
  [autostart_failed]="Could not write autostart: %s"
  [launch_hint]="You can start ClutchBox with «clutchbox»."
  [ok]="OK"
  [close]="Close"
)

declare -A T_RU=(
  [lang_title]="ClutchBox — Язык"
  [lang_text]="Выберите язык установщика и приложения."
  [lang_col]="Язык"
  [welcome_title]="ClutchBox — Установка"
  [welcome_text]=$'ClutchBox будет установлен в %s.\n\nСистема: %s\nАрхитектура: %s\nИсточник: %s\nВерсия: %s'
  [deps_title]="Зависимости"
  [deps_none]="Все необходимые зависимости уже установлены."
  [deps_missing]=$'Отсутствуют пакеты:\n\n%s\n\nУстановить их сейчас? Потребуется пароль администратора.'
  [deps_skip]="Установка зависимостей пропущена. Если библиотек не хватает, ClutchBox не запустится."
  [deps_third_title]="Необязательные зависимости"
  [deps_third_text]=$'Для AAC и x264 в Fedora нужны пакеты из RPM Fusion. Репозитории не включаются автоматически.\n\nОтсутствуют: %s\n\nВыполните:\n\nsudo dnf install %s\n\nБез них ClutchBox будет использовать доступные кодеки.'
  [atomic_text]=$'Система использует неизменяемый образ Fedora (Silverblue, Kinoite, Bazzite…). Установщик не может писать в /usr.\n\nИспользуйте AppImage или установите ClutchBox в Toolbox/Distrobox. Для системных зависимостей:\n\nsudo rpm-ostree install gstreamer1-plugins-ugly gstreamer1-libav\n\nЗатем перезагрузитесь.'
  [steamos_info]=$'В SteamOS корневая файловая система доступна только для чтения. ClutchBox будет установлен в ~/.local (сохраняется при обновлениях), а системные зависимости будут временно установлены через pacman с разблокировкой образа и последующей блокировкой.\n\nЭти зависимости удаляются при каждом обновлении SteamOS: после обновления снова запустите скрипт ~/.local/share/clutchbox/steamos-deps.sh.\n\nИспользуйте режим рабочего стола (KDE); игровой режим (gamescope) не поддерживается.'
  [steamos_done]=$'В SteamOS, если команда «clutchbox» ещё недоступна, используйте ~/.local/bin/clutchbox или войдите снова.'
  [steamos_deps_saved]="Сохранён %s для переустановки зависимостей после обновления SteamOS."
  [storage_title]="Буфер повтора"
  [storage_text]="Где хранить буфер последних секунд?"
  [storage_col]="Хранилище"
  [storage_ram]="Оперативная память (рекомендуется)"
  [storage_disk]="Диск (меньше RAM, больше записи)"
  [clips_title]="Папка клипов"
  [clips_text]="Выберите папку библиотеки. Клипы будут сохраняться в подпапке «Clips»."
  [clips_col]="Папка"
  [options_title]="Параметры"
  [options_text]="Отметьте нужные параметры."
  [options_col]="Параметры"
  [options_autostart]="Запускать ClutchBox при входе в сеанс"
  [options_launch]="Открыть ClutchBox после установки"
  [confirm_title]="Сводка"
  [confirm_text]=$'Язык: %s\nБуфер: %s\nБиблиотека: %s\nАвтозапуск: %s\nОткрыть после установки: %s\nЗависимости: %s\nНазначение: %s\nИсточник: %s\n\nУстановить сейчас?'
  [yes]="Да"
  [no]="Нет"
  [on]="Да"
  [off]="Нет"
  [installing]="Установка ClutchBox…"
  [compiling]="Сборка ClutchBox. Это может занять несколько минут…"
  [downloading]="Загрузка ClutchBox…"
  [deps_progress]="Установка зависимостей…"
  [files_progress]="Копирование файлов…"
  [rust_progress]="Установка Rust…"
  [done_title]="ClutchBox установлен"
  [done_text]=$'ClutchBox %s успешно установлен.\n\nЗапустите «clutchbox» или найдите приложение в меню.'
  [launch_fail]="Не удалось открыть ClutchBox. Запустите «clutchbox» вручную."
  [error_title]="Ошибка"
  [cancel]="Отмена"
  [cancelled]="Установка отменена."
  [root_error]="Не запускайте установщик от имени root. Используйте обычного пользователя; права будут запрошены при необходимости."
  [root_needed]="Нужны права администратора, но pkexec и sudo не найдены."
  [unsupported]="Не найден поддерживаемый менеджер пакетов (pacman, apt, dnf или zypper). Установите зависимости вручную."
  [no_gui]="Нет графической среды или Zenity. Будет использован режим терминала."
  [no_python]="python3 не найден; настройки не объединены. Существующая конфигурация сохранена."
  [config_kept]="Существующая конфигурация не изменена: %s"
  [rust_install]="Rust не установлен или старше %s. Rustup будет установлен для вашего пользователя."
  [rust_missing]="Rust недоступен, а установка зависимостей отключена (--no-deps). Сборка невозможна."
  [summary_language]="Язык"
  [summary_storage]="Буфер"
  [summary_clips]="Библиотека"
  [summary_autostart]="Автозапуск"
  [summary_launch]="Открыть после установки"
  [summary_target]="Назначение"
  [summary_source]="Источник"
  [summary_deps]="Зависимости"
  [source_release]="официальный релиз"
  [source_compile]="локальный код (сборка)"
  [dry_run_title]="Проверка"
  [dry_run_text]=$'Режим проверки: ничего не будет установлено.\n\n%s'
  [dry_run_plan]=$'Язык: %s\nБуфер: %s\nБиблиотека: %s\nАвтозапуск: %s\nОткрыть после установки: %s\nЗависимости: %s\nНазначение: %s\nИсточник: %s\nВерсия: %s'
  [uninstall_title]="Удаление ClutchBox"
  [uninstall_text]="Файлы ClutchBox и автозапуск будут удалены. Клипы и конфигурация сохраняются, если не выбрать иное."
  [uninstall_confirm]="Удалить ClutchBox?"
  [uninstall_remove_config]="Удалить также конфигурацию, состояние и кэш?"
  [uninstall_remove_clips]=$'Удалить также библиотеку клипов?\n\nКлипы будут стёрты без возможности восстановления.'
  [uninstall_done]="ClutchBox удалён."
  [uninstall_removed]="Конфигурация, состояние и кэш удалены."
  [uninstall_clips_removed]="Библиотека клипов удалена."
  [uninstall_clips_kept]="Клипы сохранены в %s"
  [uninstall_not_installed]="Установка ClutchBox не найдена."
  [uninstall_progress]="Удаление ClutchBox…"
  [autostart_written]="Автозапуск включён."
  [autostart_removed]="Автозапуск отключён."
  [dep_install_failed]="Не удалось установить зависимости. Проверьте вывод и повторите попытку."
  [download_failed]="Не удалось загрузить релиз."
  [checksum_missing]="SHA256SUMS не найден; проверка пропущена."
  [checksum_fail]="Проверка SHA256 не удалась."
  [build_failed]="Сборка не удалась."
  [need_source]="Исходный код ClutchBox не найден рядом с установщиком."
  [version_label]="Версия"
  [deps_skipped]="Зависимости не будут установлены"
  [packages_missing]="Отсутствует пакетов: %s"
  [packages_none]="Нет"
  [no_tty]="Нет интерактивного терминала. Используйте --yes или запустите установщик из графической среды."
  [install_failed]="Установка не удалась."
  [clips_failed]="Не удалось создать папку клипов: %s"
  [clips_invalid]="Папка клипов не является безопасным путём для удаления."
  [autostart_failed]="Не удалось записать автозапуск: %s"
  [launch_hint]="Запустить ClutchBox можно командой «clutchbox»."
  [ok]="ОК"
  [close]="Закрыть"
)

t() {
  local key=$1 value=
  case $LANG_SEL in
    es) value=${T_ES[$key]:-} ;;
    en) value=${T_EN[$key]:-} ;;
    ru) value=${T_RU[$key]:-} ;;
  esac
  if [ -z "$value" ]; then
    value=${T_EN[$key]:-}
  fi
  printf '%s' "$value"
}

usage() {
  cat <<EOF
ClutchBox installer

Usage: install.sh [options]

Options:
  --lang=es|en|ru       Installer and app language
  --storage=ram|disk    Replay buffer storage
  --clips=PATH          Library folder
  --autostart           Enable autostart
  --no-autostart        Disable autostart
  --launch              Open ClutchBox after install
  --no-launch           Do not open ClutchBox
  --source              Compile from the local checkout
  --release[=TAG]       Download the official release tarball
  --no-deps             Do not install system packages
  --uninstall           Remove a system or user installation
  --remove-config       With --uninstall: remove config, state and cache
  --remove-clips        With --uninstall: remove the clip library
  --cli                 Force the terminal interface
  --yes                 Accept defaults without prompting
  --dry-run             Show the plan without changing anything
  --help                Show this help
EOF
}

arg_error() {
  printf 'Error: %s\n' "$1" >&2
  exit 2
}

parse_args() {
  while [ $# -gt 0 ]; do
    case $1 in
      --help|-h)
        usage
        exit 0
        ;;
      --version)
        printf 'ClutchBox installer\n'
        exit 0
        ;;
      --cli)
        USE_GUI=0
        ;;
      --yes|-y)
        ASSUME_YES=1
        ;;
      --dry-run)
        DRY_RUN=1
        ;;
      --no-deps)
        NO_DEPS=1
        ;;
      --source)
        SOURCE_MODE=source
        ;;
      --release)
        SOURCE_MODE=release
        if [ $# -gt 1 ] && [ "${2#-}" = "$2" ]; then
          RELEASE_TAG=$2
          shift
        fi
        ;;
      --release=*)
        SOURCE_MODE=release
        RELEASE_TAG=${1#*=}
        ;;
      --uninstall)
        MODE=uninstall
        ;;
      --remove-config)
        REMOVE_CONFIG=1
        ;;
      --remove-clips)
        REMOVE_CLIPS=1
        ;;
      --lang=*)
        LANG_SEL=${1#*=}
        LANG_SET=1
        ;;
      --storage=*)
        STORAGE=${1#*=}
        STORAGE_SET=1
        ;;
      --clips=*)
        CLIPS_DIR=${1#*=}
        CLIPS_SET=1
        ;;
      --autostart)
        DO_AUTOSTART=1
        OPTIONS_SET=1
        ;;
      --no-autostart)
        DO_AUTOSTART=0
        OPTIONS_SET=1
        ;;
      --launch)
        DO_LAUNCH=1
        OPTIONS_SET=1
        ;;
      --no-launch)
        DO_LAUNCH=0
        OPTIONS_SET=1
        ;;
      *)
        arg_error "unknown option: $1"
        ;;
    esac
    shift
  done
  if [ "$LANG_SET" = 1 ]; then
    case $LANG_SEL in
      es|en|ru) ;;
      *) arg_error "invalid language: $LANG_SEL" ;;
    esac
  fi
  if [ "$STORAGE_SET" = 1 ]; then
    case $STORAGE in
      ram|disk) ;;
      *) arg_error "invalid storage: $STORAGE" ;;
    esac
  fi
}

detect_checkout() {
  local script=${BASH_SOURCE[0]:-}
  if [ -n "$script" ] && [ -f "$script" ]; then
    if command -v readlink >/dev/null 2>&1; then
      script=$(readlink -f "$script" 2>/dev/null || printf '%s' "$script")
    fi
    ROOT=$(cd "$(dirname "$script")" && pwd)
    if [ -f "$ROOT/rust/Cargo.toml" ]; then
      CHECKOUT=1
    fi
  fi
}

setup_paths() {
  local value
  value=${XDG_CONFIG_HOME:-}
  case $value in
    /*) CONFIG_HOME=$value ;;
    *) CONFIG_HOME=$HOME/.config ;;
  esac
  value=${XDG_STATE_HOME:-}
  case $value in
    /*) STATE_HOME=$value ;;
    *) STATE_HOME=$HOME/.local/state ;;
  esac
  value=${XDG_CACHE_HOME:-}
  case $value in
    /*) CACHE_HOME=$value ;;
    *) CACHE_HOME=$HOME/.cache ;;
  esac
  CONFIG_DIR=$CONFIG_HOME/$APP_ID
  CONFIG_PATH=$CONFIG_DIR/config.toml
  STATE_DIR=$STATE_HOME/$APP_ID
  CACHE_DIR=$CACHE_HOME/$APP_ID
  AUTOSTART_FILE=$CONFIG_HOME/autostart/$APP_ID.desktop
  value=${XDG_DATA_HOME:-}
  case $value in
    /*) DATA_HOME=$value ;;
    *) DATA_HOME=$HOME/.local/share ;;
  esac
  BIN_DIR=$HOME/.local/bin
  APPS_DIR=$DATA_HOME/applications
  ICONS_DIR=$DATA_HOME/icons/hicolor
  DOC_DIR=$DATA_HOME/doc/clutchbox
  ENV_FILE=$CONFIG_HOME/environment.d/90-clutchbox.conf
}

detect_ui() {
  if [ "$USE_GUI" = 0 ]; then
    UI=terminal
    return 0
  fi
  if [ -z "${DISPLAY:-}" ] && [ -z "${WAYLAND_DISPLAY:-}" ]; then
    USE_GUI=0
    UI=terminal
    return 0
  fi
  if command -v zenity >/dev/null 2>&1; then
    UI=zenity
  elif command -v kdialog >/dev/null 2>&1; then
    UI=kdialog
  else
    USE_GUI=0
    UI=terminal
  fi
}

ensure_interactive() {
  if [ "$ASSUME_YES" = 1 ]; then
    return 0
  fi
  if [ "$USE_GUI" != 1 ] && [ -z "$TTY" ]; then
    die "$(t no_tty)"
  fi
}

ui_info() {
  local text=$1
  if [ "$ASSUME_YES" = 1 ]; then
    printf '\n%s\n' "$text"
    return 0
  fi
  if [ "$USE_GUI" = 1 ] && [ "$UI" = zenity ]; then
    zenity --info --title="$APP" --text="$text" --width=600 --height=340 >/dev/null 2>&1 || true
  elif [ "$USE_GUI" = 1 ] && [ "$UI" = kdialog ]; then
    kdialog --title "$APP" --msgbox "$text" >/dev/null 2>&1 || true
  else
    printf '\n%s\n' "$text"
  fi
}

ui_error() {
  local text=$1
  if [ "$USE_GUI" = 1 ] && [ "$ASSUME_YES" != 1 ]; then
    if [ "$UI" = zenity ]; then
      zenity --error --title="$(t error_title)" --text="$text" --width=600 >/dev/null 2>&1 || true
    elif [ "$UI" = kdialog ]; then
      kdialog --title "$(t error_title)" --error "$text" >/dev/null 2>&1 || true
    else
      printf '%s: %s\n' "$(t error_title)" "$text" >&2
    fi
  else
    printf '%s: %s\n' "$(t error_title)" "$text" >&2
  fi
}

die() {
  ui_error "$1"
  exit 1
}

ui_warn() {
  ui_info "$1"
}

ui_yesno() {
  local text=$1 default=${2:-no}
  if [ "$ASSUME_YES" = 1 ]; then
    return 0
  fi
  if [ "$USE_GUI" = 1 ] && [ "$UI" = zenity ]; then
    zenity --question --title="$APP" --text="$text" --ok-label="$(t yes)" --cancel-label="$(t no)" --width=600
    return $?
  fi
  if [ "$USE_GUI" = 1 ] && [ "$UI" = kdialog ]; then
    kdialog --title "$APP" --yesno "$text"
    return $?
  fi
  if command -v whiptail >/dev/null 2>&1 && [ -n "$TTY" ]; then
    if [ "$default" = yes ]; then
      whiptail --title "$APP" --yes-button "$(t yes)" --no-button "$(t no)" --yesno "$text" 18 78
    else
      whiptail --title "$APP" --yes-button "$(t yes)" --no-button "$(t no)" --defaultno --yesno "$text" 18 78
    fi
    return $?
  fi
  local answer
  printf '\n%s [%s/%s] ' "$text" "$(t yes)" "$(t no)" >&2
  read -r answer < "$TTY" || return 1
  answer=${answer:-$default}
  case $(printf '%s' "$answer" | tr '[:upper:]' '[:lower:]') in
    y|yes|s|si|sí|д|да) return 0 ;;
    *) return 1 ;;
  esac
}

ui_choose() {
  local title=$1 text=$2 col=$3
  shift 3
  if [ "$ASSUME_YES" = 1 ]; then
    printf '%s' "${1:-}"
    return 0
  fi
  if [ "$USE_GUI" = 1 ] && [ "$UI" = zenity ]; then
    local args=() first=1 item
    for item in "$@"; do
      if [ "$first" = 1 ]; then
        args+=(TRUE "$item")
        first=0
      else
        args+=(FALSE "$item")
      fi
    done
    local out
    out=$(zenity --list --radiolist --title="$title" --text="$text" \
      --column="" --column="$col" "${args[@]}" --height=300 --width=620) || return 1
    printf '%s' "$out"
    return 0
  fi
  if [ "$USE_GUI" = 1 ] && [ "$UI" = kdialog ]; then
    local args=() item
    for item in "$@"; do
      args+=("${item%%|*}" "${item#*|}")
    done
    kdialog --title "$title" --menu "$text" "${args[@]}"
    return $?
  fi
  if command -v whiptail >/dev/null 2>&1 && [ -n "$TTY" ]; then
    local args=() item
    for item in "$@"; do
      args+=("${item%%|*}" "${item#*|}")
    done
    whiptail --title "$APP" --menu "$text" 20 78 10 "${args[@]}" 3>&1 1>&2 2>&3
    return $?
  fi
  local i=1 choice item
  printf '\n%s\n\n' "$text" >&2
  for item in "$@"; do
    printf '  %d) %s\n' "$i" "${item#*|}" >&2
    i=$((i + 1))
  done
  printf '> ' >&2
  read -r choice < "$TTY" || return 1
  if [ -z "$choice" ]; then
    printf '%s' "$1"
    return 0
  fi
  case $choice in
    ''|*[!0-9]*) return 1 ;;
  esac
  if [ "$choice" -lt 1 ] || [ "$choice" -ge "$i" ]; then
    return 1
  fi
  i=1
  for item in "$@"; do
    if [ "$i" -eq "$choice" ]; then
      printf '%s' "$item"
      return 0
    fi
    i=$((i + 1))
  done
  return 1
}

ui_input() {
  local title=$1 text=$2 default=$3
  if [ "$ASSUME_YES" = 1 ]; then
    printf '%s' "$default"
    return 0
  fi
  if [ "$USE_GUI" = 1 ] && [ "$UI" = zenity ]; then
    local value
    value=$(zenity --entry --title="$title" --text="$text" --entry-text="$default") || return 1
    printf '%s' "${value:-$default}"
    return 0
  fi
  if [ "$USE_GUI" = 1 ] && [ "$UI" = kdialog ]; then
    local value
    value=$(kdialog --title "$title" --inputbox "$text" "$default") || return 1
    printf '%s' "${value:-$default}"
    return 0
  fi
  if command -v whiptail >/dev/null 2>&1 && [ -n "$TTY" ]; then
    local value
    value=$(whiptail --title "$title" --inputbox "$text" 12 78 "$default" 3>&1 1>&2 2>&3) || return 1
    printf '%s' "${value:-$default}"
    return 0
  fi
  local value
  printf '\n%s\n[%s]: ' "$text" "$default" >&2
  read -r value < "$TTY" || return 1
  printf '%s' "${value:-$default}"
}

ui_choose_dir() {
  local title=$1 text=$2 default=$3
  if [ "$ASSUME_YES" = 1 ]; then
    printf '%s' "$default"
    return 0
  fi
  if [ "$USE_GUI" = 1 ] && [ "$UI" = zenity ]; then
    local start=$default
    while [ ! -d "$start" ] && [ "$start" != "/" ]; do
      start=$(dirname "$start")
    done
    local dir
    dir=$(zenity --file-selection --directory --title="$title" --filename="$start/") || return 1
    printf '%s' "$dir"
    return 0
  fi
  if [ "$USE_GUI" = 1 ] && [ "$UI" = kdialog ]; then
    local dir
    dir=$(kdialog --title "$title" --getexistingdirectory "$default") || return 1
    printf '%s' "$dir"
    return 0
  fi
  ui_input "$title" "$text" "$default"
}

ui_options() {
  local autostart_default=FALSE
  if [ -f "$AUTOSTART_FILE" ]; then
    autostart_default=TRUE
  fi
  if [ "$USE_GUI" = 1 ] && [ "$UI" = zenity ]; then
    local out
    out=$(zenity --list --checklist --title="$(t options_title)" --text="$(t options_text)" \
      --column="" --column="$(t options_col)" \
      "$autostart_default" "autostart|$(t options_autostart)" \
      TRUE "launch|$(t options_launch)" \
      --separator=, --height=300 --width=640) || return 1
    DO_AUTOSTART=0
    DO_LAUNCH=0
    local items=() item
    if [ -n "$out" ]; then
      IFS=',' read -r -a items <<< "$out"
    fi
    for item in "${items[@]:-}"; do
      case ${item%%|*} in
        autostart) DO_AUTOSTART=1 ;;
        launch) DO_LAUNCH=1 ;;
      esac
    done
    return 0
  fi
  DO_AUTOSTART=0
  DO_LAUNCH=0
  local autostart_yes=no
  if [ -f "$AUTOSTART_FILE" ]; then
    autostart_yes=yes
  fi
  if ui_yesno "$(t options_autostart)" "$autostart_yes"; then
    DO_AUTOSTART=1
  fi
  if ui_yesno "$(t options_launch)" yes; then
    DO_LAUNCH=1
  fi
}

progress_start() {
  local text=$1
  if [ "$USE_GUI" = 1 ] && [ "$UI" = zenity ] && [ "$ASSUME_YES" != 1 ]; then
    zenity --progress --pulse --title="$APP" --text="$text" --no-cancel >/dev/null 2>&1 &
    PROGRESS_PID=$!
  else
    printf '%s\n' "$text"
  fi
}

progress_stop() {
  if [ -n "${PROGRESS_PID:-}" ]; then
    kill "$PROGRESS_PID" 2>/dev/null || true
    wait "$PROGRESS_PID" 2>/dev/null || true
    PROGRESS_PID=
  fi
}

run_with_progress() {
  local text=$1
  shift
  local log=$WORK/last.log
  local rc=0
  progress_start "$text"
  if [ "$USE_GUI" = 1 ] && [ "$ASSUME_YES" != 1 ]; then
    "$@" >"$log" 2>&1 || rc=$?
  else
    "$@" || rc=$?
  fi
  progress_stop
  if [ "$rc" -ne 0 ] && [ "$USE_GUI" = 1 ] && [ "$ASSUME_YES" != 1 ]; then
    tail -n 30 "$log" >&2 || true
  fi
  return "$rc"
}

run_root() {
  local script=$1
  if [ "$(id -u)" -eq 0 ]; then
    bash "$script"
    return $?
  fi
  if [ "$USE_GUI" = 1 ] && command -v pkexec >/dev/null 2>&1; then
    pkexec bash "$script"
    return $?
  fi
  if command -v sudo >/dev/null 2>&1; then
    sudo bash "$script"
    return $?
  fi
  if command -v pkexec >/dev/null 2>&1; then
    pkexec bash "$script"
    return $?
  fi
  die "$(t root_needed)"
}

distro_family() {
  local file=${OS_RELEASE:-/etc/os-release} id= id_like=
  if [ -r "$file" ]; then
    id=$(sed -n 's/^ID=//p' "$file" 2>/dev/null | head -n1 | tr -d '"' | tr '[:upper:]' '[:lower:]')
    id_like=$(sed -n 's/^ID_LIKE=//p' "$file" 2>/dev/null | head -n1 | tr -d '"' | tr '[:upper:]' '[:lower:]')
  fi
  case " $id $id_like " in
    *debian*|*ubuntu*|*mint*|*pop*|*elementary*|*kali*|*raspbian*|*devuan*|*zorin*) printf 'debian' ;;
    *fedora*|*rhel*|*centos*|*rocky*|*almalinux*|*nobara*|*bazzite*|*kinoite*|*silverblue*) printf 'fedora' ;;
    *arch*|*manjaro*|*endeavouros*|*garuda*|*cachyos*|*artix*) printf 'arch' ;;
    *suse*|*sles*) printf 'suse' ;;
    *) printf 'unknown' ;;
  esac
}

detect_pm() {
  local family
  family=$(distro_family)
  case $family in
    debian) command -v apt-get >/dev/null 2>&1 && PM=apt ;;
    fedora) command -v dnf >/dev/null 2>&1 && PM=dnf ;;
    arch) command -v pacman >/dev/null 2>&1 && PM=pacman ;;
    suse) command -v zypper >/dev/null 2>&1 && PM=zypper ;;
    *)
      if command -v pacman >/dev/null 2>&1; then
        PM=pacman
      elif command -v dnf >/dev/null 2>&1; then
        PM=dnf
      elif command -v zypper >/dev/null 2>&1; then
        PM=zypper
      elif command -v apt-get >/dev/null 2>&1; then
        PM=apt
      fi
      ;;
  esac
  if [ -z "${PM:-}" ]; then
    PM=none
    NO_DEPS=1
  fi
  if [ -e /run/ostree-booted ] || command -v rpm-ostree >/dev/null 2>&1; then
    ATOMIC=1
  fi
  local osr=${OS_RELEASE:-/etc/os-release}
  if [ -r "$osr" ]; then
    DISTRO=$(
      . "$osr" 2>/dev/null
      printf '%s' "${PRETTY_NAME:-${NAME:-Linux}}"
    )
    local os_id
    os_id=$(sed -n 's/^ID=//p' "$osr" 2>/dev/null | head -n1 | tr -d '"' | tr '[:upper:]' '[:lower:]')
    if [ "$os_id" = steamos ] || [ -e /etc/steamos-release ]; then
      STEAMOS=1
      USER_INSTALL=1
      if [ "$PM" = none ]; then
        PM=pacman
      fi
    fi
  else
    DISTRO=$(uname -s)
  fi
  ARCH=$(uname -m)
}

pkg_installed() {
  local package=$1
  case $PM in
    pacman)
      pacman -T "$package" >/dev/null 2>&1
      ;;
    apt)
      [ "$(dpkg-query -W -f='${Status}' "$package" 2>/dev/null)" = "install ok installed" ]
      ;;
    dnf|zypper)
      rpm -q --whatprovides "$package" >/dev/null 2>&1
      ;;
    *)
      return 1
      ;;
  esac
}

add_missing() {
  local package=$1 existing
  if [ ${#MISSING[@]} -gt 0 ]; then
    for existing in "${MISSING[@]}"; do
      if [ "$existing" = "$package" ]; then
        return 0
      fi
    done
  fi
  MISSING+=("$package")
}

compute_deps() {
  local runtime=() build=() package
  case $PM in
    pacman)
      runtime=(
        gstreamer gst-plugins-base gst-plugins-good gst-plugins-bad gst-plugins-ugly
        gst-libav gst-plugin-pipewire pipewire wireplumber ffmpeg webkit2gtk-4.1
        gtk3 libayatana-appindicator xdg-desktop-portal xdg-utils libnotify
        python curl
      )
      build=(gcc make pkgconf)
      ;;
    apt)
      runtime=(
        libwebkit2gtk-4.1-0 libgtk-3-0 libayatana-appindicator3-1
        libgstreamer1.0-0 gstreamer1.0-plugins-base gstreamer1.0-plugins-good
        gstreamer1.0-plugins-bad gstreamer1.0-plugins-ugly gstreamer1.0-libav
        gstreamer1.0-pipewire pipewire wireplumber ffmpeg xdg-utils libnotify-bin
        xdg-desktop-portal python3 curl
      )
      build=(
        build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev
        libayatana-appindicator3-dev librsvg2-dev libxdo-dev
        libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev
      )
      ;;
    dnf)
      runtime=(
        webkit2gtk4.1 gtk3 libayatana-appindicator-gtk3 gstreamer1
        gstreamer1-plugins-base gstreamer1-plugins-good gstreamer1-plugins-bad-free
        pipewire-gstreamer pipewire wireplumber ffmpeg-free xdg-utils libnotify
        xdg-desktop-portal python3 curl
      )
      build=(
        gcc gcc-c++ make pkgconf-pkg-config webkit2gtk4.1-devel gtk3-devel
        libayatana-appindicator-gtk3-devel librsvg2-devel libxdo-devel
        gstreamer1-devel gstreamer1-plugins-base-devel
      )
      ;;
    zypper)
      runtime=(
        libwebkit2gtk-4_1-0 gtk3 libayatana-appindicator3-1 gstreamer
        gstreamer-plugins-base gstreamer-plugins-good gstreamer-plugins-bad
        gstreamer-plugins-ugly gstreamer-plugins-libav gstreamer-plugin-pipewire
        pipewire wireplumber ffmpeg xdg-utils libnotify-tools xdg-desktop-portal
        python3 curl
      )
      build=(
        gcc gcc-c++ make pkgconf-pkg-config "pkgconfig(webkit2gtk-4.1)" gtk3-devel
        libayatana-appindicator3-devel librsvg-devel xdotool-devel
        gstreamer-devel gstreamer-plugins-base-devel
      )
      ;;
    *)
      runtime=()
      build=()
      ;;
  esac
  if [ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ] || command -v Hyprland >/dev/null 2>&1; then
    case $PM in
      pacman|dnf) runtime+=(xdg-desktop-portal-hyprland) ;;
    esac
  fi
  MISSING=()
  for package in "${runtime[@]}"; do
    if ! pkg_installed "$package"; then
      add_missing "$package"
    fi
  done
  if [ "$SOURCE_MODE" = source ]; then
    for package in "${build[@]}"; do
      if ! pkg_installed "$package"; then
        add_missing "$package"
      fi
    done
  fi
}

project_version() {
  awk -F'"' '/^version = "/{print $2; exit}' "$ROOT/rust/Cargo.toml"
}

latest_tag() {
  local json= tag=
  json=$(curl -fsSL --retry 3 --connect-timeout 15 "$API/releases/latest" 2>/dev/null) || json=
  if [ -n "$json" ]; then
    tag=$(printf '%s' "$json" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p')
    tag=${tag%%$'\n'*}
  fi
  if [ -z "$tag" ]; then
    tag=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$GITHUB/releases/latest" 2>/dev/null) || tag=
    tag=${tag##*/tag/}
  fi
  case $tag in
    ""|*"://"*) return 1 ;;
  esac
  printf '%s' "$tag"
}

resolve_source() {
  if [ "$SOURCE_MODE" = auto ]; then
    if [ "$CHECKOUT" = 1 ]; then
      SOURCE_MODE=source
    else
      SOURCE_MODE=release
    fi
  fi
  if [ "$SOURCE_MODE" = source ]; then
    if [ "$CHECKOUT" != 1 ]; then
      die "$(t need_source)"
    fi
    VERSION=$(project_version)
    VERSION=${VERSION:-unknown}
  else
    if [ "$DRY_RUN" = 1 ]; then
      if [ -n "$RELEASE_TAG" ] && [ "$RELEASE_TAG" != latest ]; then
        VERSION=${RELEASE_TAG#v}
      else
        VERSION=latest
      fi
    else
      local tag
      if [ -z "$RELEASE_TAG" ] || [ "$RELEASE_TAG" = latest ]; then
        tag=$(latest_tag) || die "$(t download_failed)"
      else
        tag=$RELEASE_TAG
      fi
      case $tag in
        v*) ;;
        *) tag=v$tag ;;
      esac
      RELEASE_TAG=$tag
      VERSION=${tag#v}
    fi
  fi
  if [ "$SOURCE_MODE" = source ]; then
    SOURCE_LABEL=$(t source_compile)
  else
    SOURCE_LABEL=$(t source_release)
  fi
}

detect_lang() {
  printf 'en'
}

choose_language() {
  if [ "$LANG_SET" = 1 ]; then
    return 0
  fi
  if [ "$ASSUME_YES" = 1 ]; then
    LANG_SEL=$(detect_lang)
    return 0
  fi
  local choice
  choice=$(ui_choose "ClutchBox" "Idioma / Language / Язык" "Idioma / Language / Язык" \
    "es|Español" "en|English" "ru|Русский") || exit 0
  LANG_SEL=${choice%%|*}
  case $LANG_SEL in
    es|en|ru) ;;
    *) LANG_SEL=en ;;
  esac
}

choose_storage() {
  if [ "$STORAGE_SET" = 1 ]; then
    return 0
  fi
  if [ "$ASSUME_YES" = 1 ]; then
    STORAGE=ram
    return 0
  fi
  local choice
  choice=$(ui_choose "$(t storage_title)" "$(t storage_text)" "$(t storage_col)" \
    "ram|$(t storage_ram)" "disk|$(t storage_disk)") || exit 0
  STORAGE=${choice%%|*}
  case $STORAGE in
    ram|disk) ;;
    *) STORAGE=ram ;;
  esac
}

default_clips() {
  local base=
  local name
  for name in "Vídeos" "Videos"; do
    if [ -d "$HOME/$name" ]; then
      base=$HOME/$name
      break
    fi
  done
  if [ -z "$base" ]; then
    base=$HOME/Vídeos
  fi
  printf '%s/ClutchBox' "$base"
}

expand_path() {
  case $1 in
    "~") printf '%s' "$HOME" ;;
    "~/"*) printf '%s/%s' "$HOME" "${1#\~/}" ;;
    '$HOME/'*) printf '%s/%s' "$HOME" "${1#\$HOME/}" ;;
    *) printf '%s' "$1" ;;
  esac
}

normalize_clips() {
  CLIPS_DIR=$(expand_path "$CLIPS_DIR")
  case $CLIPS_DIR in
    /*) ;;
    *) CLIPS_DIR=$HOME/$CLIPS_DIR ;;
  esac
  while [ "${CLIPS_DIR%/}" != "$CLIPS_DIR" ] && [ "$CLIPS_DIR" != "/" ]; do
    CLIPS_DIR=${CLIPS_DIR%/}
  done
  if [ "$CLIPS_DIR" = "/" ] || [ -z "$CLIPS_DIR" ]; then
    die "$(t clips_invalid)"
  fi
}

choose_clips() {
  if [ "$CLIPS_SET" = 1 ]; then
    normalize_clips
    return 0
  fi
  local default
  default=$(default_clips)
  if [ "$ASSUME_YES" = 1 ]; then
    CLIPS_DIR=$default
    normalize_clips
    return 0
  fi
  ui_info "$(t clips_text)"$'\n\n'"$default"
  mkdir -p "$default" 2>/dev/null || true
  local dir
  dir=$(ui_choose_dir "$(t clips_title)" "$(t clips_text)" "$default") || exit 0
  CLIPS_DIR=$dir
  normalize_clips
}

choose_options() {
  if [ "$OPTIONS_SET" = 1 ]; then
    return 0
  fi
  if [ "$ASSUME_YES" = 1 ]; then
    if [ -f "$AUTOSTART_FILE" ]; then
      DO_AUTOSTART=1
    fi
    return 0
  fi
  ui_options || exit 0
}

lang_name() {
  case $LANG_SEL in
    es) printf 'Español' ;;
    en) printf 'English' ;;
    ru) printf 'Русский' ;;
    *) printf '%s' "$LANG_SEL" ;;
  esac
}

storage_name() {
  if [ "$STORAGE" = disk ]; then
    t storage_disk
  else
    t storage_ram
  fi
}

target_name() {
  if [ "$USER_INSTALL" = 1 ]; then
    printf '~/.local'
  else
    printf '/usr'
  fi
}

bool_name() {
  if [ "$1" = 1 ]; then
    t on
  else
    t off
  fi
}

deps_name() {
  if [ "$NO_DEPS" = 1 ]; then
    t deps_skipped
  elif [ ${#MISSING[@]} -eq 0 ]; then
    t packages_none
  else
    printf "$(t packages_missing)" "${#MISSING[@]}"
  fi
}

choose_deps() {
  if [ ${#MISSING[@]} -eq 0 ]; then
    return 0
  fi
  if [ "$DRY_RUN" = 1 ]; then
    return 0
  fi
  if [ "$NO_DEPS" = 1 ]; then
    ui_warn "$(t deps_skip)"
    return 0
  fi
  local list=
  local package
  for package in "${MISSING[@]}"; do
    list="$list  - $package"$'\n'
  done
  if ! ui_yesno "$(printf "$(t deps_missing)" "$list")" yes; then
    NO_DEPS=1
    ui_warn "$(t deps_skip)"
  fi
}

fedora_warn() {
  if [ "$PM" != dnf ] || [ "$NO_DEPS" = 1 ] || [ "$DRY_RUN" = 1 ]; then
    return 0
  fi
  local third=()
  local package
  for package in gstreamer1-libav gstreamer1-plugins-ugly; do
    if ! pkg_installed "$package"; then
      third+=("$package")
    fi
  done
  if [ ${#third[@]} -eq 0 ]; then
    return 0
  fi
  local list=${third[*]}
  ui_info "$(printf "$(t deps_third_text)" "$list" "$list")"
}

confirm_install() {
  local text
  text=$(printf "$(t confirm_text)" \
    "$(lang_name)" "$(storage_name)" "$CLIPS_DIR" \
    "$(bool_name "$DO_AUTOSTART")" "$(bool_name "$DO_LAUNCH")" \
    "$(deps_name)" "$(target_name)" "$SOURCE_LABEL")
  if ! ui_yesno "$text" yes; then
    printf '%s\n' "$(t cancelled)"
    exit 0
  fi
}

show_plan() {
  local plan
  plan=$(printf "$(t dry_run_plan)" \
    "$(lang_name)" "$(storage_name)" "$CLIPS_DIR" \
    "$(bool_name "$DO_AUTOSTART")" "$(bool_name "$DO_LAUNCH")" \
    "$(deps_name)" "$(target_name)" "$SOURCE_LABEL" "$VERSION")
  ui_info "$(printf "$(t dry_run_text)" "$plan")"
}

write_steamos_pacman_script() {
  local script=$1
  shift
  {
    printf '#!/usr/bin/env bash\n'
    printf 'set -uo pipefail\n'
    printf 'packages=(\n'
    printf '  %q\n' "$@"
    printf ')\n'
    cat <<'EOS'
restore_readonly() {
  if command -v steamos-readonly >/dev/null 2>&1; then
    steamos-readonly enable >/dev/null 2>&1 || true
  fi
}
trap restore_readonly EXIT
if command -v steamos-readonly >/dev/null 2>&1; then
  steamos-readonly disable
fi
mkdir -p /var/lib/pacman
if [ ! -d /etc/pacman.d/gnupg ]; then
  pacman-key --init >/dev/null 2>&1 || true
fi
if ! pacman-key --list-keys >/dev/null 2>&1; then
  pacman-key --populate archlinux holo >/dev/null 2>&1 \
    || pacman-key --populate archlinux >/dev/null 2>&1 || true
fi
if ! pacman -S --needed --noconfirm "${packages[@]}"; then
  pacman -Sy --noconfirm
  pacman -S --needed --noconfirm "${packages[@]}"
fi
EOS
  } > "$script"
}

save_steamos_deps_script() {
  if [ "$STEAMOS" != 1 ] || [ ${#MISSING[@]} -eq 0 ]; then
    return 0
  fi
  local file=$DATA_HOME/clutchbox/steamos-deps.sh
  if ! mkdir -p "$(dirname "$file")"; then
    return 0
  fi
  {
    printf '#!/usr/bin/env bash\n'
    printf 'set -euo pipefail\n'
    printf 'packages=(\n'
    printf '  %q\n' "${MISSING[@]}"
    printf ')\n'
    cat <<'EOS'
restore_readonly() {
  sudo steamos-readonly enable >/dev/null 2>&1 || true
}
trap restore_readonly EXIT
sudo steamos-readonly disable
sudo mkdir -p /var/lib/pacman
if [ ! -d /etc/pacman.d/gnupg ]; then
  sudo pacman-key --init >/dev/null 2>&1 || true
fi
if ! sudo pacman-key --list-keys >/dev/null 2>&1; then
  sudo pacman-key --populate archlinux holo >/dev/null 2>&1 \
    || sudo pacman-key --populate archlinux >/dev/null 2>&1 || true
fi
if ! sudo pacman -S --needed --noconfirm "${packages[@]}"; then
  sudo pacman -Sy --noconfirm
  sudo pacman -S --needed --noconfirm "${packages[@]}"
fi
EOS
  } > "$file"
  chmod +x "$file" 2>/dev/null || true
  STEAMOS_DEPS_SCRIPT=$file
}

install_packages() {
  local packages=("$@")
  if [ ${#packages[@]} -eq 0 ]; then
    return 0
  fi
  local script=$WORK/packages.sh
  if [ "$STEAMOS" = 1 ] && [ "$PM" = pacman ]; then
    write_steamos_pacman_script "$script" "${packages[@]}"
  else
  {
    printf '#!/usr/bin/env bash\n'
    printf 'set -euo pipefail\n'
    case $PM in
      pacman)
        printf 'pacman -S --needed --noconfirm'
        printf ' %q' "${packages[@]}"
        printf '\n'
        ;;
      apt)
        printf 'apt-get update\n'
        printf 'DEBIAN_FRONTEND=noninteractive apt-get install -y'
        printf ' %q' "${packages[@]}"
        printf '\n'
        ;;
      dnf)
        printf 'dnf install -y'
        printf ' %q' "${packages[@]}"
        printf '\n'
        ;;
      zypper)
        printf 'zypper --non-interactive --auto-agree-with-licenses install'
        printf ' %q' "${packages[@]}"
        printf '\n'
        ;;
    esac
  } > "$script"
  fi
  chmod +x "$script"
  run_with_progress "$(t deps_progress)" run_root "$script"
}

version_ge() {
  local first
  first=$(printf '%s\n%s\n' "$2" "$1" | sort -V | sed -n '1p')
  [ "$first" = "$2" ]
}

rustc_bin() {
  if [ -x "$HOME/.cargo/bin/rustc" ]; then
    printf '%s' "$HOME/.cargo/bin/rustc"
  else
    command -v rustc 2>/dev/null || true
  fi
}

cargo_bin() {
  if [ -x "$HOME/.cargo/bin/cargo" ]; then
    printf '%s' "$HOME/.cargo/bin/cargo"
  else
    command -v cargo 2>/dev/null || true
  fi
}

rust_ok() {
  local rustc cargo version
  rustc=$(rustc_bin)
  cargo=$(cargo_bin)
  if [ -z "$rustc" ] || [ -z "$cargo" ]; then
    return 1
  fi
  version=$("$rustc" --version 2>/dev/null | awk '{print $2}')
  if [ -z "$version" ]; then
    return 1
  fi
  version_ge "$version" "$MIN_RUST"
}

install_rust() {
  if ! command -v curl >/dev/null 2>&1; then
    die "$(t dep_install_failed)"
  fi
  local installer=$WORK/rustup.sh
  if ! run_with_progress "$(t rust_progress)" curl --proto '=https' --tlsv1.2 -sSf \
    https://sh.rustup.rs -o "$installer"; then
    die "$(t rust_missing)"
  fi
  if ! run_with_progress "$(t rust_progress)" sh "$installer" -y --profile minimal \
    --default-toolchain stable; then
    die "$(t rust_missing)"
  fi
  export PATH="$HOME/.cargo/bin:$PATH"
  if ! rust_ok; then
    die "$(t rust_missing)"
  fi
}

build_from_source() {
  local cargo
  cargo=$(cargo_bin)
  if [ -z "$cargo" ]; then
    die "$(t rust_missing)"
  fi
  run_with_progress "$(t compiling)" "$cargo" build --release \
    --manifest-path "$ROOT/rust/Cargo.toml" \
    -p clutchbox-cli -p clutchbox-daemon -p clutchbox-ui
}

stage_from_source() {
  local bin=$ROOT/rust/target/release
  STAGE=$WORK/stage
  rm -rf "$STAGE"
  install -Dm755 "$bin/clutchbox" "$STAGE/usr/bin/clutchbox"
  install -Dm755 "$bin/clutchbox-daemon" "$STAGE/usr/bin/clutchbox-daemon"
  install -Dm755 "$bin/clutchbox-ui" "$STAGE/usr/bin/clutchbox-ui"
  install -Dm644 "$ROOT/assets/clutchbox.desktop" \
    "$STAGE/usr/share/applications/clutchbox.desktop"
  install -Dm644 "$ROOT/rust/crates/clutchbox-ui/icons/icon.png" \
    "$STAGE/usr/share/icons/hicolor/512x512/apps/clutchbox.png"
  install -Dm644 "$ROOT/rust/crates/clutchbox-ui/icons/128x128.png" \
    "$STAGE/usr/share/icons/hicolor/128x128/apps/clutchbox.png"
  install -Dm644 "$ROOT/rust/crates/clutchbox-ui/icons/32x32.png" \
    "$STAGE/usr/share/icons/hicolor/32x32/apps/clutchbox.png"
  install -Dm644 "$ROOT/README.md" "$STAGE/usr/share/doc/clutchbox/README.md"
  install -Dm644 "$ROOT/LICENSE" "$STAGE/usr/share/doc/clutchbox/LICENSE"
  install -Dm755 "$ROOT/install.sh" "$STAGE/usr/share/doc/clutchbox/install.sh"
}

download_release() {
  local base=$GITHUB/releases/download/$RELEASE_TAG
  local asset=clutchbox-$VERSION-$ARCH.tar.gz
  local dir=$WORK/release
  mkdir -p "$dir"
  if ! run_with_progress "$(t downloading)" curl -fL --retry 3 --connect-timeout 15 \
    "$base/$asset" -o "$dir/$asset"; then
    die "$(t download_failed)"
  fi
  if run_with_progress "$(t downloading)" curl -fsSL --retry 3 --connect-timeout 15 \
    "$base/SHA256SUMS" -o "$dir/SHA256SUMS"; then
    local expected actual
    expected=$(awk -v f="$asset" '$2==f || $2=="./"f || $2=="*"f {print $1; exit}' "$dir/SHA256SUMS")
    actual=$(sha256sum "$dir/$asset" | awk '{print $1}')
    if [ -z "$expected" ] || [ "$expected" != "$actual" ]; then
      die "$(t checksum_fail)"
    fi
  else
    ui_warn "$(t checksum_missing)"
  fi
  mkdir -p "$dir/extract"
  tar -xzf "$dir/$asset" -C "$dir/extract"
  if [ ! -x "$dir/extract/usr/bin/clutchbox" ]; then
    die "$(t download_failed)"
  fi
  STAGE=$dir/extract
}

install_files() {
  local file
  for file in usr/bin/clutchbox usr/bin/clutchbox-daemon usr/bin/clutchbox-ui \
    usr/share/applications/clutchbox.desktop; do
    if [ ! -e "$STAGE/$file" ]; then
      die "$(t install_failed)"
    fi
  done
  local script=$WORK/install-files.sh
  {
    printf '#!/usr/bin/env bash\n'
    printf 'set -euo pipefail\n'
    printf 'install -Dm755 %q /usr/bin/clutchbox\n' "$STAGE/usr/bin/clutchbox"
    printf 'install -Dm755 %q /usr/bin/clutchbox-daemon\n' "$STAGE/usr/bin/clutchbox-daemon"
    printf 'install -Dm755 %q /usr/bin/clutchbox-ui\n' "$STAGE/usr/bin/clutchbox-ui"
    printf 'install -Dm644 %q /usr/share/applications/clutchbox.desktop\n' \
      "$STAGE/usr/share/applications/clutchbox.desktop"
    for file in 512x512 128x128 32x32; do
      if [ -f "$STAGE/usr/share/icons/hicolor/$file/apps/clutchbox.png" ]; then
        printf 'install -Dm644 %q /usr/share/icons/hicolor/%s/apps/clutchbox.png\n' \
          "$STAGE/usr/share/icons/hicolor/$file/apps/clutchbox.png" "$file"
      fi
    done
    if [ -f "$STAGE/usr/share/doc/clutchbox/README.md" ]; then
      printf 'install -Dm644 %q /usr/share/doc/clutchbox/README.md\n' \
        "$STAGE/usr/share/doc/clutchbox/README.md"
    fi
    if [ -f "$STAGE/usr/share/doc/clutchbox/LICENSE" ]; then
      printf 'install -Dm644 %q /usr/share/doc/clutchbox/LICENSE\n' \
        "$STAGE/usr/share/doc/clutchbox/LICENSE"
    fi
    if [ -f "$STAGE/usr/share/doc/clutchbox/install.sh" ]; then
      printf 'install -Dm755 %q /usr/share/doc/clutchbox/install.sh\n' \
        "$STAGE/usr/share/doc/clutchbox/install.sh"
    fi
    printf 'if command -v update-desktop-database >/dev/null 2>&1; then update-desktop-database -q /usr/share/applications || true; fi\n'
    printf 'if command -v gtk-update-icon-cache >/dev/null 2>&1; then gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true; fi\n'
  } > "$script"
  chmod +x "$script"
  run_with_progress "$(t files_progress)" run_root "$script"
}

install_files_user() {
  local src=$STAGE/usr
  local icon=$ICONS_DIR/512x512/apps/clutchbox.png
  local file
  for file in bin/clutchbox bin/clutchbox-daemon bin/clutchbox-ui \
    share/applications/clutchbox.desktop; do
    if [ ! -e "$src/$file" ]; then
      die "$(t install_failed)"
    fi
  done
  mkdir -p "$BIN_DIR" "$APPS_DIR" "$ICONS_DIR/512x512/apps" \
    "$ICONS_DIR/128x128/apps" "$ICONS_DIR/32x32/apps" "$DOC_DIR"
  install -m755 "$src/bin/clutchbox" "$BIN_DIR/clutchbox"
  install -m755 "$src/bin/clutchbox-daemon" "$BIN_DIR/clutchbox-daemon"
  install -m755 "$src/bin/clutchbox-ui" "$BIN_DIR/clutchbox-ui"
  for file in 512x512 128x128 32x32; do
    if [ -f "$src/share/icons/hicolor/$file/apps/clutchbox.png" ]; then
      install -m644 "$src/share/icons/hicolor/$file/apps/clutchbox.png" \
        "$ICONS_DIR/$file/apps/clutchbox.png"
    fi
  done
  if [ ! -f "$icon" ]; then
    icon=clutchbox
  fi
  awk -v exe="$BIN_DIR/clutchbox" -v icon="$icon" '
    /^Exec=/ { print "Exec=" exe; next }
    /^TryExec=/ { print "TryExec=" exe; next }
    /^Icon=/ { print "Icon=" icon; next }
    { print }
  ' "$src/share/applications/clutchbox.desktop" > "$APPS_DIR/clutchbox.desktop"
  chmod 644 "$APPS_DIR/clutchbox.desktop"
  if [ -f "$src/share/doc/clutchbox/README.md" ]; then
    install -m644 "$src/share/doc/clutchbox/README.md" "$DOC_DIR/README.md"
  fi
  if [ -f "$src/share/doc/clutchbox/LICENSE" ]; then
    install -m644 "$src/share/doc/clutchbox/LICENSE" "$DOC_DIR/LICENSE"
  fi
  if [ -f "$src/share/doc/clutchbox/install.sh" ]; then
    install -m755 "$src/share/doc/clutchbox/install.sh" "$DOC_DIR/install.sh"
  fi
  mkdir -p "$(dirname "$ENV_FILE")"
  printf 'PATH=${HOME}/.local/bin:${PATH}\n' > "$ENV_FILE"
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q "$APPS_DIR" || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f "$ICONS_DIR" || true
  fi
}

toml_escape() {
  local value=$1
  value=${value//\\/\\\\}
  value=${value//\"/\\\"}
  value=${value//$'\n'/\\n}
  value=${value//$'\r'/\\r}
  value=${value//$'\t'/\\t}
  printf '%s' "$value"
}

write_config() {
  mkdir -p "$CONFIG_DIR" || {
    ui_warn "$(printf "$(t config_kept)" "$CONFIG_PATH")"
    return 1
  }
  if command -v python3 >/dev/null 2>&1; then
    if CB_CFG_PATH="$CONFIG_PATH" CB_CFG_LANG="$LANG_SEL" CB_CFG_STORAGE="$STORAGE" \
      CB_CFG_DIR="$CLIPS_DIR" python3 - <<'PY'
import os
import re
import sys
import tomllib

path = os.environ["CB_CFG_PATH"]
lang = os.environ["CB_CFG_LANG"]
storage = os.environ["CB_CFG_STORAGE"]
clips = os.environ["CB_CFG_DIR"]

text = ""
if os.path.exists(path):
    with open(path, "r", encoding="utf-8") as handle:
        text = handle.read()

if text.strip():
    try:
        tomllib.loads(text)
    except Exception:
        sys.exit(3)

lines = text.splitlines()

def quote(value):
    value = value.replace("\\", "\\\\").replace('"', '\\"')
    value = value.replace("\n", "\\n").replace("\r", "\\r").replace("\t", "\\t")
    return '"' + value + '"'

def bounds(section):
    start = None
    end = len(lines)
    header = re.compile(r"^\[" + re.escape(section) + r"\]\s*(?:#.*)?$")
    for index, line in enumerate(lines):
        stripped = line.strip()
        if header.match(stripped):
            start = index
            continue
        if start is not None and re.match(r"^\[", stripped):
            end = index
            break
    return start, end

def set_value(section, key, value):
    start, end = bounds(section)
    if start is None:
        if lines and lines[-1].strip():
            lines.append("")
        lines.append("[" + section + "]")
        lines.append(key + " = " + quote(value))
        return
    pattern = re.compile(r"^\s*" + re.escape(key) + r"\s*=")
    for index in range(start + 1, end):
        if pattern.match(lines[index]):
            lines[index] = key + " = " + quote(value)
            return
    lines.insert(end, key + " = " + quote(value))

set_value("capture", "buffer_storage", storage)
set_value("library", "dir", clips)
set_value("ui", "language", lang)

result = "\n".join(lines) + "\n"
try:
    tomllib.loads(result)
except Exception:
    sys.exit(4)

temporary = path + ".tmp"
with open(temporary, "w", encoding="utf-8") as handle:
    handle.write(result)
os.replace(temporary, path)
PY
    then
      return 0
    fi
    ui_warn "$(printf "$(t config_kept)" "$CONFIG_PATH")"
    return 1
  fi
  if [ -f "$CONFIG_PATH" ]; then
    ui_warn "$(t no_python)"
    return 1
  fi
  {
    printf '[capture]\n'
    printf 'buffer_storage = "%s"\n\n' "$STORAGE"
    printf '[library]\n'
    printf 'dir = "%s"\n\n' "$(toml_escape "$CLIPS_DIR")"
    printf '[ui]\n'
    printf 'language = "%s"\n' "$LANG_SEL"
  } > "$CONFIG_PATH"
}

write_autostart() {
  if [ "$DO_AUTOSTART" = 1 ]; then
    if ! mkdir -p "$(dirname "$AUTOSTART_FILE")"; then
      ui_warn "$(printf "$(t autostart_failed)" "$AUTOSTART_FILE")"
      return 0
    fi
    local exec_cmd=clutchbox icon=clutchbox
    if [ "$USER_INSTALL" = 1 ]; then
      exec_cmd=$BIN_DIR/clutchbox
      if [ -f "$ICONS_DIR/512x512/apps/clutchbox.png" ]; then
        icon=$ICONS_DIR/512x512/apps/clutchbox.png
      fi
    fi
    if ! cat > "$AUTOSTART_FILE" <<EOF
[Desktop Entry]
Type=Application
Name=ClutchBox
Comment=Replay buffer and game clips for Linux
Exec=$exec_cmd --background
Icon=$icon
Terminal=false
X-GNOME-Autostart-enabled=true
EOF
    then
      ui_warn "$(printf "$(t autostart_failed)" "$AUTOSTART_FILE")"
    fi
  else
    rm -f "$AUTOSTART_FILE"
  fi
}

launch_app() {
  if [ "$DO_LAUNCH" != 1 ]; then
    return 0
  fi
  local bin=/usr/bin/clutchbox
  if [ "$USER_INSTALL" = 1 ]; then
    bin=$BIN_DIR/clutchbox
  fi
  if [ ! -x "$bin" ]; then
    bin=$(command -v clutchbox 2>/dev/null || true)
  fi
  if [ -z "$bin" ] || [ ! -x "$bin" ]; then
    ui_warn "$(t launch_fail)"
    return 0
  fi
  if command -v setsid >/dev/null 2>&1; then
    setsid "$bin" >/dev/null 2>&1 < /dev/null &
  else
    nohup "$bin" >/dev/null 2>&1 < /dev/null &
  fi
}

config_library_dir() {
  local cfg=$1 value=
  if [ -f "$cfg" ]; then
    value=$(awk -F'"' '/^\[library\]/{inlib=1; next} /^\[/{inlib=0} inlib && /^[[:space:]]*dir[[:space:]]*=/{print $2; exit}' "$cfg")
  fi
  if [ -z "$value" ]; then
    value=$(default_clips)
  fi
  value=$(expand_path "$value")
  case $value in
    /*) printf '%s' "$value" ;;
    *) default_clips ;;
  esac
}

uninstall_mode() {
  local system_installed=0 user_installed=0
  if [ -e /usr/bin/clutchbox ] || [ -e /usr/bin/clutchbox-daemon ] || [ -e /usr/bin/clutchbox-ui ]; then
    system_installed=1
  fi
  if [ "$USER_INSTALL" = 1 ] && { [ -e "$BIN_DIR/clutchbox" ] || [ -e "$BIN_DIR/clutchbox-daemon" ] || [ -e "$BIN_DIR/clutchbox-ui" ]; }; then
    user_installed=1
  fi
  if [ "$system_installed" = 0 ] && [ "$user_installed" = 0 ]; then
    ui_info "$(t uninstall_not_installed)"
    return 0
  fi
  if [ "$DRY_RUN" = 1 ]; then
    ui_info "$(t uninstall_text)"
    return 0
  fi
  local remove_config=$REMOVE_CONFIG
  local remove_clips=$REMOVE_CLIPS
  local library=
  if [ "$ASSUME_YES" != 1 ]; then
    ui_yesno "$(t uninstall_confirm)" yes || exit 0
    if ui_yesno "$(t uninstall_remove_config)" no; then
      remove_config=1
    fi
    if ui_yesno "$(t uninstall_remove_clips)" no; then
      remove_clips=1
    fi
  fi
  library=$(config_library_dir "$CONFIG_PATH")
  if command -v realpath >/dev/null 2>&1; then
    local canonical
    canonical=$(realpath -m -- "$library" 2>/dev/null || true)
    if [ -n "$canonical" ]; then
      library=$canonical
    fi
  fi
  while [ "${library%/}" != "$library" ] && [ "$library" != "/" ]; do
    library=${library%/}
  done
  if [ "$remove_clips" = 1 ]; then
    case $library in
      ""|"/"|"$HOME") die "$(t clips_invalid)" ;;
    esac
    case $library in
      "$HOME"/*) ;;
      *)
        case $library in
          /usr|/usr/*|/etc|/etc/*|/var|/var/*|/boot|/boot/*|/bin|/bin/*|/sbin|/sbin/*) die "$(t clips_invalid)" ;;
          /lib|/lib/*|/lib32|/lib32/*|/lib64|/lib64/*|/opt|/opt/*|/srv|/srv/*) die "$(t clips_invalid)" ;;
          /proc|/proc/*|/sys|/sys/*|/dev|/dev/*|/run|/run/*|/home|/home/*) die "$(t clips_invalid)" ;;
        esac
        local depth
        depth=$(printf '%s' "$library" | awk -F/ '{print NF - 1}')
        if [ "$depth" -lt 2 ]; then
          die "$(t clips_invalid)"
        fi
        ;;
    esac
  fi
  local script=$WORK/uninstall.sh
  if [ "$system_installed" = 1 ]; then
    {
      printf '#!/usr/bin/env bash\n'
      printf 'set -euo pipefail\n'
      printf 'rm -f /usr/bin/clutchbox /usr/bin/clutchbox-daemon /usr/bin/clutchbox-ui\n'
      printf 'rm -f /usr/share/applications/clutchbox.desktop\n'
      printf 'rm -f /usr/share/icons/hicolor/512x512/apps/clutchbox.png\n'
      printf 'rm -f /usr/share/icons/hicolor/128x128/apps/clutchbox.png\n'
      printf 'rm -f /usr/share/icons/hicolor/32x32/apps/clutchbox.png\n'
      printf 'rm -rf /usr/share/doc/clutchbox\n'
      printf 'if command -v update-desktop-database >/dev/null 2>&1; then update-desktop-database -q /usr/share/applications || true; fi\n'
      printf 'if command -v gtk-update-icon-cache >/dev/null 2>&1; then gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true; fi\n'
    } > "$script"
    chmod +x "$script"
    run_with_progress "$(t uninstall_progress)" run_root "$script" || die "$(t install_failed)"
  fi
  if [ "$user_installed" = 1 ]; then
    rm -f "$BIN_DIR/clutchbox" "$BIN_DIR/clutchbox-daemon" "$BIN_DIR/clutchbox-ui"
    rm -f "$APPS_DIR/clutchbox.desktop"
    rm -f "$ICONS_DIR/512x512/apps/clutchbox.png" \
      "$ICONS_DIR/128x128/apps/clutchbox.png" \
      "$ICONS_DIR/32x32/apps/clutchbox.png"
    rm -rf "$DOC_DIR"
    rm -f "$ENV_FILE"
    if command -v update-desktop-database >/dev/null 2>&1; then
      update-desktop-database -q "$APPS_DIR" || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1; then
      gtk-update-icon-cache -q -t -f "$ICONS_DIR" || true
    fi
  fi
  rm -f "$AUTOSTART_FILE"
  if [ "$remove_config" = 1 ]; then
    rm -rf -- "$CONFIG_DIR" "$STATE_DIR" "$CACHE_DIR"
  fi
  local message
  message=$(t uninstall_done)
  if [ "$remove_clips" = 1 ]; then
    rm -rf -- "$library"
    message="$message"$'\n\n'"$(t uninstall_clips_removed)"
  else
    message="$message"$'\n\n'"$(printf "$(t uninstall_clips_kept)" "$library")"
  fi
  if [ "$remove_config" = 1 ]; then
    message="$message"$'\n\n'"$(t uninstall_removed)"
  fi
  ui_info "$message"
}

main() {
  parse_args "$@"
  if [ "$(id -u)" -eq 0 ]; then
    printf '%s\n' "$(t root_error)" >&2
    exit 1
  fi
  detect_checkout
  detect_ui
  if [ -r /dev/tty ]; then
    TTY=/dev/tty
  fi
  ensure_interactive
  choose_language
  setup_paths
  detect_pm
  if [ "$MODE" = uninstall ]; then
    uninstall_mode
    return 0
  fi
  if [ "$ATOMIC" = 1 ]; then
    die "$(t atomic_text)"
  fi
  if [ "$PM" = none ] && [ "$ASSUME_YES" != 1 ]; then
    ui_warn "$(t unsupported)"
  fi
  resolve_source
  compute_deps
  ui_info "$(printf "$(t welcome_text)" "$(target_name)" "$DISTRO" "$ARCH" "$SOURCE_LABEL" "$VERSION")"
  if [ "$STEAMOS" = 1 ]; then
    ui_info "$(t steamos_info)"
  fi
  choose_storage
  choose_clips
  choose_options
  choose_deps
  fedora_warn
  confirm_install
  if [ "$DRY_RUN" = 1 ]; then
    show_plan
    return 0
  fi
  if [ ${#MISSING[@]} -gt 0 ] && [ "$NO_DEPS" != 1 ]; then
    install_packages "${MISSING[@]}" || die "$(t dep_install_failed)"
    save_steamos_deps_script
  fi
  if [ "$SOURCE_MODE" = source ]; then
    if ! rust_ok; then
      if [ "$NO_DEPS" = 1 ]; then
        die "$(t rust_missing)"
      fi
      ui_info "$(printf "$(t rust_install)" "$MIN_RUST")"
      install_rust
    fi
    build_from_source || die "$(t build_failed)"
    stage_from_source
  else
    download_release
  fi
  if [ "$USER_INSTALL" = 1 ]; then
    install_files_user || die "$(t install_failed)"
  else
    install_files || die "$(t install_failed)"
  fi
  write_config || true
  if ! mkdir -p "$CLIPS_DIR/Clips"; then
    ui_warn "$(printf "$(t clips_failed)" "$CLIPS_DIR")"
  fi
  write_autostart
  launch_app
  local message
  message=$(printf "$(t done_text)" "$VERSION")
  if [ "$STEAMOS" = 1 ]; then
    message="$message"$'\n\n'"$(t steamos_done)"
    if [ -n "$STEAMOS_DEPS_SCRIPT" ]; then
      message="$message"$'\n\n'"$(printf "$(t steamos_deps_saved)" "$STEAMOS_DEPS_SCRIPT")"
    fi
  fi
  ui_info "$message"
}

WORK=$(mktemp -d "${TMPDIR:-/tmp}/clutchbox-install.XXXXXX")
trap 'rm -rf "$WORK"' EXIT

main "$@"
