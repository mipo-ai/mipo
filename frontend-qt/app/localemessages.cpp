#include "localemessages.h"

#include <QHash>
#include <QRegularExpression>

namespace {

enum class Lang {
    ZhCN,
    ZhTW,
    EnUS,
    Ja,
    Ko,
    Fr,
    De,
    Es,
    PtBR,
    Ru
};

Lang parseLang(const QString &code)
{
    if (code == QStringLiteral("zh-CN")) return Lang::ZhCN;
    if (code == QStringLiteral("zh-TW")) return Lang::ZhTW;
    if (code == QStringLiteral("ja")) return Lang::Ja;
    if (code == QStringLiteral("ko")) return Lang::Ko;
    if (code == QStringLiteral("fr")) return Lang::Fr;
    if (code == QStringLiteral("de")) return Lang::De;
    if (code == QStringLiteral("es")) return Lang::Es;
    if (code == QStringLiteral("pt-BR")) return Lang::PtBR;
    if (code == QStringLiteral("ru")) return Lang::Ru;
    return Lang::EnUS;
}

struct MultiText {
    const char *zhCN;
    const char *zhTW;
    const char *enUS;
    const char *ja;
    const char *ko;
    const char *fr;
    const char *de;
    const char *es;
    const char *ptBR;
    const char *ru;

    QString pick(Lang lang) const
    {
        const char *selected = enUS;
        switch (lang) {
        case Lang::ZhCN: selected = zhCN; break;
        case Lang::ZhTW: selected = (zhTW && zhTW[0]) ? zhTW : zhCN; break;
        case Lang::EnUS: selected = enUS; break;
        case Lang::Ja:   selected = (ja && ja[0]) ? ja : enUS; break;
        case Lang::Ko:   selected = (ko && ko[0]) ? ko : enUS; break;
        case Lang::Fr:   selected = (fr && fr[0]) ? fr : enUS; break;
        case Lang::De:   selected = (de && de[0]) ? de : enUS; break;
        case Lang::Es:   selected = (es && es[0]) ? es : enUS; break;
        case Lang::PtBR: selected = (ptBR && ptBR[0]) ? ptBR : enUS; break;
        case Lang::Ru:   selected = (ru && ru[0]) ? ru : enUS; break;
        }
        return QString::fromUtf8(selected ? selected : "");
    }
};

struct CodeEntry {
    const char *code;
    MultiText text;
};

struct ExactEntry {
    const char *source;
    MultiText text;
};

const CodeEntry kCodeTable[] = {
    {"INVALID_CREDENTIALS", {
        "邮箱或密码不正确，请检查后重试。", "電子郵件或密碼不正確，請檢查後重試。",
        "Incorrect email or password. Please check and try again.",
        "メールアドレスまたはパスワードが正しくありません。", "이메일 또는 비밀번호가 올바르지 않습니다.",
        "E-mail ou mot de passe incorrect.", "E-Mail oder Passwort ist falsch.",
        "Correo o contraseña incorrectos.", "E-mail ou senha incorretos.",
        "Неверная почта или пароль."
    }},
    {"EMAIL_CODE_INVALID", {
        "验证码无效或已过期，请重新获取。", "驗證碼無效或已過期，請重新取得。",
        "Verification code is invalid or expired. Please request a new one.",
        "認証コードが無効か期限切れです。再取得してください。", "인증 코드가 유효하지 않거나 만료되었습니다.",
        "Code de vérification invalide ou expiré.", "Bestätigungscode ungültig oder abgelaufen.",
        "El código de verificación no es válido o ha caducado.", "Código de verificação inválido ou expirado.",
        "Код подтверждения недействителен или истёк."
    }},
    {"EMAIL_CODE_RATE_LIMITED", {
        "验证码请求过于频繁，请稍后重试。", "驗證碼請求過於頻繁，請稍後重試。",
        "Too many verification code requests. Please wait and try again.",
        "認証コードの送信回数が多すぎます。しばらくしてから再試行してください。", "인증 코드 요청이 너무 많습니다. 잠시 후 다시 시도하세요.",
        "Trop de demandes de code. Réessayez plus tard.", "Zu viele Code-Anfragen. Bitte warten Sie kurz.",
        "Demasiadas solicitudes de código. Inténtalo más tarde.", "Muitas solicitações de código. Tente novamente em breve.",
        "Слишком много запросов кода. Повторите позже."
    }},
    {"EMAIL_SENDER_UNAVAILABLE", {
        "邮箱验证码服务尚未配置，请稍后再试。", "電子郵件驗證碼服務尚未設定，請稍後再試。",
        "Email verification service is not configured yet. Please try later.",
        "メール認証サービスはまだ構成されていません。", "이메일 인증 서비스가 아직 구성되지 않았습니다.",
        "Le service de vérification par e-mail n'est pas configuré.", "Der E-Mail-Verifizierungsdienst ist nicht konfiguriert.",
        "El servicio de verificación por correo no está configurado.", "O serviço de verificação por e-mail não está configurado.",
        "Служба подтверждения по почте пока не настроена."
    }},
    {"EMAIL_SEND_FAILED", {
        "验证码邮件发送失败，请稍后重试。", "驗證碼郵件傳送失敗，請稍後重試。",
        "Failed to send verification email. Please try again later.",
        "認証メールの送信に失敗しました。しばらくしてから再試行してください。", "인증 이메일 전송에 실패했습니다.",
        "Échec de l'envoi de l'e-mail de vérification.", "Bestätigungs-E-Mail konnte nicht gesendet werden.",
        "Error al enviar el correo de verificación.", "Falha ao enviar o e-mail de verificação.",
        "Не удалось отправить письмо с кодом."
    }},
    {"ACCOUNT_DISABLED", {
        "账号已停用，请联系管理员。", "帳號已停用，請聯絡管理員。",
        "This account has been disabled. Please contact an administrator.",
        "このアカウントは無効になっています。管理者にお問い合わせください。", "이 계정은 비활성화되었습니다. 관리자에게 문의하세요.",
        "Ce compte est désactivé. Contactez un administrateur.", "Dieses Konto wurde deaktiviert. Kontaktieren Sie den Administrator.",
        "Esta cuenta está deshabilitada. Contacta al administrador.", "Esta conta foi desativada. Contate o administrador.",
        "Аккаунт отключён. Обратитесь к администратору."
    }},
    {"TOO_MANY_ATTEMPTS", {
        "登录尝试过多，请稍后再试。", "登入嘗試過多，請稍後再試。",
        "Too many sign-in attempts. Please try again later.",
        "ログイン試行が多すぎます。しばらくしてから再試行してください。", "로그인 시도가 너무 많습니다. 잠시 후 다시 시도하세요.",
        "Trop de tentatives de connexion. Réessayez plus tard.", "Zu viele Anmeldeversuche. Bitte versuchen Sie es später erneut.",
        "Demasiados intentos de inicio de sesión. Inténtalo más tarde.", "Muitas tentativas de login. Tente novamente mais tarde.",
        "Слишком много попыток входа. Попробуйте позже."
    }},
    {"REGISTRATION_CLOSED", {
        "当前暂未开放注册。你仍可先以访客身份浏览界面。", "目前暫未開放註冊。您仍可先以訪客身分瀏覽介面。",
        "Registration is currently closed. You can still browse in guest mode.",
        "現在新規登録は停止しています。ゲストモードで閲覧できます。", "현재 회원가입이 닫혀 있습니다. 게스트 모드로 둘러볼 수 있습니다.",
        "Les inscriptions sont fermées. Vous pouvez naviguer en mode invité.", "Registrierung derzeit geschlossen. Gastmodus weiterhin verfügbar.",
        "El registro está cerrado. Puedes explorar en modo invitado.", "O registro está fechado. Você pode explorar como visitante.",
        "Регистрация закрыта. Вы можете продолжить в гостевом режиме."
    }},
    {"INVALID_USERNAME", {
        "账号名格式不正确，请检查后重试。", "帳號名稱格式不正確，請檢查後重試。",
        "Invalid username format. Please check and try again.",
        "ユーザー名の形式が正しくありません。", "사용자 이름 형식이 올바르지 않습니다.",
        "Format du nom d'utilisateur invalide.", "Ungültiges Benutzernamenformat.",
        "Formato de nombre de usuario no válido.", "Formato de nome de usuário inválido.",
        "Некорректный формат имени пользователя."
    }},
    {"INVALID_PASSWORD", {
        "密码不符合要求，请检查后重试。", "密碼不符合要求，請檢查後重試。",
        "Password does not meet requirements. Please check and try again.",
        "パスワードが要件を満たしていません。", "비밀번호가 요구 사항을 충족하지 않습니다.",
        "Le mot de passe ne respecte pas les exigences.", "Passwort entspricht nicht den Anforderungen.",
        "La contraseña no cumple los requisitos.", "A senha não atende aos requisitos.",
        "Пароль не соответствует требованиям."
    }},
    {"USERNAME_TAKEN", {
        "这个账号名已被使用。", "此帳號名稱已被使用。",
        "This username is already taken.",
        "このユーザー名は既に使用されています。", "이미 사용 중인 사용자 이름입니다.",
        "Ce nom d'utilisateur est déjà pris.", "Dieser Benutzername ist bereits vergeben.",
        "Este nombre de usuario ya está en uso.", "Este nome de usuário já está em uso.",
        "Это имя пользователя уже занято."
    }},
    {"USERNAME_RESERVED", {
        "这个账号名暂不可用。", "此帳號名稱暫不可用。",
        "This username is reserved and unavailable.",
        "このユーザー名は予約されているため使用できません。", "이 사용자 이름은 사용할 수 없습니다.",
        "Ce nom d'utilisateur est réservé.", "Dieser Benutzername ist reserviert.",
        "Este nombre de usuario está reservado.", "Este nome de usuário está reservado.",
        "Это имя пользователя зарезервировано."
    }},
    {"EMAIL_REQUIRED", {
        "请输入邮箱地址。", "請輸入電子郵件地址。",
        "Please enter an email address.",
        "メールアドレスを入力してください。", "이메일 주소를 입력하세요.",
        "Veuillez saisir une adresse e-mail.", "Bitte geben Sie eine E-Mail-Adresse ein.",
        "Introduce una dirección de correo.", "Digite um endereço de e-mail.",
        "Введите адрес электронной почты."
    }},
    {"EMAIL_INVALID", {
        "邮箱地址格式不正确。", "電子郵件地址格式不正確。",
        "Invalid email address format.",
        "メールアドレスの形式が正しくありません。", "이메일 주소 형식이 올바르지 않습니다.",
        "Format d'adresse e-mail invalide.", "Ungültige E-Mail-Adresse.",
        "Formato de correo electrónico no válido.", "Formato de e-mail inválido.",
        "Неверный формат адреса электронной почты."
    }},
    {"EMAIL_TAKEN", {
        "这个邮箱已绑定其他账号。", "此電子郵件已綁定其他帳號。",
        "This email is already linked to another account.",
        "このメールアドレスは既に別のアカウントで使用されています。", "이 이메일은 이미 다른 계정에 연결되어 있습니다.",
        "Cet e-mail est déjà associé à un autre compte.", "Diese E-Mail ist bereits mit einem anderen Konto verknüpft.",
        "Este correo ya está vinculado a otra cuenta.", "Este e-mail já está vinculado a outra conta.",
        "Эта почта уже привязана к другому аккаунту."
    }},
    {"EMAIL_RESERVED", {
        "该邮箱用于超级管理员，请使用现有管理员密码登录。", "此電子郵件用於超級管理員，請使用管理員密碼登入。",
        "This email is reserved for the administrator account. Sign in with your admin password.",
        "このメールは管理者専用です。管理者パスワードでログインしてください。", "관리자 전용 이메일입니다. 관리자 비밀번호로 로그인하세요.",
        "Cet e-mail est réservé à l'administrateur.", "Diese E-Mail ist für den Administrator reserviert.",
        "Este correo está reservado para el administrador.", "Este e-mail é reservado para o administrador.",
        "Эта почта зарезервирована для администратора."
    }},
    {"DISPLAY_NAME_REQUIRED", {
        "请输入显示名称。", "請輸入顯示名稱。",
        "Please enter a display name.",
        "表示名を入力してください。", "표시 이름을 입력하세요.",
        "Veuillez saisir un nom d'affichage.", "Bitte geben Sie einen Anzeigenamen ein.",
        "Introduce un nombre para mostrar.", "Digite um nome de exibição.",
        "Введите отображаемое имя."
    }},
    {"ACCOUNT_SERVER_UNREACHABLE", {
        "暂时无法连接账号服务，请检查网络后重试。", "暫時無法連線帳號服務，請檢查網路後重試。",
        "Unable to reach the account server. Please check your network and retry.",
        "アカウントサーバーに接続できません。ネットワークを確認してください。", "계정 서버에 연결할 수 없습니다. 네트워크를 확인하세요.",
        "Impossible de joindre le serveur de compte. Vérifiez votre réseau.", "Kontoserver nicht erreichbar. Bitte Netzwerk prüfen.",
        "No se puede conectar con el servidor de cuentas. Revisa tu red.", "Não foi possível conectar ao servidor de contas. Verifique a rede.",
        "Не удалось подключиться к серверу аккаунта. Проверьте сеть."
    }},
    {"SESSION_EXPIRED", {
        "登录已超过 30 天有效期，请重新登录。", "登入已超過 30 天有效期，請重新登入。",
        "Your session has expired. Please sign in again.",
        "セッションの有効期限が切れました。再度ログインしてください。", "세션이 만료되었습니다. 다시 로그인하세요.",
        "Votre session a expiré. Veuillez vous reconnecter.", "Ihre Sitzung ist abgelaufen. Bitte melden Sie sich erneut an.",
        "Tu sesión ha expirado. Vuelve a iniciar sesión.", "Sua sessão expirou. Faça login novamente.",
        "Срок действия сеанса истёк. Войдите снова."
    }},
    {"AUTH_REQUIRED", {
        "登录状态已失效，请重新登录。", "登入狀態已失效，請重新登入。",
        "Authentication required. Please sign in first.",
        "ログインが必要です。先にサインインしてください。", "로그인이 필요합니다. 먼저 로그인하세요.",
        "Authentification requise. Veuillez vous connecter.", "Anmeldung erforderlich. Bitte melden Sie sich an.",
        "Inicio de sesión requerido. Inicia sesión primero.", "Autenticação necessária. Faça login primeiro.",
        "Требуется вход. Пожалуйста, войдите в аккаунт."
    }},
    {"MEMORY_SIGN_IN_REQUIRED", {
        "云端记忆会话已失效，请重新登录。", "雲端記憶工作階段已失效，請重新登入。",
        "Cloud memory session expired. Please sign in again.",
        "クラウド記憶セッションが無効です。再ログインしてください。", "클라우드 메모리 세션이 만료되었습니다. 다시 로그인하세요.",
        "La session mémoire cloud a expiré. Reconnectez-vous.", "Cloud-Memory-Sitzung abgelaufen. Bitte erneut anmelden.",
        "La sesión de memoria en la nube ha caducado. Inicia sesión de nuevo.", "A sessão de memória na nuvem expirou. Entre novamente.",
        "Сеанс облачной памяти истёк. Войдите снова."
    }},
    {"MEMORY_DEVICE_NOT_READY", {
        "设备加密握手未完成，请重新登录。", "裝置加密交握未完成，請重新登入。",
        "Device encryption handshake is not ready. Please sign in again.",
        "デバイスの暗号化ハンドシェイクが完了していません。", "장치 암호화 핸드셰이크가 완료되지 않았습니다.",
        "La poignée de main chiffrée de l'appareil n'est pas prête.", "Geräteverschlüsselung nicht bereit. Bitte erneut anmelden.",
        "El enlace cifrado del dispositivo no está listo.", "A conexão criptografada do dispositivo não está pronta.",
        "Шифрованное подключение устройства не готово."
    }},
    {"AGENT_CONFIG_INVALID", {
        "Agent 配置文件格式无法识别，未覆盖原文件。", "Agent 設定檔格式無法辨識，未覆寫原檔案。",
        "Agent configuration file format is invalid. Original file was left untouched.",
        "Agent 設定ファイルの形式が無効です。元のファイルは変更されていません。", "Agent 구성 파일 형식이 잘못되어 원본 파일을 덮어쓰지 않았습니다.",
        "Format de configuration de l'agent invalide.", "Ungültiges Agent-Konfigurationsformat.",
        "El formato de configuración del agente no es válido.", "Formato de configuração do agente inválido.",
        "Неверный формат файла конфигурации агента."
    }},
    {"AGENT_CONFIG_WRITE_FAILED", {
        "Agent 配置写入失败，请检查文件权限。", "Agent 設定寫入失敗，請檢查檔案權限。",
        "Failed to write agent configuration. Please check file permissions.",
        "Agent 設定の書き込みに失敗しました。権限を確認してください。", "Agent 구성 저장에 실패했습니다. 파일 권한을 확인하세요.",
        "Échec de l'écriture de la configuration de l'agent.", "Agent-Konfiguration konnte nicht geschrieben werden.",
        "Error al guardar la configuración del agente.", "Falha ao gravar a configuração do agente.",
        "Не удалось записать конфигурацию агента."
    }},
    {"MARKETPLACE_UNAVAILABLE", {
        "官方应用目录服务暂时不可用，请检查网络连接或稍后重试。", "官方應用目錄服務暫時無法使用，請檢查網路連線或稍後重試。",
        "The official app marketplace catalog is temporarily unavailable. Check your network and try again.",
        "公式アプリカタログに接続できません。ネットワークを確認して再試行してください。", "공식 앱 카탈로그에 연결할 수 없습니다. 네트워크를 확인하고 다시 시도하세요.",
        "Le catalogue officiel des applications est temporairement indisponible.", "Der offizielle App-Katalog ist vorübergehend nicht erreichbar.",
        "El catálogo oficial de aplicaciones no está disponible temporalmente.", "O catálogo oficial de aplicativos está temporariamente indisponível.",
        "Официальный каталог приложений временно недоступен."
    }},
    {"PACKAGE_INVALID", {
        "应用安装包校验未通过（包结构、清单或文件数量不符合规范）。", "應用安裝包校驗未通過（封裝結構、清單或檔案數量不符合規範）。",
        "App package validation failed (invalid structure, manifest, or file count).",
        "アプリパッケージの検証に失敗しました（構造・マニフェスト・ファイル数が無効です）。", "앱 패키지 검증에 실패했습니다(구조, 매니페스트 또는 파일 수 오류).",
        "Validation du paquet d'application échouée.", "Validierung des App-Pakets fehlgeschlagen.",
        "Error al validar el paquete de la aplicación.", "Falha na validação do pacote do aplicativo.",
        "Ошибка проверки пакета приложения."
    }},
    {"PACKAGE_TOO_LARGE", {
        "应用安装包体积超过允许上限。", "應用安裝包體積超過允許上限。",
        "App package size exceeds the maximum allowed limit.",
        "アプリパッケージのサイズが上限を超えています。", "앱 패키지 크기가 허용 한도를 초과했습니다.",
        "La taille du paquet dépasse la limite autorisée.", "Das App-Paket überschreitet die maximale Größe.",
        "El tamaño del paquete supera el límite permitido.", "O tamanho do pacote excede o limite permitido.",
        "Размер пакета приложения превышает допустимый предел."
    }},
    {"PACKAGE_HASH_MISMATCH", {
        "应用安装包完整性（SHA-256）校验失败，请重试下载。", "應用安裝包完整性（SHA-256）校驗失敗，請重試下載。",
        "Downloaded app package failed its signed size or SHA-256 integrity check.",
        "ダウンロードしたパッケージの SHA-256 整合性検証に失敗しました。", "다운로드한 앱 패키지의 SHA-256 무결성 검증에 실패했습니다.",
        "La vérification d'intégrité SHA-256 du paquet a échoué.", "SHA-256-Integritätsprüfung des App-Pakets fehlgeschlagen.",
        "Falló la verificación SHA-256 del paquete descargado.", "Falha na verificação SHA-256 do pacote baixado.",
        "Ошибка проверки целостности SHA-256 пакета."
    }},
    {"PACKAGE_UNAVAILABLE", {
        "当前操作系统暂无可用的应用安装包。", "目前作業系統暫無可用的應用安裝包。",
        "No compatible package is published for this operating system.",
        "この OS 向けの対応パッケージは公開されていません。", "현재 운영체제에 호환되는 패키지가 없습니다.",
        "Aucun paquet compatible n'est disponible pour ce système.", "Für dieses Betriebssystem ist kein Paket verfügbar.",
        "No hay ningún paquete compatible para este sistema operativo.", "Nenhum pacote compatível publicado para este sistema.",
        "Для вашей операционной системы нет доступного пакета."
    }},
    {"DOWNLOAD_FAILED", {
        "无法下载应用安装包，请检查网络或代理设置后重试。", "無法下載應用安裝包，請檢查網路或代理設定後重試。",
        "Failed to download the app package. Check your network or proxy settings and retry.",
        "アプリパッケージのダウンロードに失敗しました。ネットワークを確認してください。", "앱 패키지를 다운로드하지 못했습니다. 네트워크를 확인 후 다시 시도하세요.",
        "Échec du téléchargement du paquet d'application.", "Download des App-Pakets fehlgeschlagen.",
        "Error al descargar el paquete de la aplicación.", "Falha ao baixar o pacote do aplicativo.",
        "Не удалось загрузить пакет приложения."
    }},
    {"INSTALL_FAILED", {
        "应用安装失败，请检查磁盘空间与目录权限后重试。", "應用安裝失敗，請檢查磁碟空間與目錄權限後重試。",
        "App installation failed. Check available disk space and permissions, then retry.",
        "アプリのインストールに失敗しました。空き容量と権限を確認してください。", "앱 설치에 실패했습니다. 디스크 공간과 권한을 확인하세요.",
        "L'installation de l'application a échoué.", "Installation der Anwendung fehlgeschlagen.",
        "Error al instalar la aplicación.", "Falha ao instalar o aplicativo.",
        "Не удалось установить приложение."
    }},
    {"CANCELLED", {
        "操作已取消。", "操作已取消。",
        "Operation cancelled.",
        "操作がキャンセルされました。", "작업이 취소되었습니다.",
        "Opération annulée.", "Vorgang abgebrochen.",
        "Operación cancelada.", "Operação cancelada.",
        "Операция отменена."
    }},
    {"NO_UPDATE", {
        "当前已是最新版本，仅版本号升级时允许更新。", "目前已是最新版本，僅版本號升級時允許更新。",
        "This app is already up to date. Updates require a newer version number.",
        "すでに最新バージョンです。更新には新しいバージョン番号が必要です。", "이미 최신 버전입니다. 버전 번호가 올라간 경우에만 업데이트할 수 있습니다.",
        "Cette application est déjà à jour. Une version supérieure est requise.", "Diese App ist bereits aktuell. Updates erfordern eine höhere Versionsnummer.",
        "La aplicación ya está actualizada. Solo se permite actualizar a una versión superior.", "Este aplicativo já está atualizado. Atualizações exigem uma versão mais recente.",
        "Приложение уже обновлено. Обновление возможно только при повышении версии."
    }},
    {"ALREADY_INSTALLED", {
        "该应用已经安装。", "此應用已經安裝。",
        "This app is already installed.",
        "このアプリは既にインストールされています。", "이 앱은 이미 설치되어 있습니다.",
        "Cette application est déjà installée.", "Diese Anwendung ist bereits installiert.",
        "Esta aplicación ya está instalada.", "Este aplicativo já está instalado.",
        "Это приложение уже установлено."
    }},
    {"APP_NOT_FOUND", {
        "未找到该应用。", "找不到此應用。",
        "The requested app was not found.",
        "指定されたアプリが見つかりません。", "해당 앱을 찾을 수 없습니다.",
        "Application introuvable.", "Anwendung nicht gefunden.",
        "No se encontró la aplicación.", "Aplicativo não encontrado.",
        "Приложение не найдено."
    }},
    {"APP_NOT_VISIBLE", {
        "该应用当前未对新安装开放。", "此應用目前未對新安裝開放。",
        "This app is not currently available for new installations.",
        "このアプリは現在新規インストールできません。", "이 앱은 현재 신규 설치가 불가능합니다.",
        "Cette application n'est pas disponible à l'installation.", "Diese App steht derzeit nicht zur Installation bereit.",
        "Esta aplicación no está disponible para nuevas instalaciones.", "Este aplicativo não está disponível para novas instalações.",
        "Это приложение недоступно для новой установки."
    }},
    {"BUILTIN_APP_RESERVED", {
        "该应用为 MIPO 平台内置保留组件。", "此應用為 MIPO 平台內建保留元件。",
        "This app is a built-in component of the MIPO platform.",
        "このアプリは MIPO プラットフォームの組み込みコンポーネントです。", "이 앱은 MIPO 플랫폼 기본 내장 구성 요소입니다.",
        "Cette application est intégrée à la plateforme MIPO.", "Diese App ist eine integrierte Komponente von MIPO.",
        "Esta aplicación es un componente integrado de MIPO.", "Este aplicativo é um componente integrado da plataforma MIPO.",
        "Это встроенный компонент платформы MIPO."
    }},
    {"VERSION_REVOKED", {
        "该版本已被官方撤回，请安装最新版本。", "此版本已被官方撤回，請安裝最新版本。",
        "This version has been revoked. Please install a newer release.",
        "このバージョンは取り消されました。最新バージョンをインストールしてください。", "이 버전은 철회되었습니다. 최신 버전을 설치하세요.",
        "Cette version a été révoquée. Installez une version plus récente.", "Diese Version wurde zurückgezogen. Installieren Sie eine neuere Version.",
        "Esta versión ha sido revocada. Instala una versión más reciente.", "Esta versão foi revogada. Instale uma versão mais recente.",
        "Эта версия отозвана. Установите более новую версию."
    }},
    {"JOB_NOT_FOUND", {
        "未找到对应的安装任务记录。", "找不到對應的安裝任務紀錄。",
        "Installation job was not found.",
        "インストールジョブが見つかりません。", "설치 작업을 찾을 수 없습니다.",
        "Tâche d'installation introuvable.", "Installationsauftrag nicht gefunden.",
        "No se encontró la tarea de instalación.", "Tarefa de instalação não encontrada.",
        "Задача установки не найдена."
    }},
    {"HOST_UNAVAILABLE", {
        "本地服务进程未就绪或已断开，请重试或重启应用。", "本機服務程序未就緒或已中斷，請重試或重啟應用。",
        "Local host service is unavailable or disconnected. Please retry or restart the app.",
        "ローカルホストサービスに接続できません。再試行するかアプリを再起動してください。", "로컬 호스트 서비스에 연결할 수 없습니다. 다시 시도하거나 앱을 재시작하세요.",
        "Le service local est indisponible. Réessayez ou redémarrez l'application.", "Lokaler Host-Dienst nicht verfügbar. Bitte neu starten.",
        "El servicio local no está disponible. Reintenta o reinicia la aplicación.", "Serviço local indisponível. Tente novamente ou reinicie o aplicativo.",
        "Локальная служба недоступна. Повторите попытку или перезапустите приложение."
    }},
    {"NETWORK_ERROR", {
        "网络连接异常，请检查网络或代理设置后重试。", "網路連線異常，請檢查網路或代理設定後重試。",
        "Network connection error. Please check your network or proxy settings and retry.",
        "ネットワーク接続エラーが発生しました。接続を確認してください。", "네트워크 연결 오류가 발생했습니다. 네트워크 설정을 확인하세요.",
        "Erreur de connexion réseau. Vérifiez vos paramètres réseau.", "Netzwerkverbindungsfehler. Bitte prüfen Sie Ihre Verbindung.",
        "Error de conexión de red. Comprueba tu red o proxy.", "Erro de conexão de rede. Verifique sua rede ou proxy.",
        "Ошибка сетевого подключения. Проверьте сеть или прокси."
    }},
    {"REMOTE_ERROR", {
        "远程服务返回异常，请稍后重试。", "遠端服務回傳異常，請稍後重試。",
        "The remote service returned an error. Please try again later.",
        "リモートサービスでエラーが発生しました。しばらくしてから再試行してください。", "원격 서비스에서 오류가 발생했습니다. 잠시 후 다시 시도하세요.",
        "Le service distant a renvoyé une erreur.", "Der Remote-Dienst hat einen Fehler gemeldet.",
        "El servicio remoto devolvió un error.", "O serviço remoto retornou um erro.",
        "Удалённая служба вернула ошибку."
    }},
    {"INVALID_INPUT", {
        "输入参数格式不正确，请检查后重试。", "輸入參數格式不正確，請檢查後重試。",
        "Invalid input parameters. Please check and try again.",
        "入力パラメータが正しくありません。", "입력 매개변수가 올바르지 않습니다.",
        "Paramètres d'entrée invalides.", "Ungültige Eingabeparameter.",
        "Parámetros de entrada no válidos.", "Parâmetros de entrada inválidos.",
        "Некорректные входные параметры."
    }},
    {"UPDATE_FAILED", {
        "软件更新失败，请检查网络后重试。", "軟體更新失敗，請檢查網路後重試。",
        "Software update failed. Please check your network and retry.",
        "ソフトウェアの更新に失敗しました。ネットワークを確認して再試行してください。", "소프트웨어 업데이트에 실패했습니다. 네트워크를 확인하고 다시 시도하세요.",
        "Échec de la mise à jour logicielle.", "Software-Update fehlgeschlagen.",
        "Error al actualizar el software.", "Falha ao atualizar o software.",
        "Ошибка обновления программного обеспечения."
    }},
    {"UPDATE_LAUNCH_FAILED", {
        "无法启动更新安装程序，请稍后重试或手动覆盖安装。", "無法啟動更新安裝程式，請稍後重試或手動覆蓋安裝。",
        "Could not launch the update installer. Please retry or install manually.",
        "更新インストーラーを起動できませんでした。", "업데이트 설치 프로그램을 실행할 수 없습니다.",
        "Impossible de lancer le programme de mise à jour.", "Update-Installer konnte nicht gestartet werden.",
        "No se pudo iniciar el instalador de actualizaciones.", "Não foi possível iniciar o instalador da atualização.",
        "Не удалось запустить установщик обновления."
    }},
    {"VAULT_LOCKED", {
        "本地加密库尚未解锁，请先输入恢复口令解锁。", "本機加密庫尚未解鎖，請先輸入復原口令解鎖。",
        "Local encrypted vault is locked. Please unlock it first.",
        "ローカル暗号化保管庫がロックされています。先にロックを解除してください。", "로컬 암호화 금고가 잠겨 있습니다. 먼저 잠금을 해제하세요.",
        "Le coffre-fort local est verrouillé. Déverrouillez-le d'abord.", "Lokaler Tresor ist gesperrt. Bitte zuerst entsperren.",
        "La bóveda cifrada local está bloqueada. Desbloquéala primero.", "O cofre criptografado local está bloqueado. Desbloqueie primeiro.",
        "Локальное хранилище заблокировано. Сначала разблокируйте его."
    }},
    {"VAULT_INVALID_PASSPHRASE", {
        "恢复口令不正确，请重新输入。", "復原口令不正確，請重新輸入。",
        "Invalid recovery passphrase. Please try again.",
        "リカバリーパスフレーズが正しくありません。", "복구 암호가 올바르지 않습니다.",
        "Phrase de récupération incorrecte.", "Ungültige Wiederherstellungs-Passphrase.",
        "Frase de recuperación incorrecta.", "Frase de recuperação incorreta.",
        "Неверная кодовая фраза восстановления."
    }},
    {"FORBIDDEN", {
        "当前账号没有执行该操作的权限。", "目前帳號沒有執行此操作的權限。",
        "You do not have permission to perform this action.",
        "この操作を実行する権限がありません。", "이 작업을 수행할 권한이 없습니다.",
        "Vous n'avez pas l'autorisation d'effectuer cette action.", "Sie haben keine Berechtigung für diese Aktion.",
        "No tienes permiso para realizar esta acción.", "Você não tem permissão para executar esta ação.",
        "У вас нет прав на выполнение этого действия."
    }},
    {"PERMISSION_DENIED", {
        "权限不足，请在权限管理中开启对应授权。", "權限不足，請在權限管理中開啟對應授權。",
        "Permission denied. Enable the required permission in Agent Management.",
        "権限が不足しています。権限管理で許可を有効にしてください。", "권한이 거부되었습니다. 권한 관리에서 필요한 권한을 활성화하세요.",
        "Autorisation refusée. Activez la permission requise.", "Zugriff verweigert. Aktivieren Sie die erforderliche Berechtigung.",
        "Permiso denegado. Habilita el permiso necesario.", "Permissão negada. Ative a permissão necessária.",
        "Доступ запрещён. Включите необходимое разрешение."
    }},
    {"MCP_SCOPE_DENIED", {
        "MCP 授权范围不足，请在 Agent 管理中放行对应权限。", "MCP 授權範圍不足，請在 Agent 管理中放行對應權限。",
        "MCP scope denied. Grant the required scope in Agent Management.",
        "MCP スコープが拒否されました。Agent 管理で許可してください。", "MCP 권한 범위가 거부되었습니다. Agent 관리에서 허용하세요.",
        "Portée MCP refusée. Autorisez-la dans la gestion des agents.", "MCP-Bereich verweigert. In der Agent-Verwaltung freigeben.",
        "Alcance MCP denegado. Concédelo en Gestión de agentes.", "Escopo MCP negado. Conceda no Gerenciamento de Agentes.",
        "Область доступа MCP отклонена. Разрешите её в управлении агентами."
    }},
    {"APP_AI_DENIED", {
        "该应用当前禁止 AI 操作，请在权限管理中允许。", "此應用目前禁止 AI 操作，請在權限管理中允許。",
        "AI access to this app is disabled. Enable it in Agent Management.",
        "このアプリへの AI 操作は拒否されています。", "이 앱에 대한 AI 접근이 차단되어 있습니다.",
        "L'accès IA à cette application est refusé.", "KI-Zugriff auf diese App ist deaktiviert.",
        "El acceso de IA a esta aplicación está desactivado.", "O acesso da IA a este aplicativo está bloqueado.",
        "Доступ ИИ к этому приложению запрещён."
    }},
    {"APP_AI_READ_ONLY", {
        "该应用当前处于 AI 只读模式，无法执行修改操作。", "此應用目前處於 AI 唯讀模式，無法執行修改操作。",
        "This app is currently in AI read-only mode.",
        "このアプリは現在 AI 読み取り専用モードです。", "이 앱은 현재 AI 읽기 전용 모드입니다.",
        "Cette application est en mode lecture seule pour l'IA.", "Diese App befindet sich im KI-Nur-Lese-Modus.",
        "Esta aplicación está en modo de solo lectura para la IA.", "Este aplicativo está no modo somente leitura para IA.",
        "Приложение находится в режиме только для чтения для ИИ."
    }},
    {"FEEDBACK_INVALID", {
        "请填写有效的反馈内容。", "請填寫有效的回饋內容。",
        "Please enter valid feedback details.",
        "有効なフィードバック内容を入力してください。", "유효한 피드백 내용을 입력하세요.",
        "Veuillez saisir un retour valide.", "Bitte geben Sie gültiges Feedback ein.",
        "Introduce comentarios válidos.", "Digite um feedback válido.",
        "Введите корректный текст отзыва."
    }},
    {"METHOD_NOT_FOUND", {
        "本地服务不支持此接口方法（请确认客户端与本地服务版本一致后重试）。", "本機服務不支援此介面方法（請確認用戶端與本機服務版本一致後重試）。",
        "Unknown host method. Please ensure the client and local host service are on the same version.",
        "ローカルホストがこのメソッドに対応していません。アプリとサービスのバージョンを確認してください。", "로컬 호스트가 이 메서드를 지원하지 않습니다. 앱과 서비스 버전을 확인하세요.",
        "Méthode hôte inconnue. Vérifiez que le client et le service local sont à jour.", "Unbekannte Host-Methode. Bitte Client und lokalen Dienst aktualisieren.",
        "Método de host desconocido. Asegúrate de que el cliente y el servicio estén actualizados.", "Método de host desconhecido. Verifique se o cliente e o serviço local estão atualizados.",
        "Неизвестный метод локальной службы. Убедитесь, что клиент и служба обновлены."
    }},
    {"METHOD_INVALID", {
        "请求方法不受支持。", "請求方法不受支援。",
        "Unsupported request method.",
        "サポートされていないリクエストメソッドです。", "지원되지 않는 요청 메서드입니다.",
        "Méthode de requête non prise en charge.", "Nicht unterstützte Anfragemethode.",
        "Método de solicitud no compatible.", "Método de solicitação não suportado.",
        "Неподдерживаемый метод запроса."
    }},
    {"ADMIN_CALL_INVALID", {
        "后台管理请求参数无效。", "後台管理請求參數無效。",
        "Invalid admin console request.",
        "管理コンソールのリクエストが無効です。", "관리자 콘솔 요청이 잘못되었습니다.",
        "Requête d'administration invalide.", "Ungültige Admin-Anfrage.",
        "Solicitud de consola de administración no válida.", "Solicitação do console administrativo inválida.",
        "Некорректный запрос панели администратора."
    }},
    {"ACTIVITY_INVALID", {
        "AI 操作记录数据格式无效。", "AI 操作紀錄資料格式無效。",
        "MCP activity log format is invalid.",
        "MCP アクティビティログの形式が無効です。", "MCP 활동 로그 형식이 잘못되었습니다.",
        "Format du journal d'activité MCP invalide.", "Ungültiges MCP-Aktivitätsprotokollformat.",
        "Formato de registro de actividad MCP no válido.", "Formato do registro de atividade MCP inválido.",
        "Неверный формат журнала активности MCP."
    }},
    {"ACTIVITY_READ_FAILED", {
        "读取 AI 操作记录失败。", "讀取 AI 操作紀錄失敗。",
        "Failed to read MCP activity log.",
        "MCP アクティビティログの読み込みに失敗しました。", "MCP 활동 로그를 읽지 못했습니다.",
        "Impossible de lire le journal d'activité MCP.", "MCP-Aktivitätsprotokoll konnte nicht gelesen werden.",
        "No se pudo leer el registro de actividad MCP.", "Falha ao ler o registro de atividade MCP.",
        "Не удалось прочитать журнал активности MCP."
    }},
    {"ACTIVITY_WRITE_FAILED", {
        "写入 AI 操作记录失败。", "寫入 AI 操作紀錄失敗。",
        "Failed to write MCP activity log.",
        "MCP アクティビティログの書き込みに失敗しました。", "MCP 활동 로그를 저장하지 못했습니다.",
        "Impossible d'écrire le journal d'activité MCP.", "MCP-Aktivitätsprotokoll konnte nicht geschrieben werden.",
        "No se pudo escribir el registro de actividad MCP.", "Falha ao gravar o registro de atividade MCP.",
        "Не удалось записать журнал активности MCP."
    }},
    {"ACTIVITY_TOO_LARGE", {
        "AI 操作记录超出体积限制。", "AI 操作紀錄超出體積限制。",
        "MCP activity log exceeds the maximum size limit.",
        "MCP アクティビティログがサイズ上限を超えています。", "MCP 활동 로그가 크기 제한을 초과했습니다.",
        "Le journal d'activité MCP dépasse la taille maximale.", "MCP-Aktivitätsprotokoll überschreitet die Maximalgröße.",
        "El registro de actividad MCP supera el límite de tamaño.", "O registro de atividade MCP excede o limite de tamanho.",
        "Журнал активности MCP превышает допустимый размер."
    }},
    {"CACHE_READ_FAILED", {
        "读取本地缓存失败。", "讀取本機快取失敗。",
        "Failed to read local cache.",
        "ローカルキャッシュの読み込みに失敗しました。", "로컬 캐시를 읽지 못했습니다.",
        "Échec de lecture du cache local.", "Lokaler Cache konnte nicht gelesen werden.",
        "Error al leer la caché local.", "Falha ao ler o cache local.",
        "Не удалось прочитать локальный кэш."
    }},
    {"CODEX_MEMORY_NOT_FOUND", {
        "未在本机找到可导入的 Codex 记忆目录。", "未在本機找到可匯入的 Codex 記憶目錄。",
        "No local Codex memory directory was found.",
        "インポート可能な Codex 記憶が見つかりません。", "가져올 수 있는 Codex 메모리를 찾을 수 없습니다.",
        "Aucune mémoire Codex locale introuvable.", "Kein lokaler Codex-Speicher gefunden.",
        "No se encontró memoria local de Codex.", "Memória local do Codex não encontrada.",
        "Локальная память Codex не найдена."
    }},
    {"FILE_READ_FAILED", {
        "读取本地文件失败，请检查文件路径与权限。", "讀取本機檔案失敗，請檢查檔案路徑與權限。",
        "Failed to read file. Check the path and permissions.",
        "ファイルの読み込みに失敗しました。パスと権限を確認してください。", "파일을 읽지 못했습니다. 경로와 권한을 확인하세요.",
        "Échec de lecture du fichier.", "Datei konnte nicht gelesen werden.",
        "Error al leer el archivo.", "Falha ao ler o arquivo.",
        "Не удалось прочитать файл."
    }},
    {"FILE_WRITE_FAILED", {
        "写入本地文件失败，请检查目录权限与磁盘空间。", "寫入本機檔案失敗，請檢查目錄權限與磁碟空間。",
        "Failed to write file. Check directory permissions and disk space.",
        "ファイルの書き込みに失敗しました。権限と空き容量を確認してください。", "파일을 쓰지 못했습니다. 권한과 디스크 공간을 확인하세요.",
        "Échec d'écriture du fichier.", "Datei konnte nicht geschrieben werden.",
        "Error al escribir el archivo.", "Falha ao gravar o arquivo.",
        "Не удалось записать файл."
    }},
    {"HOST_INTERNAL", {
        "本地服务内部状态异常，请重试或重启应用。", "本機服務內部狀態異常，請重試或重啟應用。",
        "Local host internal error. Please retry or restart the app.",
        "ローカルホストで内部エラーが発生しました。", "로컬 호스트 내부 오류가 발생했습니다.",
        "Erreur interne du service local.", "Interner Fehler des lokalen Dienstes.",
        "Error interno del servicio local.", "Erro interno do serviço local.",
        "Внутренняя ошибка локальной службы."
    }},
    {"INTERNAL_ERROR", {
        "服务内部处理异常，请稍后重试。", "服務內部處理異常，請稍後重試。",
        "Internal error. Please try again.",
        "内部エラーが発生しました。再試行してください。", "내부 오류가 발생했습니다. 다시 시도하세요.",
        "Erreur interne. Veuillez réessayer.", "Interner Fehler. Bitte erneut versuchen.",
        "Error interno. Inténtalo de nuevo.", "Erro interno. Tente novamente.",
        "Внутренняя ошибка. Повторите попытку."
    }},
    {"INSPECTOR_UNAVAILABLE", {
        "安全检测组件未找到或未就绪。", "安全檢測元件未找到或未就緒。",
        "Security inspector is unavailable.",
        "セキュリティ検査コンポーネントが利用できません。", "보안 검사 도구를 사용할 수 없습니다.",
        "L'inspecteur de sécurité est indisponible.", "Sicherheitsinspektor nicht verfügbar.",
        "El inspector de seguridad no está disponible.", "Inspetor de segurança indisponível.",
        "Инспектор безопасности недоступен."
    }},
    {"INSPECTOR_EXEC_FAILED", {
        "启动安全检测组件失败。", "啟動安全檢測元件失敗。",
        "Failed to start security inspector.",
        "セキュリティ検査の起動に失敗しました。", "보안 검사 실행에 실패했습니다.",
        "Échec du lancement de l'inspecteur de sécurité.", "Sicherheitsinspektor konnte nicht gestartet werden.",
        "No se pudo iniciar el inspector de seguridad.", "Falha ao iniciar o inspetor de segurança.",
        "Не удалось запустить инспектор безопасности."
    }},
    {"INSPECTOR_RUN_FAILED", {
        "安全检测未通过，请查看检测报告。", "安全檢測未通過，請檢視檢測報告。",
        "Security inspection failed. Please review the report.",
        "セキュリティ検査に合格しませんでした。", "보안 검사를 통과하지 못했습니다.",
        "L'inspection de sécurité a échoué.", "Sicherheitsprüfung fehlgeschlagen.",
        "La inspección de seguridad falló.", "A inspeção de segurança falhou.",
        "Проверка безопасности не пройдена."
    }},
    {"INVALID_APP_ID", {
        "应用标识（App ID）格式无效。", "應用識別碼（App ID）格式無效。",
        "Invalid application ID.",
        "アプリ ID の形式が無効です。", "앱 ID 형식이 올바르지 않습니다.",
        "Identifiant d'application invalide.", "Ungültige Anwendungs-ID.",
        "ID de aplicación no válido.", "ID de aplicativo inválido.",
        "Некорректный идентификатор приложения."
    }},
    {"INVALID_PACKAGE", {
        "应用安装包格式无效。", "應用安裝包格式無效。",
        "Invalid application package.",
        "アプリパッケージが無効です。", "앱 패키지가 유효하지 않습니다.",
        "Paquet d'application invalide.", "Ungültiges App-Paket.",
        "Paquete de aplicación no válido.", "Pacote de aplicativo inválido.",
        "Некорректный пакет приложения."
    }},
    {"INVALID_PERMISSION", {
        "权限声明格式无效。", "權限宣告格式無效。",
        "Invalid permission specification.",
        "権限の指定が無効です。", "권한 지정이 잘못되었습니다.",
        "Spécification d'autorisation invalide.", "Ungültige Berechtigungsangabe.",
        "Especificación de permiso no válida.", "Especificação de permissão inválida.",
        "Некорректное описание разрешения."
    }},
    {"IO_ERROR", {
        "本地文件读写发生 I/O 错误，请检查磁盘与权限。", "本機檔案讀寫發生 I/O 錯誤，請檢查磁碟與權限。",
        "Local I/O error. Check disk availability and permissions.",
        "ローカル I/O エラーが発生しました。", "로컬 I/O 오류가 발생했습니다.",
        "Erreur d'E/S locale.", "Lokaler E/A-Fehler.",
        "Error de E/S local.", "Erro de E/S local.",
        "Локальная ошибка ввода-вывода."
    }},
    {"KEYRING_UNAVAILABLE", {
        "系统钥匙串/安全凭据库暂不可用。", "系統鑰匙圈/安全憑證庫暫不可用。",
        "System keychain / credential store is unavailable.",
        "システムのキーチェーンが利用できません。", "시스템 키체인/자격 증명 저장소를 사용할 수 없습니다.",
        "Le trousseau système est indisponible.", "System-Schlüsselbund nicht verfügbar.",
        "El llavero del sistema no está disponible.", "O chaveiro do sistema não está disponível.",
        "Системное хранилище ключей недоступно."
    }},
    {"LOCAL_SECRET_INVALID", {
        "本地安全凭据格式损坏，请重新登录。", "本機安全憑證格式損壞，請重新登入。",
        "Local credential data is invalid. Please sign in again.",
        "ローカル認証情報が無効です。再ログインしてください。", "로컬 보안 자격 증명이 손상되었습니다. 다시 로그인하세요.",
        "Identifiants locaux invalides. Reconnectez-vous.", "Lokale Zugangsdaten ungültig. Bitte neu anmelden.",
        "Credenciales locales no válidas. Inicia sesión de nuevo.", "Credenciais locais inválidas. Entre novamente.",
        "Локальные учётные данные повреждены. Войдите снова."
    }},
    {"LOCAL_SECRET_UNAVAILABLE", {
        "未找到本地安全凭据，请重新登录。", "找不到本機安全憑證，請重新登入。",
        "Local credentials unavailable. Please sign in again.",
        "ローカル認証情報が見つかりません。再ログインしてください。", "로컬 보안 자격 증명을 찾을 수 없습니다.",
        "Identifiants locaux introuvables.", "Lokale Zugangsdaten nicht verfügbar.",
        "Credenciales locales no disponibles.", "Credenciais locais indisponíveis.",
        "Локальные учётные данные недоступны."
    }},
    {"MARKETPLACE_CACHE_FAILED", {
        "保存应用目录本地缓存失败。", "儲存應用目錄本機快取失敗。",
        "Failed to cache marketplace catalog locally.",
        "アプリカタログのキャッシュ保存に失敗しました。", "앱 카탈로그 캐시 저장에 실패했습니다.",
        "Échec de mise en cache du catalogue.", "Katalog konnte nicht zwischengespeichert werden.",
        "Error al almacenar en caché el catálogo.", "Falha ao armazenar catálogo em cache.",
        "Не удалось кэшировать каталог приложений."
    }},
    {"MARKETPLACE_INVALID", {
        "应用市场目录数据格式无效。", "應用市場目錄資料格式無效。",
        "Marketplace catalog format is invalid.",
        "アプリカタログの形式が無効です。", "앱 카탈로그 형식이 잘못되었습니다.",
        "Format du catalogue d'applications invalide.", "Ungültiges Katalogformat.",
        "El formato del catálogo no es válido.", "Formato do catálogo inválido.",
        "Неверный формат каталога приложений."
    }},
    {"MARKETPLACE_SIGNATURE_INVALID", {
        "应用市场签名校验未通过，已拒绝加载。", "應用市場簽章校驗未通過，已拒絕載入。",
        "Marketplace catalog signature verification failed.",
        "アプリカタログの署名検証に失敗しました。", "앱 카탈로그 서명 검증에 실패했습니다.",
        "Échec de vérification de la signature du catalogue.", "Signaturprüfung des Katalogs fehlgeschlagen.",
        "Error al verificar la firma del catálogo.", "Falha na verificação da assinatura do catálogo.",
        "Ошибка проверки подписи каталога."
    }},
    {"MARKETPLACE_UNTRUSTED_KEY", {
        "应用市场签名密钥不受信任。", "應用市場簽章金鑰不受信任。",
        "Marketplace catalog signing key is not trusted.",
        "アプリカタログの署名鍵が信頼されていません。", "앱 카탈로그 서명 키를 신뢰할 수 없습니다.",
        "Clé de signature du catalogue non fiable.", "Signaturschlüssel des Katalogs nicht vertrauenswürdig.",
        "Clave de firma del catálogo no confiable.", "Chave de assinatura do catálogo não confiável.",
        "Ключ подписи каталога не доверенный."
    }},
    {"MARKETPLACE_TOO_LARGE", {
        "应用市场目录响应超出大小限制。", "應用市場目錄回應超出大小限制。",
        "Marketplace catalog response exceeds size limit.",
        "アプリカタログのサイズが上限を超えています。", "앱 카탈로그 응답이 크기 제한을 초과했습니다.",
        "Le catalogue dépasse la limite de taille.", "Katalogantwort überschreitet die Größenbegrenzung.",
        "La respuesta del catálogo supera el límite.", "A resposta do catálogo excede o limite.",
        "Ответ каталога превышает допустимый размер."
    }},
    {"MARKETPLACE_ROLLBACK", {
        "应用版本回滚失败。", "應用版本回滾失敗。",
        "App version rollback failed.",
        "アプリのロールバックに失敗しました。", "앱 버전 롤백에 실패했습니다.",
        "Échec de la restauration de version.", "Rollback der App-Version fehlgeschlagen.",
        "Error al revertir la versión de la aplicación.", "Falha ao reverter a versão do aplicativo.",
        "Не удалось откатить версию приложения."
    }},
    {"ROLLBACK_UNAVAILABLE", {
        "当前应用没有可回滚的历史版本。", "目前應用沒有可回滾的歷史版本。",
        "No previous version is available to roll back.",
        "ロールバック可能な以前のバージョンはありません。", "롤백할 이전 버전이 없습니다.",
        "Aucune version précédente disponible pour la restauration.", "Keine vorherige Version für ein Rollback verfügbar.",
        "No hay una versión anterior para revertir.", "Nenhuma versão anterior disponível para reverter.",
        "Нет предыдущей версии для отката."
    }},
    {"MEMORY_INVALID", {
        "记忆请求参数或工具名称无效。", "記憶請求參數或工具名稱無效。",
        "Invalid memory request or unsupported tool.",
        "記憶リクエストまたはツールが無効です。", "메모리 요청 또는 도구가 올바르지 않습니다.",
        "Requête mémoire ou outil invalide.", "Ungültige Memory-Anfrage oder Tool.",
        "Solicitud de memoria o herramienta no válida.", "Solicitação de memória ou ferramenta inválida.",
        "Некорректный запрос или инструмент памяти."
    }},
    {"MEMORY_ENCRYPTION_INVALID", {
        "记忆端到端加解密校验失败，请重新登录。", "記憶端對端加解密校驗失敗，請重新登入。",
        "Memory encryption check failed. Please sign in again.",
        "記憶の暗号化検証に失敗しました。再ログインしてください。", "메모리 암호화 검증에 실패했습니다. 다시 로그인하세요.",
        "Échec du chiffrement de la mémoire. Reconnectez-vous.", "Memory-Verschlüsselungsprüfung fehlgeschlagen.",
        "Error de cifrado de memoria. Inicia sesión de nuevo.", "Falha na criptografia de memória. Entre novamente.",
        "Ошибка шифрования памяти. Войдите снова."
    }},
    {"MEMORY_IMPORT_EXPIRED", {
        "记忆导入会话已过期，请重新发起导入。", "記憶匯入工作階段已過期，請重新發起匯入。",
        "Memory import session expired. Please restart the import.",
        "インポートセッションが期限切れです。やり直してください。", "가져오기 세션이 만료되었습니다. 다시 시도하세요.",
        "Session d'importation expirée. Veuillez recommencer.", "Import-Sitzung abgelaufen. Bitte erneut starten.",
        "Sesión de importación caducada. Reinicia la importación.", "Sessão de importação expirada. Reinicie.",
        "Сеанс импорта истёк. Начните заново."
    }},
    {"MEMORY_TOO_LARGE", {
        "记忆内容超出单次提交大小限制。", "記憶內容超出單次提交大小限制。",
        "Memory payload exceeds the maximum size limit.",
        "記憶データがサイズ上限を超えています。", "메모리 데이터가 크기 제한을 초과했습니다.",
        "Les données mémoire dépassent la taille maximale.", "Memory-Daten überschreiten das Größenlimit.",
        "Los datos de memoria superan el límite de tamaño.", "Os dados de memória excedem o limite.",
        "Размер данных памяти превышает лимит."
    }},
    {"PACKAGE_WRITE_FAILED", {
        "写入应用安装包失败。", "寫入應用安裝包失敗。",
        "Failed to write application package.",
        "アプリパッケージの書き込みに失敗しました。", "앱 패키지를 저장하지 못했습니다.",
        "Échec d'écriture du paquet d'application.", "App-Paket konnte nicht geschrieben werden.",
        "Error al escribir el paquete.", "Falha ao gravar o pacote.",
        "Не удалось записать пакет приложения."
    }},
    {"PACKAGING_FAILED", {
        "打包 .mipoapp 应用包失败。", "打包 .mipoapp 應用包失敗。",
        "Failed to build .mipoapp package.",
        ".mipoapp パッケージの作成に失敗しました。", ".mipoapp 패키지 생성에 실패했습니다.",
        "Échec de la création du paquet .mipoapp.", "Erstellen des .mipoapp-Pakets fehlgeschlagen.",
        "Error al empaquetar .mipoapp.", "Falha ao empacotar .mipoapp.",
        "Не удалось собрать пакет .mipoapp."
    }},
    {"PLATFORM_STORAGE", {
        "读写平台授权存储失败。", "讀寫平台授權儲存失敗。",
        "Failed to access platform authorization storage.",
        "プラットフォーム権限ストレージの読み書きに失敗しました。", "플랫폼 권한 저장소에 접근하지 못했습니다.",
        "Erreur d'accès au stockage de la plateforme.", "Fehler beim Zugriff auf den Plattformspeicher.",
        "Error al acceder al almacenamiento de la plataforma.", "Falha ao acessar o armazenamento da plataforma.",
        "Ошибка доступа к хранилищу платформы."
    }},
    {"PLATFORM_UNSUPPORTED", {
        "当前操作系统暂不支持此功能。", "目前作業系統暫不支援此功能。",
        "This feature is not supported on the current operating system.",
        "この機能は現在の OS ではサポートされていません。", "현재 운영체제에서는 이 기능을 지원하지 않습니다.",
        "Fonctionnalité non prise en charge sur ce système.", "Diese Funktion wird auf diesem Betriebssystem nicht unterstützt.",
        "Esta función no es compatible con este sistema operativo.", "Este recurso não é compatível com este sistema operacional.",
        "Эта функция не поддерживается в данной ОС."
    }},
    {"RELEASE_DOWNLOADS_UNAVAILABLE", {
        "暂时无法获取版本下载统计。", "暫時無法取得版本下載統計。",
        "Release download statistics are temporarily unavailable.",
        "リリースのダウンロード統計を取得できません。", "릴리스 다운로드 통계를 불러올 수 없습니다.",
        "Statistiques de téléchargement indisponibles.", "Download-Statistiken derzeit nicht verfügbar.",
        "Estadísticas de descarga no disponibles.", "Estatísticas de download indisponíveis.",
        "Статистика загрузок временно недоступна."
    }},
    {"REPORT_NOT_FOUND", {
        "未找到对应的反馈记录。", "找不到對應的回饋紀錄。",
        "Feedback report not found.",
        "該当するフィードバックが見つかりません。", "해당 피드백 보고서를 찾을 수 없습니다.",
        "Signalement introuvable.", "Feedback-Bericht nicht gefunden.",
        "No se encontró el informe de comentarios.", "Relatório de feedback não encontrado.",
        "Отчёт обратной связи не найден."
    }},
    {"REVOCATION_CHECK_FAILED", {
        "版本撤回列表校验失败。", "版本撤回清單校驗失敗。",
        "Failed to verify revoked versions registry.",
        "取り消しバージョン一覧の検証に失敗しました。", "철회된 버전 목록 확인에 실패했습니다.",
        "Échec de vérification de la liste de révocation.", "Prüfung der widerrufenen Versionen fehlgeschlagen.",
        "Error al verificar la lista de versiones revocadas.", "Falha ao verificar versões revogadas.",
        "Ошибка проверки списка отозванных версий."
    }},
    {"SDK_IPC_BIND_FAILED", {
        "本地应用通信通道启动失败。", "本機應用通訊通道啟動失敗。",
        "Failed to bind local SDK IPC endpoint.",
        "ローカル SDK 通信チャネルの起動に失敗しました。", "로컬 SDK IPC 채널 시작에 실패했습니다.",
        "Échec de démarrage du canal IPC local.", "Lokaler SDK-IPC-Kanal konnte nicht gestartet werden.",
        "No se pudo iniciar el canal IPC local.", "Falha ao iniciar o canal IPC local.",
        "Не удалось запустить локальный канал SDK IPC."
    }},
    {"SDK_IPC_THREAD", {
        "本地应用通信监听线程启动失败。", "本機應用通訊監聽執行緒啟動失敗。",
        "Failed to start local SDK IPC listener thread.",
        "ローカル SDK 監視スレッドの起動に失敗しました。", "로컬 SDK 수신 스레드 시작에 실패했습니다.",
        "Échec du thread d'écoute IPC local.", "SDK-IPC-Listener-Thread konnte nicht gestartet werden.",
        "Error al iniciar el hilo IPC local.", "Falha ao iniciar thread IPC local.",
        "Не удалось запустить поток прослушивания SDK IPC."
    }},
    {"SERVER_URL_INVALID", {
        "服务地址格式无效。", "服務位址格式無效。",
        "Invalid server URL.",
        "サーバー URL の形式が無効です。", "서버 URL 형식이 올바르지 않습니다.",
        "URL du serveur invalide.", "Ungültige Server-URL.",
        "URL del servidor no válida.", "URL do servidor inválida.",
        "Некорректный URL сервера."
    }},
    {"SKILL_INVALID", {
        "技能格式或附件路径无效。", "技能格式或附件路徑無效。",
        "Invalid skill name or attachment path.",
        "スキル名または添付パスが無効です。", "스킬 이름 또는 첨부 경로가 잘못되었습니다.",
        "Nom de compétence ou chemin invalide.", "Ungültiger Skill-Name oder Pfad.",
        "Nombre de habilidad o ruta no válida.", "Nome da habilidade ou caminho inválido.",
        "Некорректное имя навыка или путь."
    }},
    {"SKILL_NOT_FOUND", {
        "未找到该技能。", "找不到此技能。",
        "Skill not found.",
        "スキルが見つかりません。", "스킬을 찾을 수 없습니다.",
        "Compétence introuvable.", "Skill nicht gefunden.",
        "Habilidad no encontrada.", "Habilidade não encontrada.",
        "Навык не найден."
    }},
    {"SKILL_BINARY_FILE", {
        "技能附件必须是 UTF-8 文本文件。", "技能附件必須是 UTF-8 文字檔案。",
        "Skill files must be UTF-8 text.",
        "スキルファイルは UTF-8 テキストである必要があります。", "스킬 파일은 UTF-8 텍스트여야 합니다.",
        "Les fichiers de compétence doivent être en texte UTF-8.", "Skill-Dateien müssen UTF-8-Text sein.",
        "Los archivos de habilidad deben ser texto UTF-8.", "Arquivos de habilidade devem ser texto UTF-8.",
        "Файлы навыков должны быть в формате UTF-8."
    }},
    {"SKILL_FILE_TOO_LARGE", {
        "技能文件超出体积限制。", "技能檔案超出體積限制。",
        "Skill file exceeds size limit.",
        "スキルファイルがサイズ上限を超えています。", "스킬 파일이 크기 제한을 초과했습니다.",
        "Le fichier de compétence est trop volumineux.", "Skill-Datei ist zu groß.",
        "El archivo de habilidad es demasiado grande.", "O arquivo de habilidade é muito grande.",
        "Файл навыка слишком велик."
    }},
    {"SKILL_TOO_MANY_FILES", {
        "技能附件数量超出限制。", "技能附件數量超出限制。",
        "Too many files in skill package.",
        "スキルのファイル数が上限を超えています。", "스킬 파일 수가 제한을 초과했습니다.",
        "Trop de fichiers dans la compétence.", "Zu viele Dateien im Skill-Paket.",
        "Demasiados archivos en el paquete de habilidad.", "Muitos arquivos no pacote de habilidade.",
        "Слишком много файлов в пакете навыка."
    }},
    {"SKILL_PATH_INVALID", {
        "技能路径不安全或无效。", "技能路徑不安全或無效。",
        "Invalid skill file path.",
        "スキルパスが無効です。", "스킬 경로가 올바르지 않습니다.",
        "Chemin de compétence invalide.", "Ungültiger Skill-Pfad.",
        "Ruta de habilidad no válida.", "Caminho da habilidade inválido.",
        "Некорректный путь к навыку."
    }},
    {"SKILL_SEARCH_ERROR", {
        "技能目录搜索失败，请稍后重试。", "技能目錄搜尋失敗，請稍後重試。",
        "Skill catalog search failed. Please retry.",
        "スキル検索に失敗しました。", "스킬 검색에 실패했습니다.",
        "Échec de la recherche de compétences.", "Skill-Suche fehlgeschlagen.",
        "Error al buscar habilidades.", "Falha na busca de habilidades.",
        "Ошибка поиска навыков."
    }},
    {"SKILL_SEARCH_INVALID", {
        "技能搜索参数无效。", "技能搜尋參數無效。",
        "Invalid skill search query.",
        "スキル検索クエリが無効です。", "스킬 검색어가 잘못되었습니다.",
        "Requête de recherche de compétences invalide.", "Ungültige Skill-Suchanfrage.",
        "Consulta de búsqueda de habilidades no válida.", "Consulta de busca de habilidades inválida.",
        "Некорректный поисковый запрос навыков."
    }},
    {"SKILL_SEARCH_NETWORK", {
        "技能搜索网络连接失败。", "技能搜尋網路連線失敗。",
        "Network error while searching skills.",
        "スキル検索中にネットワークエラーが発生しました。", "스킬 검색 중 네트워크 오류가 발생했습니다.",
        "Erreur réseau lors de la recherche de compétences.", "Netzwerkfehler bei der Skill-Suche.",
        "Error de red al buscar habilidades.", "Erro de rede ao buscar habilidades.",
        "Сетевая ошибка при поиске навыков."
    }},
    {"SKILL_SEARCH_RATE_LIMITED", {
        "技能搜索请求过于频繁，请稍后重试。", "技能搜尋請求過於頻繁，請稍後重試。",
        "Skill search rate limit reached. Please retry shortly.",
        "スキル検索の回数制限に達しました。しばらくしてから再試行してください。", "스킬 검색 요청 한도에 도달했습니다. 잠시 후 다시 시도하세요.",
        "Limite de recherche atteinte. Réessayez bientôt.", "Suchlimit erreicht. Bitte kurz warten.",
        "Límite de búsquedas alcanzado. Inténtalo pronto.", "Limite de buscas atingido. Tente novamente em breve.",
        "Превышен лимит запросов поиска. Повторите позже."
    }},
    {"UPDATE_NETWORK_ERROR", {
        "检查或下载更新时网络异常，请检查网络后重试。", "檢查或下載更新時網路異常，請檢查網路後重試。",
        "Network error while checking or downloading updates.",
        "更新の確認またはダウンロード中にネットワークエラーが発生しました。", "업데이트 확인 또는 다운로드 중 네트워크 오류가 발생했습니다.",
        "Erreur réseau lors de la mise à jour.", "Netzwerkfehler beim Prüfen oder Laden des Updates.",
        "Error de red al comprobar o descargar actualizaciones.", "Erro de rede ao verificar ou baixar atualizações.",
        "Сетевая ошибка при проверке или загрузке обновления."
    }},
    {"UPDATE_DOWNLOAD_FAILED", {
        "更新包下载失败，支持断点续传，请点击重试。", "更新包下載失敗，支援斷點續傳，請點擊重試。",
        "Update download failed. Click retry to resume.",
        "更新のダウンロードに失敗しました。再試行してください。", "업데이트 다운로드에 실패했습니다. 다시 시도하세요.",
        "Échec du téléchargement de la mise à jour.", "Update-Download fehlgeschlagen.",
        "Error al descargar la actualización.", "Falha ao baixar a atualização.",
        "Ошибка загрузки обновления."
    }},
    {"UPDATE_DOWNLOAD_HTTP", {
        "更新服务器返回错误状态，请稍后重试。", "更新伺服器回傳錯誤狀態，請稍後重試。",
        "Update server returned an HTTP error. Please retry later.",
        "更新サーバーからエラーが返されました。", "업데이트 서버에서 오류가 반환되었습니다.",
        "Le serveur de mise à jour a renvoyé une erreur.", "Update-Server meldete einen HTTP-Fehler.",
        "El servidor de actualizaciones devolvió un error.", "O servidor de atualizações retornou um erro.",
        "Сервер обновлений вернул ошибку HTTP."
    }},
    {"UPDATE_DOWNLOAD_READ", {
        "读取更新包数据流中断，请重试继续下载。", "讀取更新包資料流中斷，請重試繼續下載。",
        "Update download stream was interrupted. Retry to resume.",
        "更新データの読み込みが中断されました。", "업데이트 다운로드가 중단되었습니다.",
        "Flux de téléchargement interrompu.", "Update-Download unterbrochen.",
        "Se interrumpió la descarga de la actualización.", "O download da atualização foi interrompido.",
        "Поток загрузки обновления прерван."
    }},
    {"UPDATE_HASH_MISMATCH", {
        "更新包 SHA-256 完整性校验失败，请重新下载。", "更新包 SHA-256 完整性校驗失敗，請重新下載。",
        "Update package SHA-256 integrity verification failed.",
        "更新パッケージの SHA-256 検証に失敗しました。", "업데이트 패키지의 SHA-256 무결성 검증에 실패했습니다.",
        "Échec de vérification SHA-256 de la mise à jour.", "SHA-256-Prüfung des Updates fehlgeschlagen.",
        "Error en la verificación SHA-256 de la actualización.", "Falha na verificação SHA-256 da atualização.",
        "Ошибка проверки SHA-256 пакета обновления."
    }},
    {"UPDATE_INCOMPLETE_DOWNLOAD", {
        "更新包尚未下载完整，请继续下载。", "更新包尚未下載完整，請繼續下載。",
        "Update download is incomplete. Please resume download.",
        "更新のダウンロードが完了していません。", "업데이트 다운로드가 완료되지 않았습니다.",
        "Téléchargement incomplet.", "Update-Download unvollständig.",
        "Descarga de actualización incompleta.", "Download da atualização incompleto.",
        "Загрузка обновления не завершена."
    }},
    {"UPDATE_NOT_READY", {
        "更新尚未就绪，请先点击「检查更新」。", "更新尚未就緒，請先點擊「檢查更新」。",
        "Update is not ready. Please check for updates first.",
        "更新の準備ができていません。先に更新を確認してください。", "업데이트가 준비되지 않았습니다. 먼저 업데이트를 확인하세요.",
        "Mise à jour non prête. Vérifiez d'abord les mises à jour.", "Update nicht bereit. Bitte zuerst nach Updates suchen.",
        "La actualización no está lista. Busca actualizaciones primero.", "Atualização não pronta. Verifique atualizações primeiro.",
        "Обновление не готово. Сначала проверьте обновления."
    }},
    {"UPDATE_NOT_STAGED", {
        "更新包尚未准备完成，无法重启更新。", "更新包尚未準備完成，無法重啟更新。",
        "Update package is not staged yet.",
        "更新パッケージの準備が完了していません。", "업데이트 패키지가 아직 준비되지 않았습니다.",
        "Le paquet de mise à jour n'est pas prêt.", "Update-Paket noch nicht bereitgestellt.",
        "El paquete de actualización aún no está preparado.", "O pacote de atualização ainda não está pronto.",
        "Пакет обновления ещё не подготовлен."
    }},
    {"UPDATE_BUNDLE_MISSING", {
        "更新包中未找到有效应用程序文件。", "更新包中未找到有效應用程式檔案。",
        "Valid application bundle not found in update package.",
        "更新パッケージに有効なアプリが見つかりません。", "업데이트 패키지에서 유효한 앱을 찾을 수 없습니다.",
        "Application introuvable dans le paquet de mise à jour.", "App-Paket im Update nicht gefunden.",
        "No se encontró la aplicación en el paquete de actualización.", "Aplicativo não encontrado no pacote de atualização.",
        "В пакете обновления не найдено приложение."
    }},
    {"UPDATE_CODESIGN_FAILED", {
        "新版本应用签名校验未通过。", "新版本應用簽章校驗未通過。",
        "Update package code signature verification failed.",
        "新バージョンの署名検証に失敗しました。", "새 버전 코드 서명 검증에 실패했습니다.",
        "Échec de vérification de la signature de mise à jour.", "Code-Signaturprüfung des Updates fehlgeschlagen.",
        "Falló la verificación de firma de la actualización.", "Falha na verificação de assinatura da atualização.",
        "Ошибка проверки цифровой подписи обновления."
    }},
    {"UPDATE_COPY_FAILED", {
        "复制新版本文件失败，请检查应用目录权限。", "複製新版本檔案失敗，請檢查應用目錄權限。",
        "Failed to copy updated application files.",
        "新バージョンファイルのコピーに失敗しました。", "업데이트 파일 복사에 실패했습니다.",
        "Échec de copie des fichiers mis à jour.", "Kopieren der Update-Dateien fehlgeschlagen.",
        "Error al copiar los archivos de actualización.", "Falha ao copiar os arquivos da atualização.",
        "Не удалось скопировать файлы обновления."
    }},
    {"UPDATE_DMG_MOUNT_FAILED", {
        "挂载 macOS DMG 更新镜像失败。", "掛載 macOS DMG 更新映像失敗。",
        "Failed to mount macOS DMG update image.",
        "macOS DMG 更新イメージのマウントに失敗しました。", "macOS DMG 업데이트 이미지를 마운트하지 못했습니다.",
        "Échec du montage de l'image DMG.", "DMG-Update-Image konnte nicht gemountet werden.",
        "Error al montar la imagen DMG.", "Falha ao montar imagem DMG.",
        "Не удалось смонтировать образ DMG."
    }},
    {"UPDATE_FORMAT_UNSUPPORTED", {
        "不支持的更新包格式。", "不支援的更新包格式。",
        "Unsupported update package format.",
        "サポートされていない更新パッケージ形式です。", "지원되지 않는 업데이트 패키지 형식입니다.",
        "Format de paquet de mise à jour non pris en charge.", "Nicht unterstütztes Update-Format.",
        "Formato de paquete de actualización no admitido.", "Formato de pacote de atualização não suportado.",
        "Неподдерживаемый формат пакета обновления."
    }},
    {"UPDATE_INVALID_EXECUTABLE", {
        "更新包中的可执行文件校验无效。", "更新包中的可執行檔校驗無效。",
        "Invalid executable inside update package.",
        "更新パッケージの実行ファイルが無効です。", "업데이트 패키지의 실행 파일이 유효하지 않습니다.",
        "Exécutable invalide dans la mise à jour.", "Ungültige ausführbare Datei im Update.",
        "Ejecutable no válido en el paquete de actualización.", "Executável inválido no pacote de atualização.",
        "Некорректный исполняемый файл в обновлении."
    }},
    {"UPDATE_IO_ERROR", {
        "更新文件读写失败，请检查磁盘空间与权限。", "更新檔案讀寫失敗，請檢查磁碟空間與權限。",
        "Update file I/O error. Check disk space and permissions.",
        "更新ファイルの読み書きに失敗しました。", "업데이트 파일 I/O 오류가 발생했습니다.",
        "Erreur d'E/S lors de la mise à jour.", "E/A-Fehler beim Update.",
        "Error de E/S en la actualización.", "Erro de E/S na atualização.",
        "Ошибка ввода-вывода при обновлении."
    }},
    {"UPDATE_MANAGED_BY_STORE", {
        "当前版本由应用商店托管，请通过商店更新。", "目前版本由應用商店託管，請透過商店更新。",
        "Updates for this build are managed by your app store.",
        "このバージョンはアプリストアから更新してください。", "이 버전은 앱 스토어에서 업데이트해야 합니다.",
        "Mises à jour gérées par le magasin d'applications.", "Updates werden vom App Store verwaltet.",
        "Las actualizaciones se gestionan desde la tienda.", "Atualizações gerenciadas pela loja de aplicativos.",
        "Обновления управляются магазином приложений."
    }},
    {"UPDATE_MANIFEST_INVALID", {
        "更新清单格式无效。", "更新清單格式無效。",
        "Update manifest format is invalid.",
        "更新マニフェストの形式が無効です。", "업데이트 매니페스트 형식이 잘못되었습니다.",
        "Format du manifeste de mise à jour invalide.", "Ungültiges Update-Manifest.",
        "Formato de manifiesto de actualización no válido.", "Formato de manifesto de atualização inválido.",
        "Неверный формат манифеста обновлений."
    }},
    {"UPDATE_MANIFEST_TOO_LARGE", {
        "更新清单体积超出限制。", "更新清單體積超出限制。",
        "Update manifest exceeds size limit.",
        "更新マニフェストがサイズ上限を超えています。", "업데이트 매니페스트가 크기 제한을 초과했습니다.",
        "Le manifeste de mise à jour est trop volumineux.", "Update-Manifest ist zu groß.",
        "El manifiesto de actualización es demasiado grande.", "Manifesto de atualização muito grande.",
        "Манифест обновлений превышает лимит размера."
    }},
    {"UPDATE_READ_FAILED", {
        "读取更新清单失败，请稍后重试。", "讀取更新清單失敗，請稍後重試。",
        "Failed to read update manifest.",
        "更新マニフェストの読み込みに失敗しました。", "업데이트 매니페스트를 읽지 못했습니다.",
        "Échec de lecture du manifeste de mise à jour.", "Update-Manifest konnte nicht gelesen werden.",
        "Error al leer el manifiesto de actualización.", "Falha ao ler o manifesto de atualização.",
        "Не удалось прочитать манифест обновлений."
    }},
    {"UPDATE_SCRIPT_WRITE_FAILED", {
        "生成更新安装脚本失败。", "產生更新安裝腳本失敗。",
        "Failed to generate update install script.",
        "更新インストールスクリプトの作成に失敗しました。", "업데이트 설치 스크립트 생성에 실패했습니다.",
        "Échec de génération du script de mise à jour.", "Update-Installationsskript konnte nicht erstellt werden.",
        "Error al generar el script de actualización.", "Falha ao gerar script de atualização.",
        "Не удалось создать скрипт установки обновления."
    }},
    {"UPDATE_STAGE_FAILED", {
        "准备更新解压目录失败。", "準備更新解壓目錄失敗。",
        "Failed to prepare update staging directory.",
        "更新用の一時ディレクトリ作成に失敗しました。", "업데이트 임시 디렉터리 준비에 실패했습니다.",
        "Échec de préparation du dossier de mise à jour.", "Update-Staging-Verzeichnis konnte nicht erstellt werden.",
        "Error al preparar el directorio de actualización.", "Falha ao preparar diretório de atualização.",
        "Не удалось подготовить каталог обновления."
    }},
    {"UPDATE_TOO_LARGE", {
        "更新包体积超出安全上限。", "更新包體積超出安全上限。",
        "Update package exceeds maximum allowed size.",
        "更新パッケージのサイズが上限を超えています。", "업데이트 패키지 크기가 안전 한도를 초과했습니다.",
        "Le paquet de mise à jour dépasse la taille autorisée.", "Update-Paket überschreitet die Maximalgröße.",
        "El paquete de actualización supera el límite seguro.", "O pacote de atualização excede o tamanho seguro.",
        "Пакет обновления превышает допустимый размер."
    }},
    {"UPDATE_UNZIP_FAILED", {
        "解压更新包失败。", "解壓更新包失敗。",
        "Failed to extract update archive.",
        "更新アーカイブの展開に失敗しました。", "업데이트 압축 해제에 실패했습니다.",
        "Échec de l'extraction de la mise à jour.", "Update-Archiv konnte nicht entpackt werden.",
        "Error al descomprimir el paquete de actualización.", "Falha ao extrair arquivo de atualização.",
        "Не удалось распаковать архив обновления."
    }},
    {"VAULT_ERROR", {
        "本地加密记忆库操作失败，请检查解锁状态后重试。", "本機加密記憶庫操作失敗，請檢查解鎖狀態後重試。",
        "Local encrypted vault operation failed. Check unlock state and retry.",
        "ローカル暗号化保管庫の操作に失敗しました。", "로컬 암호화 금고 작업에 실패했습니다.",
        "Échec de l'opération sur le coffre local.", "Lokaler Tresorvorgang fehlgeschlagen.",
        "Error en la operación de la bóveda local.", "Falha na operação do cofre local.",
        "Ошибка операции с локальным хранилищем."
    }},
    {"ORIGIN_OFFLINE", {
        "源端服务器当前离线，请稍后重试或检查源端连接状态。", "源端伺服器目前離線，請稍後重試或檢查源端連線狀態。",
        "Origin server is currently offline. Please retry shortly or check origin connectivity.",
        "オリジンサーバーが現在オフラインです。しばらくしてから再試行してください。", "원본 서버가 현재 오프라인입니다. 잠시 후 다시 시도하세요.",
        "Le serveur d'origine est hors ligne. Veuillez réessayer plus tard.", "Der Ursprungsserver ist derzeit offline. Bitte später erneut versuchen.",
        "El servidor de origen está sin conexión. Inténtalo de nuevo más tarde.", "O servidor de origem está offline. Tente novamente em breve.",
        "Исходный сервер сейчас не в сети. Повторите попытку позже."
    }},
    {"ORIGIN_DISCONNECTED", {
        "请求处理期间与源端服务器断开连接，请重试。", "請求處理期間與源端伺服器斷開連線，請重試。",
        "Origin server disconnected during the request. Please try again.",
        "リクエスト処理中にオリジンサーバーとの接続が切れました。", "요청 처리 중 원본 서버와 연결이 끊어졌습니다.",
        "Le serveur d'origine s'est déconnecté pendant la requête.", "Verbindung zum Ursprungsserver wurde unterbrochen.",
        "El servidor de origen se desconectó durante la solicitud.", "O servidor de origem desconectou durante a solicitação.",
        "Исходный сервер отключился во время обработки запроса."
    }},
    {"ORIGIN_CLOSED", {
        "源端服务器关闭了连接，请重试。", "源端伺服器關閉了連線，請重試。",
        "Origin server closed the connection. Please try again.",
        "オリジンサーバーが接続を閉じました。", "원본 서버가 연결을 닫았습니다.",
        "Le serveur d'origine a fermé la connexion.", "Der Ursprungsserver hat die Verbindung geschlossen.",
        "El servidor de origen cerró la conexión.", "O servidor de origem fechou a conexão.",
        "Исходный сервер закрыл соединение."
    }},
    {"ORIGIN_TIMEOUT", {
        "等待源端服务器响应超时，请稍后重试。", "等待源端伺服器回應逾時，請稍後重試。",
        "Timed out waiting for the origin server. Please try again.",
        "オリジンサーバーからの応答がタイムアウトしました。", "원본 서버 응답 시간이 초과되었습니다.",
        "Délai d'attente dépassé pour le serveur d'origine.", "Zeitüberschreitung beim Warten auf den Ursprungsserver.",
        "Tiempo de espera agotado al esperar al servidor de origen.", "Tempo esgotado aguardando o servidor de origem.",
        "Превышено время ожидания ответа исходного сервера."
    }},
    {"LOCAL_ORIGIN_UNREACHABLE", {
        "源端后端服务暂时不可达，请稍后重试。", "源端後端服務暫時無法連線，請稍後重試。",
        "Origin backend service is currently unreachable. Please try again later.",
        "オリジンバックエンドに接続できません。しばらくしてから再試行してください。", "원본 백엔드 서비스에 연결할 수 없습니다. 잠시 후 다시 시도하세요.",
        "Le service backend d'origine est injoignable.", "Ursprungs-Backend ist derzeit nicht erreichbar.",
        "El servicio backend de origen no está disponible.", "O serviço de origem está inacessível no momento.",
        "Исходная служба временно недоступна."
    }},
    {"BAD_TUNNEL_REPLY", {
        "网关转发响应异常，请稍后重试。", "閘道轉發回應異常，請稍後重試。",
        "Invalid gateway relay response. Please try again.",
        "ゲートウェイ中継で異常な応答が発生しました。", "게이트웨이 릴레이 응답이 올바르지 않습니다.",
        "Réponse de relais de passerelle invalide.", "Ungültige Gateway-Antwort.",
        "Respuesta de puerta de enlace no válida.", "Resposta inválida do gateway.",
        "Некорректный ответ шлюза."
    }},
    {"SERVER_UNAVAILABLE", {
        "账号服务暂时不可用，请稍后重试。", "帳號服務暫時無法使用，請稍後重試。",
        "The account service is temporarily unavailable. Please try again later.",
        "アカウントサービスは現在利用できません。しばらくしてから再試行してください。", "계정 서비스를 일시적으로 사용할 수 없습니다. 잠시 후 다시 시도하세요.",
        "Le service de compte est temporairement indisponible.", "Der Kontodienst ist vorübergehend nicht verfügbar.",
        "El servicio de cuentas no está disponible temporalmente.", "O serviço de contas está temporariamente indisponível.",
        "Служба аккаунтов временно недоступна."
    }},
    {"SERVICE_UNAVAILABLE", {
        "服务暂时不可用，请稍后重试。", "服務暫時無法使用，請稍後重試。",
        "Service temporarily unavailable. Please try again later.",
        "サービスは一時的に利用できません。", "서비스를 일시적으로 사용할 수 없습니다.",
        "Service temporairement indisponible.", "Dienst vorübergehend nicht verfügbar.",
        "Servicio temporalmente no disponible.", "Serviço temporariamente indisponível.",
        "Служба временно недоступна."
    }},
    {"BAD_GATEWAY", {
        "上游网关异常，请稍后重试。", "上游閘道異常，請稍後重試。",
        "Upstream gateway error. Please try again shortly.",
        "ゲートウェイエラーが発生しました。しばらくしてから再試行してください。", "상위 게이트웨이 오류가 발생했습니다.",
        "Erreur de passerelle en amont.", "Upstream-Gateway-Fehler.",
        "Error de puerta de enlace.", "Erro de gateway.",
        "Ошибка шлюза."
    }},
    {"GATEWAY_TIMEOUT", {
        "网络请求超时，请稍后重试。", "網路請求逾時，請稍後重試。",
        "Gateway timed out. Please try again.",
        "ゲートウェイがタイムアウトしました。", "게이트웨이 시간이 초과되었습니다.",
        "Délai d'attente de la passerelle dépassé.", "Gateway-Zeitüberschreitung.",
        "Tiempo de espera de la puerta de enlace agotado.", "Tempo limite do gateway excedido.",
        "Превышено время ожидания шлюза."
    }},
    {"BODY_TOO_LARGE", {
        "请求内容体积超出限制。", "請求內容體積超出限制。",
        "Request payload exceeds the maximum allowed size.",
        "リクエストのデータサイズが上限を超えています。", "요청 본문이 허용 크기를 초과했습니다.",
        "La taille de la requête dépasse la limite autorisée.", "Die Anfrage überschreitet die zulässige Größe.",
        "El tamaño de la solicitud supera el límite permitido.", "O conteúdo da solicitação excede o tamanho máximo.",
        "Размер запроса превышает допустимый предел."
    }},
    {"TOO_MANY_REQUESTS", {
        "请求过于频繁，请稍后再试。", "請求過於頻繁，請稍後再試。",
        "Too many requests. Please try again later.",
        "リクエストが多すぎます。しばらくしてから再試行してください。", "요청이 너무 많습니다. 잠시 후 다시 시도하세요.",
        "Trop de requêtes. Veuillez réessayer plus tard.", "Zu viele Anfragen. Bitte versuchen Sie es später erneut.",
        "Demasiadas solicitudes. Inténtalo más tarde.", "Muitas solicitações. Tente novamente mais tarde.",
        "Слишком много запросов. Повторите позже."
    }},
    {"OFFLINE_EDITION_REQUIRED", {
        "纯本地无服务器离线模式仅在独立的「MIPO 离线记忆版」中提供，标准版请使用官方服务器或自建服务器模式。",
        "純本機無伺服器離線模式僅在獨立的「MIPO 離線記憶版」中提供，標準版請使用官方伺服器或自建伺服器模式。",
        "Pure local serverless mode is only available in the standalone MIPO Offline Memory Edition. In Standard Edition, use Official Server or Custom Server mode.",
        "完全オフラインのサーバーレスモードは独立した「MIPO オフライン記憶版」専用です。標準版では公式サーバーまたはセルフホストサーバーをご利用ください。",
        "순수 로컬 무서버 오프라인 모드는 별도의 'MIPO 오프라인 메모리 에디션'에서만 제공됩니다. 표준판에서는 공식 또는 자체 구축 서버를 사용하세요.",
        "Le mode hors ligne pur sans serveur est réservé à l'édition autonome MIPO Mémoire Hors Ligne. Utilisez le serveur officiel ou auto-hébergé en édition Standard.",
        "Der rein lokale Modus ohne Server ist nur in der eigenständigen MIPO Offline-Memory-Edition verfügbar. Nutzen Sie in der Standard-Edition den offiziellen oder eigenen Server.",
        "El modo local puro sin servidor solo está disponible en la edición independiente MIPO Memoria Sin Conexión. En la edición Estándar usa el servidor oficial o propio.",
        "O modo local puro sem servidor está disponível apenas na edição independente MIPO Memória Offline. Na edição Padrão use o servidor oficial ou próprio.",
        "Полностью автономный режим без сервера доступен только в отдельной редакции MIPO Offline Memory. В стандартной редакции используйте официальный или собственный сервер."
    }},
    {"EDITION_UNSUPPORTED", {
        "当前版本不支持此功能（离线记忆版仅提供纯本地 AI 记忆能力，不包含应用市场、技能市场与自建服务器配置）。",
        "目前版本不支援此功能（離線記憶版僅提供純本機 AI 記憶能力，不包含應用市場、技能市場與自建伺服器設定）。",
        "This feature is not available in the current edition (the Offline Memory Edition provides pure local AI memory without App/Skill Markets or custom server settings).",
        "この機能は現在のエディションでは利用できません（オフライン記憶版はローカル AI 記憶専用で、マーケットや独自サーバー設定を含みません）。",
        "현재 에디션에서는 이 기능을 지원하지 않습니다(오프라인 메모리 에디션은 로컬 AI 메모리 전용이며 마켓과 자체 서버 설정을 포함하지 않습니다).",
        "Cette fonctionnalité n'est pas disponible dans cette édition (l'édition Mémoire Hors Ligne fournit uniquement la mémoire IA locale).",
        "Diese Funktion ist in dieser Edition nicht verfügbar (die Offline-Memory-Edition bietet ausschließlich lokalen KI-Speicher).",
        "Esta función no está disponible en esta edición (la edición Memoria Sin Conexión ofrece únicamente memoria de IA local).",
        "Este recurso não está disponível nesta edição (a edição Memória Offline oferece apenas memória de IA local).",
        "Эта функция недоступна в текущей редакции (Offline Memory Edition предоставляет только локальную ИИ-память)."
    }},
    {"APP_MARKET_ADDON_REQUIRED", {
        "自建服务器买断模式默认不包含应用市场；如需访问应用市场，请单独加购并由管理员在「后台管理 → 授权管理」开通。",
        "自建伺服器買斷模式預設不包含應用市場；如需存取應用市場，請單獨加購並由管理員在「後台管理 → 授權管理」開通。",
        "App Market is not included by default in custom-server buyout mode. Purchase the App Market add-on and ask an administrator to enable it under Admin → Licensing.",
        "セルフホスト買切りモードにはアプリ市場が標準で含まれません。別途アドオンをご購入のうえ、管理者の「ライセンス管理」で有効化してください。",
        "자체 서버 일회성 구매 모드에는 앱 마켓이 기본 포함되지 않습니다. 앱 마켓 애드온을 별도 구매하고 관리자 라이선스 페이지에서 활성화하세요.",
        "La boutique d'applications n'est pas incluse par défaut en mode auto-hébergé. Activez l'option payante via Administration → Licences.",
        "Der App-Marktplatz ist im Self-Hosted-Kaufmodus standardmäßig nicht enthalten. Aktivieren Sie das kostenpflichtige Add-on unter Verwaltung → Lizenzen.",
        "La tienda de aplicaciones no está incluida por defecto en el modo autoalojado. Adquiere el complemento y actívalo en Administración → Licencias.",
        "A Loja de Aplicativos não está incluída por padrão no modo servidor próprio. Adquira o complemento e ative-o em Administração → Licenças.",
        "Магазин приложений не включён по умолчанию в режиме собственного сервера. Приобретите дополнение и включите его в разделе Администратор → Лицензии."
    }},
    {"SKILL_MARKET_ADDON_REQUIRED", {
        "自建服务器买断模式默认不包含技能市场；如需访问技能市场，请单独加购并由管理员在「后台管理 → 授权管理」开通。",
        "自建伺服器買斷模式預設不包含技能市場；如需存取技能市場，請單獨加購並由管理員在「後台管理 → 授權管理」開通。",
        "Skill Market is not included by default in custom-server buyout mode. Purchase the Skill Market add-on and ask an administrator to enable it under Admin → Licensing.",
        "セルフホスト買切りモードにはスキル市場が標準で含まれません。別途アドオンをご購入のうえ、管理者の「ライセンス管理」で有効化してください。",
        "자체 서버 일회성 구매 모드에는 스킬 마켓이 기본 포함되지 않습니다. 스킬 마켓 애드온을 별도 구매하고 관리자 라이선스 페이지에서 활성화하세요.",
        "La boutique de compétences n'est pas incluse par défaut en mode auto-hébergé. Activez l'option payante via Administration → Licences.",
        "Der Skill-Marktplatz ist im Self-Hosted-Kaufmodus standardmäßig nicht enthalten. Aktivieren Sie das kostenpflichtige Add-on unter Verwaltung → Lizenzen.",
        "La tienda de habilidades no está incluida por defecto en el modo autoalojado. Adquiere el complemento y actívalo en Administración → Licencias.",
        "A Loja de Habilidades não está incluída por padrão no modo servidor próprio. Adquira o complemento e ative-o em Administração → Licenças.",
        "Магазин навыков не включён по умолчанию в режиме собственного сервера. Приобретите дополнение и включите его в разделе Администратор → Лицензии."
    }},
    {"MAJOR_UPGRADE_NOT_ENTITLED", {
        "当前一次性买断授权仅包含同大版本内的小版本更新（不支持跨大版本升级）；如需升级至新大版本，请联系管理员在后台「授权管理」中开启跨大版本更新权限。",
        "目前一次性買斷授權僅包含同大版本內的小版本更新（不支援跨大版本升級）；如需升級至新大版本，請聯絡管理員在後台「授權管理」中開啟跨大版本更新權限。",
        "Your one-time buyout license covers minor updates within the purchased major version only. Ask an administrator to enable cross-major upgrades in Admin → Licensing.",
        "買い切りライセンスは購入したメジャーバージョン内のマイナー更新のみ対象です。メジャーバージョンアップは管理者の「ライセンス管理」で有効化してください。",
        "일회성 구매 라이선스는 구매한 메이저 버전 내의 마이너 업데이트만 포함합니다. 메이저 버전 업그레이드는 관리자의 '라이선스 관리'에서 활성화하세요.",
        "Votre licence perpétuelle couvre uniquement les mises à jour mineures de la version majeure achetée. Activez la mise à niveau majeure via Administration → Licences.",
        "Ihre Einmalkauf-Lizenz deckt nur Minor-Updates innerhalb der erworbenen Hauptversion ab. Major-Upgrades können unter Verwaltung → Lizenzen freigeschaltet werden.",
        "Tu licencia de pago único solo cubre actualizaciones menores dentro de la versión mayor adquirida. Solicita habilitar actualizaciones mayores en Administración → Licencias.",
        "Sua licença de compra única cobre apenas atualizações menores na versão principal adquirida. Peça ao administrador para habilitar upgrades principais em Administração → Licenças.",
        "Разовая лицензия включает только минорные обновления в пределах купленной основной версии. Разрешите переход на новую основную версию в Администратор → Лицензии."
    }},
    {"CUSTOM_SERVER_FORBIDDEN", {
        "当前账号尚未开通自建服务器权限，请联系管理员在「后台管理 → 授权管理」开启。",
        "目前帳號尚未開通自建伺服器權限，請聯絡管理員在「後台管理 → 授權管理」開啟。",
        "Custom server access is not enabled for this account. Ask an administrator to grant it under Admin → Licensing.",
        "このアカウントではセルフホストサーバーが有効になっていません。管理者の「ライセンス管理」で許可を依頼してください。",
        "이 계정은 자체 서버 권한이 활성화되지 않았습니다. 관리자의 '라이선스 관리'에서 권한을 요청하세요.",
        "L'accès au serveur personnalisé n'est pas activé pour ce compte. Demandez l'autorisation dans Administration → Licences.",
        "Der Zugriff auf einen eigenen Server ist für dieses Konto nicht freigeschaltet. Bitten Sie den Administrator um Freigabe unter Verwaltung → Lizenzen.",
        "El acceso a servidor propio no está habilitado para esta cuenta. Solicita permiso en Administración → Licencias.",
        "O acesso ao servidor próprio não está habilitado para esta conta. Solicite ao administrador em Administração → Licenças.",
        "Доступ к собственному серверу для этого аккаунта не включён. Обратитесь к администратору (Администратор → Лицензии)."
    }},
    {"OFFLINE_GRACE_EXPIRED", {
        "30 天离线宽限期已到期，请联网重新登录当前服务器以恢复操作（本地数据已完整保留）。",
        "30 天離線寬限期已到期，請連網重新登入目前伺服器以恢復操作（本機資料已完整保留）。",
        "Your 30-day offline grace period has expired. Please reconnect and sign in again to continue (all local data is preserved).",
        "30 日間のオフライン猶予期間が終了しました。サーバーに再接続してログインしてください（ローカルデータは保持されています）。",
        "30일 오프라인 유예 기간이 만료되었습니다. 계속하려면 다시 로그인하세요(로컬 데이터는 안전하게 보관됩니다).",
        "Votre période de grâce hors ligne de 30 jours a expiré. Reconnectez-vous pour continuer (vos données locales sont conservées).",
        "Ihre 30-tägige Offline-Kulanzfrist ist abgelaufen. Melden Sie sich erneut an, um fortzufahren (lokale Daten bleiben erhalten).",
        "Tu período de gracia sin conexión de 30 días ha caducado. Vuelve a iniciar sesión para continuar (tus datos locales se conservan).",
        "Seu período de carência offline de 30 dias expirou. Faça login novamente para continuar (seus dados locais estão preservados).",
        "30-дневный автономный период истёк. Войдите снова для продолжения работы (локальные данные полностью сохранены)."
    }},
    {"OFFLINE_CLOCK_ROLLBACK", {
        "检测到系统时钟回拨，为确保离线授权校验有效，请校准系统时间后重新登录。",
        "偵測到系統時鐘回撥，為確保離線授權校驗有效，請校準系統時間後重新登入。",
        "System clock rollback detected. Please restore accurate system time and sign in again.",
        "システム時刻の巻き戻しが検出されました。正しい時刻に調整して再ログインしてください。",
        "시스템 시계 되돌림이 감지되었습니다. 시스템 시간을 맞춘 후 다시 로그인하세요.",
        "Un recul de l'horloge système a été détecté. Réglez l'heure système et reconnectez-vous.",
        "Zurücksetzen der Systemuhr erkannt. Bitte stellen Sie die Systemzeit korrekt ein und melden Sie sich erneut an.",
        "Se detectó un retroceso del reloj del sistema. Ajusta la hora correcta e inicia sesión de nuevo.",
        "Retrocesso do relógio do sistema detectado. Ajuste a hora correta e faça login novamente.",
        "Обнаружен перевод системных часов назад. Восстановите точное время и войдите снова."
    }},
    {"APP_ROLLBACK_DISABLED", {
        "该子应用当前默认关闭版本回滚策略；如需回滚，请联系管理员在后台应用策略中开启。",
        "此子應用目前預設關閉版本回滾策略；如需回滾，請聯絡管理員在後台應用策略中開啟。",
        "Version rollback is disabled by default for this sub-app. Ask an administrator to enable rollback policy in Admin Management.",
        "このサブアプリのロールバックは既定で無効です。必要に応じて管理コンソールのアプリポリシーで有効化してください。",
        "이 서브앱은 기본적으로 버전 롤백이 비활성화되어 있습니다. 필요시 관리자 콘솔의 앱 정책에서 활성화하세요.",
        "La restauration de version est désactivée par défaut pour cette sous-application. Activez-la dans la gestion des politiques.",
        "Version-Rollback ist für diese Sub-App standardmäßig deaktiviert. Aktivieren Sie es bei Bedarf in der App-Richtlinie.",
        "La reversión de versión está desactivada por defecto para esta subaplicación. Habilítala en la política de administración.",
        "A reversão de versão está desativada por padrão para este subaplicativo. Habilite na política de aplicativos no console admin.",
        "Откат версий для этого подприложения отключён по умолчанию. Включите его в политиках панели администратора."
    }}
};

const ExactEntry kExactMessages[] = {
    // Raw English installer / host messages -> all 10 languages
    {"App package contains an unsupported number of files", {
        "应用安装包包含的文件数量超出系统限制，请联系开发者精简资源包。", "應用安裝包包含的檔案數量超出系統限制，請聯絡開發者精簡資源包。",
        "App package contains an unsupported number of files.",
        "アプリパッケージに含まれるファイル数が上限を超えています。", "앱 패키지에 허용되지 않는 수의 파일이 포함되어 있습니다.",
        "Le paquet contient un nombre de fichiers non pris en charge.", "Das App-Paket enthält eine nicht unterstützte Anzahl von Dateien.",
        "El paquete contiene un número de archivos no admitido.", "O pacote contém um número de arquivos não suportado.",
        "Пакет приложения содержит слишком много файлов."
    }},
    {"The installed app is already current", {
        "当前已是最新版本，仅版本号升级时允许更新。", "目前已是最新版本，僅版本號升級時允許更新。",
        "This app is already up to date. Updates require a newer version number.",
        "すでに最新バージョンです。", "이미 최신 버전입니다.",
        "L'application est déjà à jour.", "Die App ist bereits aktuell.",
        "La aplicación ya está actualizada.", "O aplicativo já está atualizado.",
        "Приложение уже обновлено."
    }},
    {"当前已是最新版本，仅版本号升级时允许更新", {
        "当前已是最新版本，仅版本号升级时允许更新。", "目前已是最新版本，僅版本號升級時允許更新。",
        "This app is already up to date. Updates require a newer version number.",
        "すでに最新バージョンです。更新にはバージョン番号の更新が必要です。", "이미 최신 버전입니다. 버전 번호가 올라간 경우에만 업데이트할 수 있습니다.",
        "Cette application est déjà à jour. Une version supérieure est requise.", "Diese App ist bereits aktuell. Updates erfordern eine höhere Version.",
        "La aplicación ya está actualizada. Se requiere una versión superior.", "Este aplicativo já está atualizado. É necessária uma versão superior.",
        "Приложение уже обновлено. Требуется более новая версия."
    }},
    {"This app is already installed", {
        "该应用已经安装。", "此應用已經安裝。",
        "This app is already installed.",
        "このアプリは既にインストールされています。", "이 앱은 이미 설치되어 있습니다.",
        "Cette application est déjà installée.", "Diese App ist bereits installiert.",
        "Esta aplicación ya está instalada.", "Este aplicativo já está instalado.",
        "Это приложение уже установлено."
    }},
    {"This app is not in the current signed catalog", {
        "当前签名应用目录中未找到此应用。", "目前簽章應用目錄中找不到此應用。",
        "This app is not in the current signed catalog.",
        "現在の署名済みカタログにこのアプリはありません。", "현재 서명된 카탈로그에 이 앱이 없습니다.",
        "Cette application ne figure pas dans le catalogue signé actuel.", "Diese App ist nicht im aktuellen signierten Katalog enthalten.",
        "Esta aplicación no está en el catálogo firmado actual.", "Este aplicativo não está no catálogo assinado atual.",
        "Это приложение отсутствует в текущем подписанном каталоге."
    }},
    {"No native package is published for this device", {
        "当前设备平台暂无可用的安装包。", "目前裝置平台暫無可用的安裝包。",
        "No compatible package is published for this device.",
        "このデバイス向けのパッケージは公開されていません。", "이 기기 플랫폼에 게시된 패키지가 없습니다.",
        "Aucun paquet natif n'est publié pour cet appareil.", "Für dieses Gerät ist kein natives Paket veröffentlicht.",
        "No hay ningún paquete publicado para este dispositivo.", "Nenhum pacote publicado para este dispositivo.",
        "Для этого устройства не опубликован пакет."
    }},
    {"Download cancelled", {
        "下载已取消。", "下載已取消。",
        "Download cancelled.",
        "ダウンロードがキャンセルされました。", "다운로드가 취소되었습니다.",
        "Téléchargement annulé.", "Download abgebrochen.",
        "Descarga cancelada.", "Download cancelado.",
        "Загрузка отменена."
    }},
    {"Installation cancelled", {
        "安装已取消。", "安裝已取消。",
        "Installation cancelled.",
        "インストールがキャンセルされました。", "설치가 취소되었습니다.",
        "Installation annulée.", "Installation abgebrochen.",
        "Instalación cancelada.", "Instalação cancelada.",
        "Установка отменена."
    }},
    {"应用安装完成", {
        "应用安装完成", "應用安裝完成",
        "App installed successfully",
        "アプリのインストールが完了しました", "앱 설치 완료",
        "Application installée", "Anwendung installiert",
        "Aplicación instalada", "Aplicativo instalado",
        "Приложение установлено"
    }},
    {"此应用已是最新版本", {
        "此应用已是最新版本", "此應用已是最新版本",
        "This app is already up to date",
        "このアプリは最新バージョンです", "이 앱은 이미 최신 버전입니다",
        "Cette application est déjà à jour", "Diese App ist bereits aktuell",
        "Esta aplicación ya está actualizada", "Este aplicativo já está atualizado",
        "Приложение уже обновлено"
    }},
    {"个人资料已保存", {
        "个人资料已保存", "個人資料已儲存",
        "Profile saved",
        "プロフィールを保存しました", "프로필이 저장되었습니다",
        "Profil enregistré", "Profil gespeichert",
        "Perfil guardado", "Perfil salvo",
        "Профиль сохранён"
    }},
    {"已退出记忆服务", {
        "已退出记忆服务", "已登出記憶服務",
        "Signed out of MIPO Memory",
        "記憶サービスからサインアウトしました", "메모리 서비스에서 로그아웃했습니다",
        "Déconnecté du service mémoire", "Vom Memory-Dienst abgemeldet",
        "Sesión cerrada", "Sessão encerrada",
        "Вы вышли из службы памяти"
    }},
    {"记忆已保存", {
        "记忆已保存", "記憶已儲存",
        "Memory saved",
        "記憶を保存しました", "기억이 저장되었습니다",
        "Mémoire enregistrée", "Erinnerung gespeichert",
        "Memoria guardada", "Memória salva",
        "Воспоминание сохранено"
    }},
    {"已强化已有记忆", {
        "已强化已有记忆", "已強化既有記憶",
        "Existing memory reinforced",
        "既存の記憶を強化しました", "기존 기억을 강화했습니다",
        "Mémoire existante renforcée", "Bestehende Erinnerung verstärkt",
        "Memoria existente reforzada", "Memória existente reforçada",
        "Существующая запись усилена"
    }},
    {"已提交更正记忆", {
        "已提交更正记忆", "已提交更正記憶",
        "Memory correction submitted",
        "記憶の訂正を送信しました", "기억 수정이 제출되었습니다",
        "Correction de mémoire envoyée", "Erinnerungskorrektur übermittelt",
        "Corrección de memoria enviada", "Correção de memória enviada",
        "Исправление записи отправлено"
    }},
    {"记忆已更新，旧版本已保留", {
        "记忆已更新，旧版本已保留", "記憶已更新，舊版本已保留",
        "Memory updated; previous version preserved",
        "記憶を更新しました（旧バージョンを保持）", "기억이 업데이트되었으며 이전 버전이 보존되었습니다",
        "Mémoire mise à jour (version précédente conservée)", "Erinnerung aktualisiert (Vorversion erhalten)",
        "Memoria actualizada; se conservó la versión anterior", "Memória atualizada; versão anterior mantida",
        "Запись обновлена; прежняя версия сохранена"
    }},
    {"记忆更正已提交", {
        "记忆更正已提交", "記憶更正已提交",
        "Memory correction submitted",
        "記憶の訂正を送信しました", "기억 수정이 제출되었습니다",
        "Correction enregistrée", "Korrektur gespeichert",
        "Corrección guardada", "Correção enviada",
        "Исправление сохранено"
    }},
    {"记忆已删除，可在回收站中恢复", {
        "记忆已删除，可在回收站中恢复", "記憶已刪除，可在資源回收筒中復原",
        "Memory deleted. You can restore it from Trash.",
        "記憶を削除しました。ゴミ箱から復元できます。", "기억이 삭제되었습니다. 휴지통에서 복원할 수 있습니다.",
        "Mémoire supprimée. Restaurable depuis la corbeille.", "Erinnerung gelöscht. Im Papierkorb wiederherstellbar.",
        "Memoria eliminada. Puedes restaurarla desde la papelera.", "Memória excluída. Pode ser restaurada da lixeira.",
        "Запись удалена. Её можно восстановить из корзины."
    }},
    {"记忆已恢复", {
        "记忆已恢复", "記憶已復原",
        "Memory restored",
        "記憶を復元しました", "기억이 복원되었습니다",
        "Mémoire restaurée", "Erinnerung wiederhergestellt",
        "Memoria restaurada", "Memória restaurada",
        "Запись восстановлена"
    }},
    {"反馈已记录", {
        "反馈已记录", "回饋已紀錄",
        "Feedback recorded",
        "フィードバックを記録しました", "피드백이 기록되었습니다",
        "Retour enregistré", "Feedback gespeichert",
        "Comentario registrado", "Feedback registrado",
        "Отзыв записан"
    }},
    {"审查结果已处理", {
        "审查结果已处理", "審查結果已處理",
        "Review resolved",
        "レビューを処理しました", "검토가 처리되었습니다",
        "Révision traitée", "Prüfung abgeschlossen",
        "Revisión resuelta", "Revisão resolvida",
        "Проверка обработана"
    }},
    {"英文翻译已提交", {
        "英文翻译已提交", "英文翻譯已提交",
        "English translation submitted",
        "英語翻訳を送信しました", "영문 번역이 제출되었습니다",
        "Traduction anglaise envoyée", "Englische Übersetzung übermittelt",
        "Traducción al inglés enviada", "Tradução em inglês enviada",
        "Английский перевод отправлен"
    }},
    {"任务进度已记录", {
        "任务进度已记录", "任務進度已紀錄",
        "Task progress recorded",
        "タスクの進捗を記録しました", "작업 진행 상황이 기록되었습니다",
        "Progression de la tâche enregistrée", "Aufgabenfortschritt gespeichert",
        "Progreso de la tarea registrado", "Progresso da tarefa registrado",
        "Прогресс задачи записан"
    }},
    {"任务状态已刷新", {
        "任务状态已刷新", "任務狀態已重新整理",
        "Task status refreshed",
        "タスク状態を更新しました", "작업 상태가 새로고침되었습니다",
        "Statut de la tâche actualisé", "Aufgabenstatus aktualisiert",
        "Estado de la tarea actualizado", "Status da tarefa atualizado",
        "Статус задачи обновлён"
    }},
    {"任务已完成并生成回执", {
        "任务已完成并生成回执", "任務已完成並產生回執",
        "Task completed with receipt",
        "タスクが完了し、受領証が生成されました", "작업이 완료되어 영수증이 생성되었습니다",
        "Tâche terminée avec reçu", "Aufgabe mit Quittung abgeschlossen",
        "Tarea completada con recibo", "Tarefa concluída com recibo",
        "Задача завершена с подтверждением"
    }},
    {"技能已保存", {
        "技能已保存", "技能已儲存",
        "Skill saved",
        "スキルを保存しました", "스킬이 저장되었습니다",
        "Compétence enregistrée", "Skill gespeichert",
        "Habilidad guardada", "Habilidade salva",
        "Навык сохранён"
    }},
    {"技能已删除", {
        "技能已删除", "技能已刪除",
        "Skill deleted",
        "スキルを削除しました", "스킬이 삭제되었습니다",
        "Compétence supprimée", "Skill gelöscht",
        "Habilidad eliminada", "Habilidade excluída",
        "Навык удалён"
    }},
    {"系统技能已安装到我的技能库", {
        "系统技能已安装到我的技能库", "系統技能已安裝到我的技能庫",
        "Skill installed to your library",
        "スキルをライブラリにインストールしました", "스킬이 내 라이브러리에 설치되었습니다",
        "Compétence installée dans votre bibliothèque", "Skill in Ihrer Bibliothek installiert",
        "Habilidad instalada en tu biblioteca", "Habilidade instalada na sua biblioteca",
        "Навык установлен в вашу библиотеку"
    }},
    {"连接 token 已创建，仅在本次显示", {
        "连接 token 已创建，仅在本次显示", "連線 Token 已建立，僅於本次顯示",
        "Connection token created (shown once)",
        "接続トークンを作成しました（今回のみ表示）", "연결 토큰이 생성되었습니다(이번에만 표시됨)",
        "Jeton de connexion créé (affiché une seule fois)", "Verbindungs-Token erstellt (wird einmalig angezeigt)",
        "Token de conexión creado (se muestra solo una vez)", "Token de conexão criado (exibido apenas uma vez)",
        "Токен подключения создан (показывается один раз)"
    }},
    {"Agent 权限已更新", {
        "Agent 权限已更新", "Agent 權限已更新",
        "Agent permissions updated",
        "Agent 権限を更新しました", "Agent 권한이 업데이트되었습니다",
        "Autorisations de l'agent mises à jour", "Agent-Berechtigungen aktualisiert",
        "Permisos del agente actualizados", "Permissões do agente atualizadas",
        "Права агента обновлены"
    }},
    {"MCP 连接已撤销", {
        "MCP 连接已撤销", "MCP 連線已撤銷",
        "MCP connection revoked",
        "MCP 接続を取り消しました", "MCP 연결이 해제되었습니다",
        "Connexion MCP révoquée", "MCP-Verbindung widerrufen",
        "Conexión MCP revocada", "Conexão MCP revogada",
        "Подключение MCP отозвано"
    }},
    {"本地加密库已解锁", {
        "本地加密库已解锁", "本機加密庫已解鎖",
        "Local encrypted vault unlocked",
        "ローカル暗号化保管庫のロックを解除しました", "로컬 암호화 금고가 잠금 해제되었습니다",
        "Coffre-fort local déverrouillé", "Lokaler Tresor entsperrt",
        "Bóveda cifrada local desbloqueada", "Cofre criptografado local desbloqueado",
        "Локальное хранилище разблокировано"
    }},
    {"本地加密库已锁定，外部 MCP 将自动回退云端记忆", {
        "本地加密库已锁定，外部 MCP 将自动回退云端记忆", "本機加密庫已鎖定，外部 MCP 將自動回退雲端記憶",
        "Local vault locked; external MCP will fall back to cloud memory",
        "ローカル保管庫をロックしました。外部 MCP はクラウド記憶にフォールバックします", "로컬 금고가 잠겼습니다. 외부 MCP는 클라우드 메모리로 전환됩니다",
        "Coffre verrouillé ; MCP bascule sur la mémoire cloud", "Lokaler Tresor gesperrt; MCP nutzt Cloud-Memory",
        "Bóveda bloqueada; MCP usará la memoria en la nube", "Cofre bloqueado; MCP usará a memória na nuvem",
        "Хранилище заблокировано; MCP переключится на облачную память"
    }},
    {"Argon2id 恢复口令已保存", {
        "Argon2id 恢复口令已保存", "Argon2id 復原口令已儲存",
        "Argon2id recovery passphrase saved",
        "Argon2id リカバリーパスフレーズを保存しました", "Argon2id 복구 암호가 저장되었습니다",
        "Phrase de récupération Argon2id enregistrée", "Argon2id-Wiederherstellungs-Passphrase gespeichert",
        "Frase de recuperación Argon2id guardada", "Frase de recuperação Argon2id salva",
        "Кодовая фраза Argon2id сохранена"
    }},
    {"已开启开机自启", {
        "已开启开机自启", "已開啟開機自啟",
        "Launch at login enabled",
        "自動起動を有効にしました", "시작 시 자동 실행이 활성화되었습니다",
        "Lancement au démarrage activé", "Autostart aktiviert",
        "Inicio automático activado", "Inicialização automática ativada",
        "Автозапуск включён"
    }},
    {"已关闭开机自启", {
        "已关闭开机自启", "已關閉開機自啟",
        "Launch at login disabled",
        "自動起動を無効にしました", "시작 시 자동 실행이 비활성화되었습니다",
        "Lancement au démarrage désactivé", "Autostart deaktiviert",
        "Inicio automático desactivado", "Inicialização automática desativada",
        "Автозапуск отключён"
    }},
    {"已开启自动定时刷新", {
        "已开启自动定时刷新", "已開啟自動定時重新整理",
        "Automatic periodic refresh enabled",
        "自動定期更新を有効にしました", "자동 주기적 새로고침이 활성화되었습니다",
        "Actualisation automatique activée", "Automatische Aktualisierung aktiviert",
        "Actualización automática activada", "Atualização automática ativada",
        "Автообновление включено"
    }},
    {"已关闭自动定时刷新", {
        "已关闭自动定时刷新", "已關閉自動定時重新整理",
        "Automatic periodic refresh disabled",
        "自動定期更新を無効にしました", "자동 주기적 새로고침이 비활성화되었습니다",
        "Actualisation automatique désactivée", "Automatische Aktualisierung deaktiviert",
        "Actualización automática desactivada", "Atualização automática desativada",
        "Автообновление отключено"
    }},
    {"问题反馈已提交，感谢你的反馈", {
        "问题反馈已提交，感谢你的反馈", "問題回饋已提交，感謝您的回饋",
        "Feedback submitted. Thank you!",
        "フィードバックを送信しました。ありがとうございます。", "피드백이 제출되었습니다. 감사합니다!",
        "Retour envoyé. Merci !", "Feedback gesendet. Vielen Dank!",
        "Comentarios enviados. ¡Gracias!", "Feedback enviado. Obrigado!",
        "Отзыв отправлен. Спасибо!"
    }},
    {"补充回复已发送", {
        "补充回复已发送", "補充回覆已傳送",
        "Follow-up reply sent",
        "追加返信を送信しました", "추가 답변이 전송되었습니다",
        "Réponse envoyée", "Antwort gesendet",
        "Respuesta enviada", "Resposta enviada",
        "Ответ отправлен"
    }},
    {"更新下载已暂停，可随时断点续传", {
        "更新下载已暂停，可随时断点续传", "更新下載已暫停，可隨時斷點續傳",
        "Update download paused. You can resume anytime.",
        "更新のダウンロードを一時停止しました。いつでも再開できます。", "업데이트 다운로드가 일시중지되었습니다. 언제든 이어서 받을 수 있습니다.",
        "Téléchargement de la mise à jour en pause.", "Update-Download pausiert.",
        "Descarga de actualización en pausa.", "Download da atualização pausado.",
        "Загрузка обновления приостановлена."
    }},
    {"正在继续下载更新包（支持断点续传）…", {
        "正在继续下载更新包（支持断点续传）…", "正在繼續下載更新包（支援斷點續傳）…",
        "Resuming update download…",
        "更新パッケージのダウンロードを再開しています…", "업데이트 다운로드를 재개하는 중…",
        "Reprise du téléchargement de la mise à jour…", "Update-Download wird fortgesetzt…",
        "Reanudando la descarga de la actualización…", "Retomando o download da atualização…",
        "Возобновление загрузки обновления…"
    }},
    {"密码已重置，请使用新密码登录。", {
        "密码已重置，请使用新密码登录。", "密碼已重設，請使用新密碼登入。",
        "Password reset complete. Sign in with your new password.",
        "パスワードをリセットしました。新しいパスワードでログインしてください。", "비밀번호가 재설정되었습니다. 새 비밀번호로 로그인하세요.",
        "Mot de passe réinitialisé. Connectez-vous avec votre nouveau mot de passe.", "Passwort zurückgesetzt. Bitte mit neuem Passwort anmelden.",
        "Contraseña restablecida. Inicia sesión con tu nueva contraseña.", "Senha redefinida. Entre com a nova senha.",
        "Пароль сброшен. Войдите с новым паролем."
    }},
    {"Token 已撤销", {
        "Token 已撤销", "Token 已撤銷",
        "Token revoked",
        "トークンを取り消しました", "토큰이 해지되었습니다",
        "Jeton révoqué", "Token widerrufen",
        "Token revocado", "Token revogado",
        "Токен отозван"
    }},
    {"Token 已撤销，当前设备已重新建立记忆连接", {
        "Token 已撤销，当前设备已重新建立记忆连接", "Token 已撤銷，目前裝置已重新建立記憶連線",
        "Token revoked and this device's memory connection was refreshed",
        "トークンを取り消し、このデバイスの記憶接続を再確立しました", "토큰이 해지되었고 현재 장치의 메모리 연결이 다시 설정되었습니다",
        "Jeton révoqué et connexion mémoire rétablie", "Token widerrufen und Verbindung neu aufgebaut",
        "Token revocado y conexión de memoria restablecida", "Token revogado e conexão de memória restabelecida",
        "Токен отозван, подключение памяти восстановлено"
    }},
    {"记忆导入完成，正在刷新", {
        "记忆导入完成，正在刷新", "記憶匯入完成，正在重新整理",
        "Memory import complete. Refreshing…",
        "記憶のインポートが完了しました。更新中…", "기억 가져오기가 완료되었습니다. 새로고침 중…",
        "Importation terminée. Actualisation…", "Import abgeschlossen. Wird aktualisiert…",
        "Importación completada. Actualizando…", "Importação concluída. Atualizando…",
        "Импорт завершён. Обновление…"
    }},
    {"已取消启动默认，下次打开将进入 AI 记忆", {
        "已取消启动默认，下次打开将进入 AI 记忆", "已取消啟動預設，下次開啟將進入 AI 記憶",
        "Default launch app cleared. MIPO HUB will open to Memory next time.",
        "デフォルト起動アプリを解除しました。", "기본 시작 앱이 해제되었습니다.",
        "Application par défaut réinitialisée.", "Standard-Start-App zurückgesetzt.",
        "Aplicación de inicio predeterminada restablecida.", "Aplicativo padrão de inicialização limpo.",
        "Приложение по умолчанию сброшено."
    }},
    {"本机所有已配置 Agent 均已指向当前账号", {
        "本机所有已配置 Agent 均已指向当前账号", "本機所有已設定 Agent 均已指向目前帳號",
        "All configured local agents already point to the current account",
        "設定済みのローカル Agent はすべて現在のアカウントを指しています", "구성된 모든 로컬 에이전트가 이미 현재 계정을 가리킵니다",
        "Tous les agents locaux pointent déjà vers ce compte", "Alle lokalen Agents zeigen bereits auf dieses Konto",
        "Todos los agentes locales ya apuntan a esta cuenta", "Todos os agentes locais já apontam para esta conta",
        "Все локальные агенты уже привязаны к этому аккаунту"
    }},
    {"已开启本地强加密与双向同步（本地优先，未开启时回退云端）", {
        "已开启本地强加密与双向同步（本地优先，未开启时回退云端）", "已開啟本機強加密與雙向同步（本機優先，未開啟時回退雲端）",
        "Local strong encryption and two-way sync enabled",
        "ローカル強暗号化と双方向同期を有効にしました", "로컬 강력 암호화 및 양방향 동기화가 활성화되었습니다",
        "Chiffrement local fort et synchronisation bidirectionnelle activés", "Lokale Verschlüsselung und Zwei-Wege-Sync aktiviert",
        "Cifrado local y sincronización bidireccional activados", "Criptografia local e sincronização bidirecional ativadas",
        "Локальное шифрование и двусторонняя синхронизация включены"
    }},
    {"已暂停本地同步，当前使用云端记忆", {
        "已暂停本地同步，当前使用云端记忆", "已暫停本機同步，目前使用雲端記憶",
        "Local sync paused; using cloud memory",
        "ローカル同期を一時停止しました（クラウド記憶を使用中）", "로컬 동기화가 일시중지되었습니다(클라우드 메모리 사용 중)",
        "Synchronisation locale en pause ; mémoire cloud active", "Lokale Synchronisation pausiert; Cloud-Memory aktiv",
        "Sincronización local en pausa; usando memoria en la nube", "Sincronização local pausada; usando memória na nuvem",
        "Локальная синхронизация приостановлена; используется облако"
    }},
    {"已从本地加密备份恢复记忆库", {
        "已从本地加密备份恢复记忆库", "已從本機加密備份復原記憶庫",
        "Memory vault restored from encrypted local backup",
        "ローカル暗号化バックアップから記憶庫を復元しました", "로컬 암호화 백업에서 메모리 금고를 복원했습니다",
        "Coffre restauré depuis la sauvegarde locale chiffrée", "Tresor aus lokalem verschlüsseltem Backup wiederhergestellt",
        "Bóveda restaurada desde copia de seguridad cifrada", "Cofre restaurado do backup criptografado local",
        "Хранилище восстановлено из зашифрованной резервной копии"
    }},
    {"冲突已通过语义合并解决并同步", {
        "冲突已通过语义合并解决并同步", "衝突已透過語意合併解決並同步",
        "Conflict resolved via semantic merge and synced",
        "競合をセマンティックマージで解決し同期しました", "충돌이 시맨틱 병합으로 해결되어 동기화되었습니다",
        "Conflit résolu par fusion sémantique et synchronisé", "Konflikt semantisch zusammengeführt und synchronisiert",
        "Conflicto resuelto mediante fusión semántica y sincronizado", "Conflito resolvido por mesclagem semântica e sincronizado",
        "Конфликт устранён семантическим слиянием и синхронизирован"
    }},
    {"已远程撤销目标设备同步权限", {
        "已远程撤销目标设备同步权限", "已遠端撤銷目標裝置同步權限",
        "Remote device sync access revoked",
        "対象デバイスの同期権限をリモートで取り消しました", "대상 장치의 동기화 권한을 원격 해제했습니다",
        "Accès de synchronisation de l'appareil révoqué", "Synchronisierungszugriff des Geräts widerrufen",
        "Acceso de sincronización del dispositivo revocado", "Acesso de sincronização do dispositivo revogado",
        "Доступ устройства к синхронизации отозван"
    }},
    {"Sign in first", {
        "请先登录账号。", "請先登入帳號。",
        "Please sign in first.",
        "先にサインインしてください。", "먼저 로그인하세요.",
        "Veuillez d'abord vous connecter.", "Bitte melden Sie sich zuerst an.",
        "Inicia sesión primero.", "Faça login primeiro.",
        "Сначала войдите в аккаунт."
    }},
    {"Unknown host method", {
        "本地服务不支持此接口方法（请确认客户端与本地服务版本一致后重试）。", "本機服務不支援此介面方法（請確認用戶端與本機服務版本一致後重試）。",
        "Unknown host method. Please ensure the client and local host service are on the same version.",
        "ローカルホストがこのメソッドに対応していません。バージョンを確認してください。", "로컬 호스트가 이 메서드를 지원하지 않습니다.",
        "Méthode hôte inconnue.", "Unbekannte Host-Methode.",
        "Método de host desconocido.", "Método de host desconhecido.",
        "Неизвестный метод локальной службы."
    }},
    {"App manifest entry file is missing", {
        "应用安装包缺少清单声明的入口文件，请重试或等待商店更新安装包。", "應用安裝包缺少清單宣告的入口檔案，請重試或等待商店更新安裝包。",
        "App package is missing the entry file declared in its manifest.",
        "アプリパッケージにマニフェスト記載のエントリファイルがありません。", "앱 패키지에 매니페스트에 선언된 진입 파일이 없습니다.",
        "Le fichier d'entrée déclaré dans le manifeste de l'application est manquant.", "Die im App-Manifest angegebene Einstiegsdatei fehlt im Paket.",
        "Falta el archivo de entrada declarado en el manifiesto de la aplicación.", "O arquivo de entrada declarado no manifesto do aplicativo está ausente.",
        "В пакете приложения отсутствует входной файл, указанный в манифесте."
    }},
    {"App package download was interrupted", {
        "应用安装包下载中断，已保留断点进度，点击重试可继续下载。", "應用安裝包下載中斷，已保留斷點進度，點擊重試可繼續下載。",
        "App package download was interrupted. Partial progress was saved — click Retry to resume.",
        "ダウンロードが中断されました。途中経過は保存されており、再試行で再開できます。", "다운로드가 중단되었습니다. 진행 상황이 저장되어 다시 시도하면 이어받기됩니다.",
        "Téléchargement interrompu. Cliquez sur Réessayer pour reprendre.", "Download unterbrochen. Klicken Sie auf Erneut versuchen, um fortzusetzen.",
        "Descarga interrumpida. Haz clic en Reintentar para reanudar.", "Download interrompido. Clique em Tentar novamente para retomar.",
        "Загрузка прервана. Нажмите «Повторить», чтобы продолжить с места остановки."
    }},
    {"Unsupported memory tool", {
        "不支持的记忆服务工具。", "不支援的記憶服務工具。",
        "Unsupported memory tool.",
        "サポートされていない記憶ツールです。", "지원되지 않는 메모리 도구입니다.",
        "Outil mémoire non pris en charge.", "Nicht unterstütztes Memory-Tool.",
        "Herramienta de memoria no compatible.", "Ferramenta de memória não suportada.",
        "Неподдерживаемый инструмент памяти."
    }},
    {"Unsupported HTTP method", {
        "不支持的网络请求方法。", "不支援的網路請求方法。",
        "Unsupported HTTP method.",
        "サポートされていない HTTP メソッドです。", "지원되지 않는 HTTP 메서드입니다.",
        "Méthode HTTP non prise en charge.", "Nicht unterstützte HTTP-Methode.",
        "Método HTTP no compatible.", "Método HTTP não suportado.",
        "Неподдерживаемый HTTP-метод."
    }},
    {"Local origin computer is offline", {
        "源端服务器当前离线，请稍后重试或检查源端连接状态。", "源端伺服器目前離線，請稍後重試或檢查源端連線狀態。",
        "Origin server is currently offline. Please retry shortly or check origin connectivity.",
        "オリジンサーバーが現在オフラインです。しばらくしてから再試行してください。", "원본 서버가 현재 오프라인입니다. 잠시 후 다시 시도하세요.",
        "Le serveur d'origine est hors ligne. Veuillez réessayer plus tard.", "Der Ursprungsserver ist derzeit offline. Bitte später erneut versuchen.",
        "El servidor de origen está sin conexión. Inténtalo de nuevo más tarde.", "O servidor de origem está offline. Tente novamente em breve.",
        "Исходный сервер сейчас не в сети. Повторите попытку позже."
    }},
    {"Tunnel send failed", {
        "源端隧道发送失败，请稍后重试。", "源端隧道傳送失敗，請稍後重試。",
        "Origin tunnel send failed. Please try again shortly.",
        "オリジントンネルへの送信に失敗しました。", "원본 터널 전송에 실패했습니다.",
        "Échec de l'envoi via le tunnel d'origine.", "Übertragung über Ursprungstunnel fehlgeschlagen.",
        "Error al enviar por el túnel de origen.", "Falha no envio pelo túnel de origem.",
        "Ошибка отправки через туннель исходного сервера."
    }},
    {"Local origin disconnected during request", {
        "请求处理期间与源端服务器断开连接，请重试。", "請求處理期間與源端伺服器斷開連線，請重試。",
        "Origin server disconnected during the request. Please try again.",
        "リクエスト処理中にオリジンサーバーとの接続が切れました。", "요청 처리 중 원본 서버와 연결이 끊어졌습니다.",
        "Le serveur d'origine s'est déconnecté pendant la requête.", "Verbindung zum Ursprungsserver wurde unterbrochen.",
        "El servidor de origen se desconectó durante la solicitud.", "O servidor de origem desconectou durante a solicitação.",
        "Исходный сервер отключился во время обработки запроса."
    }},
    {"Origin closed connection", {
        "源端服务器关闭了连接，请重试。", "源端伺服器關閉了連線，請重試。",
        "Origin server closed the connection. Please try again.",
        "オリジンサーバーが接続を閉じました。", "원본 서버가 연결을 닫았습니다.",
        "Le serveur d'origine a fermé la connexion.", "Der Ursprungsserver hat die Verbindung geschlossen.",
        "El servidor de origen cerró la conexión.", "O servidor de origem fechou a conexão.",
        "Исходный сервер закрыл соединение."
    }},
    {"Timed out waiting for local origin", {
        "等待源端服务器响应超时，请稍后重试。", "等待源端伺服器回應逾時，請稍後重試。",
        "Timed out waiting for the origin server. Please try again.",
        "オリジンサーバーからの応答がタイムアウトしました。", "원본 서버 응답 시간이 초과되었습니다.",
        "Délai d'attente dépassé pour le serveur d'origine.", "Zeitüberschreitung beim Warten auf den Ursprungsserver.",
        "Tiempo de espera agotado al esperar al servidor de origen.", "Tempo esgotado aguardando o servidor de origem.",
        "Превышено время ожидания ответа исходного сервера."
    }},
    {"The account server is not running", {
        "账号服务暂时不可用，请稍后重试。", "帳號服務暫時無法使用，請稍後重試。",
        "The account service is temporarily unavailable. Please try again later.",
        "アカウントサービスは現在利用できません。", "계정 서비스를 일시적으로 사용할 수 없습니다.",
        "Le service de compte est temporairement indisponible.", "Der Kontodienst ist vorübergehend nicht verfügbar.",
        "El servicio de cuentas no está disponible temporalmente.", "O serviço de contas está temporariamente indisponível.",
        "Служба аккаунтов временно недоступна."
    }},
    {"Too many requests; try again later", {
        "请求过于频繁，请稍后再试。", "請求過於頻繁，請稍後再試。",
        "Too many requests. Please try again later.",
        "リクエストが多すぎます。しばらくしてから再試行してください。", "요청이 너무 많습니다. 잠시 후 다시 시도하세요.",
        "Trop de requêtes. Veuillez réessayer plus tard.", "Zu viele Anfragen. Bitte versuchen Sie es später erneut.",
        "Demasiadas solicitudes. Inténtalo más tarde.", "Muitas solicitações. Tente novamente mais tarde.",
        "Слишком много запросов. Повторите позже."
    }},
    {"Wrong username or password", {
        "邮箱或密码不正确，请检查后重试。", "電子郵件或密碼不正確，請檢查後重試。",
        "Incorrect email or password. Please check and try again.",
        "メールアドレスまたはパスワードが正しくありません。", "이메일 또는 비밀번호가 올바르지 않습니다.",
        "E-mail ou mot de passe incorrect.", "E-Mail oder Passwort ist falsch.",
        "Correo o contraseña incorrectos.", "E-mail ou senha incorretos.",
        "Неверная почта или пароль."
    }},
    {"页面重定向次数过多，已自动停止刷新", {
        "页面重定向次数过多，已自动停止刷新", "頁面重新導向次數過多，已自動停止重新整理",
        "Too many page redirects; reload stopped automatically",
        "リダイレクト回数が多すぎるため、読み込みを停止しました", "리디렉션이 너무 많아 새로고침을 자동으로 중지했습니다",
        "Trop de redirections ; actualisation arrêtée automatiquement", "Zu viele Weiterleitungen; Neuladen automatisch gestoppt",
        "Demasiadas redirecciones; recarga detenida automáticamente", "Muitos redirecionamentos; atualização interrompida automaticamente",
        "Слишком много перенаправлений; обновление остановлено"
    }}
};

QString translateDynamicPattern(Lang lang, const QString &raw)
{
    if (lang == Lang::ZhCN) return QString();

    // 1. 双向同步完成：拉取 N 条，上传 M 条
    static const QRegularExpression syncDoneRe(QStringLiteral("^双向同步完成：拉取\\s*(\\d+)\\s*条，上传\\s*(\\d+)\\s*条$"));
    if (const auto m = syncDoneRe.match(raw); m.hasMatch()) {
        const MultiText tpl{
            "双向同步完成：拉取 %1 条，上传 %2 条", "雙向同步完成：拉取 %1 筆，上傳 %2 筆",
            "Two-way sync complete: pulled %1, pushed %2",
            "双方向同期完了：%1 件取得、%2 件送信", "양방향 동기화 완료: %1건 가져옴, %2건 업로드",
            "Synchronisation terminée : %1 reçu(s), %2 envoyé(s)", "Sync abgeschlossen: %1 empfangen, %2 gesendet",
            "Sincronización completada: %1 descargados, %2 enviados", "Sincronização concluída: %1 baixados, %2 enviados",
            "Синхронизация завершена: получено %1, отправлено %2"
        };
        return tpl.pick(lang).arg(m.captured(1), m.captured(2));
    }

    // 2. 发现 MIPO HUB / MIPO AI 主应用新版本 vX.Y.Z...
    static const QRegularExpression mainUpdRe(QStringLiteral("^发现 MIPO (?:HUB|AI) 主应用新版本\\s*v([^，]+).*$"));
    if (const auto m = mainUpdRe.match(raw); m.hasMatch()) {
        const MultiText tpl{
            "发现 MIPO HUB 主应用新版本 v%1，点击顶部通知可一键更新", "發現 MIPO HUB 主應用新版本 v%1，點擊頂部通知可一鍵更新",
            "New MIPO HUB update v%1 available. Click notifications to update.",
            "MIPO HUB 新バージョン v%1 が利用可能です。", "MIPO HUB 새 버전 v%1 업데이트가 있습니다.",
            "Nouvelle version MIPO HUB v%1 disponible.", "Neue MIPO HUB Version v%1 verfügbar.",
            "Nueva versión MIPO HUB v%1 disponible.", "Nova versão MIPO HUB v%1 disponível.",
            "Доступна новая версия MIPO HUB v%1."
        };
        return tpl.pick(lang).arg(m.captured(1));
    }

    // 3. 发现 N 个子应用有新版本...
    static const QRegularExpression subUpdRe(QStringLiteral("^发现\\s*(\\d+)\\s*个子应用有新版本.*$"));
    if (const auto m = subUpdRe.match(raw); m.hasMatch()) {
        const MultiText tpl{
            "发现 %1 个子应用有新版本，点击顶部通知查看更新", "發現 %1 個子應用有新版本，點擊頂部通知檢視更新",
            "%1 app update(s) available. Check notifications to update.",
            "%1 個のアプリに新しいバージョンがあります。", "%1개 앱 업데이트가 있습니다.",
            "%1 mise(s) à jour d'application disponible(s).", "%1 App-Update(s) verfügbar.",
            "%1 actualización(es) de aplicaciones disponible(s).", "%1 atualização(ões) de aplicativo disponível(is).",
            "Доступно обновлений приложений: %1."
        };
        return tpl.pick(lang).arg(m.captured(1));
    }

    // 4. 任务已开始：<id>
    if (raw.startsWith(QStringLiteral("任务已开始："))) {
        const QString tail = raw.mid(6);
        const MultiText tpl{
            "任务已开始：%1", "任務已開始：%1", "Task started: %1",
            "タスクを開始しました：%1", "작업이 시작되었습니다: %1",
            "Tâche démarrée : %1", "Aufgabe gestartet: %1",
            "Tarea iniciada: %1", "Tarefa iniciada: %1",
            "Задача запущена: %1"
        };
        return tpl.pick(lang).arg(tail);
    }

    // 5. 本地主密钥已轮换至版本 vN
    static const QRegularExpression keyRotRe(QStringLiteral("^本地主密钥已轮换至版本\\s*v(\\d+)$"));
    if (const auto m = keyRotRe.match(raw); m.hasMatch()) {
        const MultiText tpl{
            "本地主密钥已轮换至版本 v%1", "本機主金鑰已輪換至版本 v%1",
            "Local master key rotated to v%1",
            "ローカルマスターキーを v%1 にローテーションしました", "로컬 마스터 키가 v%1(으)로 순환되었습니다",
            "Clé principale locale renouvelée en v%1", "Lokaler Hauptschlüssel auf v%1 rotiert",
            "Clave maestra local rotada a v%1", "Chave mestra local rotacionada para v%1",
            "Локальный главный ключ обновлён до v%1"
        };
        return tpl.pick(lang).arg(m.captured(1));
    }

    // 6. 已将「X」设为启动默认
    static const QRegularExpression defAppRe(QStringLiteral("^已将「(.+)」设为启动默认$"));
    if (const auto m = defAppRe.match(raw); m.hasMatch()) {
        const MultiText tpl{
            "已将「%1」设为启动默认", "已將「%1」設為啟動預設",
            "Set \"%1\" as the default startup app",
            "「%1」をデフォルト起動アプリに設定しました", "\"%1\"을(를) 기본 시작 앱으로 설정했습니다",
            "« %1 » défini comme application de démarrage", "\"%1\" als Standard-Start-App festgelegt",
            "\"%1\" establecido como aplicación de inicio", "\"%1\" definido como aplicativo padrão",
            "«%1» назначено приложением по умолчанию"
        };
        return tpl.pick(lang).arg(m.captured(1));
    }

    // 7. 加载失败：<detail>
    if (raw.startsWith(QStringLiteral("加载失败："))) {
        const QString tail = raw.mid(5);
        const MultiText tpl{
            "加载失败：%1", "載入失敗：%1", "Failed to load: %1",
            "読み込みに失敗しました：%1", "로드 실패: %1",
            "Échec du chargement : %1", "Laden fehlgeschlagen: %1",
            "Error al cargar: %1", "Falha ao carregar: %1",
            "Ошибка загрузки: %1"
        };
        return tpl.pick(lang).arg(tail);
    }

    // 8. 同步失败：<detail>
    if (raw.startsWith(QStringLiteral("同步失败："))) {
        const QString tail = raw.mid(5);
        const MultiText tpl{
            "同步失败：%1", "同步失敗：%1", "Sync failed: %1",
            "同期に失敗しました：%1", "동기화 실패: %1",
            "Échec de la synchronisation : %1", "Synchronisierung fehlgeschlagen: %1",
            "Error de sincronización: %1", "Falha na sincronização: %1",
            "Ошибка синхронизации: %1"
        };
        return tpl.pick(lang).arg(tail);
    }

    // 9. 任务未完成：<detail>
    if (raw.startsWith(QStringLiteral("任务未完成："))) {
        const QString tail = raw.mid(6);
        const MultiText tpl{
            "任务未完成：%1", "任務未完成：%1", "Task not finished: %1",
            "タスク未完了：%1", "작업 미완료: %1",
            "Tâche non terminée : %1", "Aufgabe nicht abgeschlossen: %1",
            "Tarea incompleta: %1", "Tarefa incompleta: %1",
            "Задача не завершена: %1"
        };
        return tpl.pick(lang).arg(tail);
    }

    // 10. 已批量导入 N 个本机 Agent...
    static const QRegularExpression batchAgentRe(QStringLiteral("^已批量导入\\s*(\\d+)\\s*个本机 Agent.*$"));
    if (const auto m = batchAgentRe.match(raw); m.hasMatch()) {
        const MultiText tpl{
            "已批量导入 %1 个本机 Agent 配置与规则文件", "已批次匯入 %1 個本機 Agent 設定與規則檔",
            "Imported %1 local agent configuration(s)",
            "%1 個のローカル Agent 設定をインポートしました", "%1개 로컬 에이전트 구성을 가져왔습니다",
            "%1 configuration(s) d'agent importée(s)", "%1 lokale Agent-Konfiguration(en) importiert",
            "%1 configuración(es) de agente importada(s)", "%1 configuração(ões) de agente importada(s)",
            "Импортировано конфигураций агентов: %1"
        };
        return tpl.pick(lang).arg(m.captured(1));
    }

    // 11. 记忆已导出：<path> / 技能已导出：<path> / 本地加密备份已保存：<path>
    if (raw.startsWith(QStringLiteral("记忆已导出："))) {
        const MultiText tpl{
            "记忆已导出：%1", "記憶已匯出：%1", "Memory exported: %1",
            "記憶をエクスポートしました：%1", "기억을 내보냈습니다: %1",
            "Mémoire exportée : %1", "Erinnerungen exportiert: %1",
            "Memoria exportada: %1", "Memória exportada: %1",
            "Память экспортирована: %1"
        };
        return tpl.pick(lang).arg(raw.mid(6));
    }
    if (raw.startsWith(QStringLiteral("技能已导出："))) {
        const MultiText tpl{
            "技能已导出：%1", "技能已匯出：%1", "Skill exported: %1",
            "スキルをエクスポートしました：%1", "스킬을 내보냈습니다: %1",
            "Compétence exportée : %1", "Skill exportiert: %1",
            "Habilidad exportada: %1", "Habilidade exportada: %1",
            "Навык экспортирован: %1"
        };
        return tpl.pick(lang).arg(raw.mid(6));
    }
    if (raw.startsWith(QStringLiteral("本地加密备份已保存："))) {
        const MultiText tpl{
            "本地加密备份已保存：%1", "本機加密備份已儲存：%1", "Encrypted local backup saved: %1",
            "ローカル暗号化バックアップを保存しました：%1", "로컬 암호화 백업이 저장되었습니다: %1",
            "Sauvegarde locale chiffrée enregistrée : %1", "Verschlüsseltes Backup gespeichert: %1",
            "Copia de seguridad cifrada guardada: %1", "Backup criptografado salvo: %1",
            "Зашифрованная резервная копия сохранена: %1"
        };
        return tpl.pick(lang).arg(raw.mid(10));
    }
    if (raw.startsWith(QStringLiteral("AI 记忆保存目录已更新："))) {
        const MultiText tpl{
            "AI 记忆保存目录已更新：%1", "AI 記憶儲存目錄已更新：%1", "Memory storage directory updated: %1",
            "記憶保存ディレクトリを更新しました：%1", "메모리 저장 디렉터리가 업데이트되었습니다: %1",
            "Répertoire de stockage mis à jour : %1", "Speicherverzeichnis aktualisiert: %1",
            "Directorio de memoria actualizado: %1", "Diretório de memória atualizado: %1",
            "Каталог хранения памяти обновлён: %1"
        };
        return tpl.pick(lang).arg(raw.mid(12));
    }

    return QString();
}

} // namespace

namespace LocaleMessages {

QString translateMessage(const QString &language, const QString &code, const QString &rawMessage)
{
    const Lang lang = parseLang(language);
    const QString trimmedCode = code.trimmed().toUpper();
    const QString trimmedMsg = rawMessage.trimmed();

    // 1. Exact raw message match (handles specific host/installer messages like file count overflow)
    if (!trimmedMsg.isEmpty()) {
        for (const ExactEntry &entry : kExactMessages) {
            if (trimmedMsg == QString::fromUtf8(entry.source)) {
                return entry.text.pick(lang);
            }
        }
        // 2. Dynamic parameterized patterns
        const QString patterned = translateDynamicPattern(lang, trimmedMsg);
        if (!patterned.isEmpty()) {
            return patterned;
        }
    }

    // 3. Error code dictionary lookup
    if (!trimmedCode.isEmpty()) {
        for (const CodeEntry &entry : kCodeTable) {
            if (trimmedCode == QString::fromUtf8(entry.code)) {
                return entry.text.pick(lang);
            }
        }
    }

    // 4. Fallback gracefully without dropping information
    if (!trimmedMsg.isEmpty()) return trimmedMsg;
    return trimmedCode;
}

QVariantMap settingsCatalogPatch(const QString &language)
{
    const Lang lang = parseLang(language);
    auto pick = [lang](const MultiText &t) { return t.pick(lang); };

    return {
        {"settings.subtitle", pick({
            "按分类管理外观显示、系统行为、本机应用、加密同步、软件更新与问题反馈",
            "按分類管理外觀顯示、系統行為、本機應用、加密同步、軟體更新與問題回饋",
            "Manage appearance, behavior, local apps, encrypted sync, software updates, and feedback",
            "外観、動作、ローカルアプリ、暗号化同期、ソフトウェア更新、フィードバックを分類管理",
            "외관, 동작, 로컬 앱, 암호화 동기화, 소프트웨어 업데이트 및 피드백을 분류별로 관리",
            "Gérez l'apparence, le comportement, les applications, la synchronisation, les mises à jour et les retours",
            "Darstellung, Verhalten, lokale Apps, verschlüsselte Synchronisierung, Updates und Feedback verwalten",
            "Administra apariencia, comportamiento, aplicaciones locales, sincronización cifrada, actualizaciones y comentarios",
            "Gerencie aparência, comportamento, aplicativos locais, sincronização criptografada, atualizações e feedback",
            "Управляйте внешним видом, поведением, приложениями, синхронизацией, обновлениями и отзывами"
        })},
        {"settings.serviceConnected", pick({
            "服务已连接", "服務已連線", "Connected", "接続済み", "연결됨",
            "Connecté", "Verbunden", "Conectado", "Conectado", "Подключено"
        })},
        {"settings.signedOut", pick({
            "未登录", "未登入", "Signed out", "未ログイン", "로그아웃됨",
            "Déconnecté", "Abgemeldet", "Sin sesión", "Desconectado", "Не выполнен вход"
        })},
        {"settings.nav.appearance", pick({
            "外观与显示", "外觀與顯示", "Appearance", "外観と表示", "외관 및 표시",
            "Apparence", "Darstellung", "Apariencia", "Aparência", "Внешний вид"
        })},
        {"settings.nav.appearanceDesc", pick({
            "主题、动效、图谱速度与语言", "主題、動效、圖譜速度與語言", "Theme, motion, graph speed & language",
            "テーマ、モーション、言語", "테마, 모션, 그래프 속도 및 언어",
            "Thème, animations et langue", "Design, Bewegung & Sprache",
            "Tema, movimiento e idioma", "Tema, movimento e idioma", "Тема, анимация и язык"
        })},
        {"settings.nav.general", pick({
            "通用与行为", "通用與行為", "General", "一般と動作", "일반 및 동작",
            "Général", "Allgemein", "General", "Geral", "Основные"
        })},
        {"settings.nav.generalDesc", pick({
            "开机自启、定时刷新与关闭动作", "開機自啟、定時重新整理與關閉動作", "Startup, auto-refresh & close action",
            "自動起動、定期更新、閉じる動作", "자동 실행, 새로고침 및 닫기 동작",
            "Démarrage, actualisation et fermeture", "Autostart, Aktualisierung & Schließen",
            "Inicio, actualización y cierre", "Inicialização, atualização e fechamento", "Автозапуск, обновление и закрытие"
        })},
        {"settings.nav.apps", pick({
            "应用与启动", "應用與啟動", "Apps & Launcher", "アプリと起動", "앱 및 시작",
            "Applications", "Apps & Start", "Aplicaciones", "Aplicativos", "Приложения"
        })},
        {"settings.nav.appsDesc", pick({
            "默认打开应用、菜单排序与目录", "預設開啟應用、選單排序與目錄", "Default app, menu order & install path",
            "デフォルトアプリ、順序と保存先", "기본 앱, 메뉴 순서 및 설치 경로",
            "App par défaut, ordre et dossier", "Standard-App, Menü & Ordner",
            "App predeterminada, orden y carpeta", "App padrão, ordem e diretório", "Приложение по умолчанию и меню"
        })},
        {"settings.nav.sync", pick({
            "存储与同步", "儲存與同步", "Vault & Sync", "保管庫と同期", "저장소 및 동기화",
            "Coffre & Sync", "Tresor & Sync", "Bóveda y Sync", "Cofre e Sync", "Хранилище и Sync"
        })},
        {"settings.nav.syncDesc", pick({
            "本地强加密库、双向同步与备份", "本機強加密庫、雙向同步與備份", "Local encryption, two-way sync & backup",
            "暗号化保管庫、双方向同期とバックアップ", "로컬 암호화, 양방향 동기화 및 백업",
            "Chiffrement local, sync et sauvegarde", "Verschlüsselung, Sync & Backup",
            "Cifrado local, sincronización y copias", "Criptografia local, sync e backup", "Шифрование, синхронизация и бэкап"
        })},
        {"settings.nav.updates", pick({
            "软件更新", "軟體更新", "Updates", "ソフトウェア更新", "소프트웨어 업데이트",
            "Mises à jour", "Updates", "Actualizaciones", "Atualizações", "Обновления"
        })},
        {"settings.nav.feedback", pick({
            "问题反馈", "問題回饋", "Feedback", "フィードバック", "피드백",
            "Retours", "Feedback", "Comentarios", "Feedback", "Обратная связь"
        })},
        {"settings.nav.feedbackDesc", pick({
            "提交问题建议与查看回复进度", "提交問題建議與檢視回覆進度", "Report issues & track replies",
            "問題の報告と返信の確認", "문제 제보 및 답변 확인",
            "Signaler un problème et suivre", "Probleme melden & Antworten prüfen",
            "Informar problemas y ver respuestas", "Relatar problemas e ver respostas", "Сообщить о проблеме и ответы"
        })},
        {"settings.nav.about", pick({
            "关于我们", "關於我們", "About", "このアプリについて", "정보",
            "À propos", "Über MIPO HUB", "Acerca de", "Sobre", "О программе"
        })},
        {"settings.nav.aboutDesc", pick({
            "版本信息、隐私政策、协议与开源致谢", "版本資訊、隱私權政策、條款與開源致謝", "Version, Privacy Policy, Terms & Licenses",
            "バージョン、プライバシーポリシー、規約とライセンス", "버전, 개인정보처리방침, 약관 및 오픈소스",
            "Version, confidentialité, conditions et licences", "Version, Datenschutz, Bedingungen & Lizenzen",
            "Versión, privacidad, términos y licencias", "Versão, privacidade, termos e licenças", "Версия, конфиденциальность и лицензии"
        })},
        {"settings.appearanceDesc", pick({
            "跟随系统外观，或手动选择深色 Obsidian / 浅色陶瓷主题",
            "跟隨系統外觀，或手動選擇深色 Obsidian / 淺色陶瓷主題",
            "Follow system appearance or choose Dark Obsidian / Light Ceramic theme",
            "システム外観に従うか、ダーク / ライトテーマを手動選択",
            "시스템 외관을 따르거나 다크/라이트 테마 선택",
            "Suivre le système ou choisir le thème sombre / clair",
            "Systemdesign folgen oder Dunkel-/Hell-Design wählen",
            "Seguir el sistema o elegir tema oscuro / claro",
            "Seguir o sistema ou escolher tema escuro / claro",
            "Следовать системе или выбрать тёмную / светлую тему"
        })},
        {"settings.reduceMotionDesc", pick({
            "关闭过渡动画与自动旋转效果", "關閉過渡動畫與自動旋轉效果", "Disable transition animations and auto-rotation",
            "トランジションと自動回転を無効化", "전환 애니메이션 및 자동 회전 끄기",
            "Désactiver les animations et la rotation", "Animationen und Auto-Rotation deaktivieren",
            "Desactivar animaciones y rotación automática", "Desativar animações e rotação automática", "Отключить анимации и вращение"
        })},
        {"settings.graphRotationSpeed", pick({
            "记忆图谱星球自转速度", "記憶圖譜星球自轉速度", "Memory Graph Rotation Speed",
            "記憶グラフの回転速度", "메모리 그래프 회전 속도",
            "Vitesse de rotation du graphe", "Rotationsgeschwindigkeit des Graphen",
            "Velocidad de rotación del grafo", "Velocidade de rotação do grafo", "Скорость вращения графа"
        })},
        {"settings.graphRotationDisabled", pick({
            "已开启减少动态效果，记忆图谱自动旋转已关闭。", "已開啟減少動態效果，記憶圖譜自動旋轉已關閉。",
            "Reduced motion is enabled; automatic rotation is turned off.",
            "視差効果を減らすが有効なため、自動回転はオフです。", "동작 줄이기가 켜져 있어 자동 회전이 꺼져 있습니다.",
            "Mouvements réduits activés ; rotation désactivée.", "Reduzierte Bewegung aktiv; Rotation deaktiviert.",
            "Movimiento reducido activado; rotación desactivada.", "Movimento reduzido ativo; rotação desativada.", "Уменьшение движения включено; вращение отключено."
        })},
        {"settings.graphRotationDesc", pick({
            "调节 3D 记忆星球的默认自转速度；点击图谱节点时会自动暂停，取消选中后恢复自转。",
            "調節 3D 記憶星球的預設自轉速度；點擊圖譜節點時會自動暫停，取消選中後恢復自轉。",
            "Adjust the default 3D graph spin speed; pauses automatically while inspecting a node.",
            "3D グラフの回転速度を調整します。ノード選択中は自動一時停止します。",
            "3D 그래프 회전 속도를 조절합니다. 노드를 선택하면 자동 일시정지됩니다.",
            "Ajustez la vitesse de rotation 3D ; se met en pause lors de la sélection d'un nœud.",
            "3D-Rotationsgeschwindigkeit anpassen; pausiert beim Auswählen eines Knotens.",
            "Ajusta la velocidad de rotación 3D; se pausa al seleccionar un nodo.",
            "Ajuste a velocidade de rotação 3D; pausa ao selecionar um nó.",
            "Настройте скорость вращения 3D-графа; пауза при выборе узла."
        })},
        {"settings.disabled", pick({
            "已停用", "已停用", "Disabled", "無効", "비활성화",
            "Désactivé", "Deaktiviert", "Desactivado", "Desativado", "Отключено"
        })},
        {"settings.closeAction", pick({
            "关闭按钮行为", "關閉按鈕行為", "Close Button Action", "閉じるボタンの動作", "닫기 버튼 동작",
            "Action du bouton Fermer", "Verhalten beim Schließen", "Acción del botón cerrar", "Ação do botão fechar", "Действие при закрытии"
        })},
        {"settings.closeActionHint", pick({
            "点击窗口关闭按钮时，直接退出或缩小到系统托盘运行", "點擊視窗關閉按鈕時，直接退出或縮小到系統匣執行",
            "Choose whether closing the window quits the app or minimizes to the system tray",
            "ウィンドウを閉じた時に終了するかトレイに格納するか選択します",
            "창 닫기 버튼 클릭 시 종료하거나 시스템 트레이로 최소화",
            "Quitter ou réduire dans la zone de notification à la fermeture",
            "Beim Schließen beenden oder in die Taskleiste minimieren",
            "Elegir si cerrar la ventana sale de la app o minimiza a la bandeja",
            "Escolher entre sair ou minimizar para a bandeja ao fechar",
            "Выйти или свернуть в системный трей при закрытии окна"
        })},
        {"settings.closeAsk", pick({
            "每次询问", "每次詢問", "Ask every time", "毎回確認", "매번 묻기",
            "Demander à chaque fois", "Jedes Mal fragen", "Preguntar siempre", "Perguntar sempre", "Спрашивать каждый раз"
        })},
        {"settings.closeTray", pick({
            "最小化到系统托盘", "最小化到系統匣", "Minimize to tray", "トレイに最小化", "시스템 트레이로 최소화",
            "Réduire dans le plateau", "In den Tray minimieren", "Minimizar a la bandeja", "Minimizar para a bandeja", "Свернуть в трей"
        })},
        {"settings.closeQuit", pick({
            "直接退出 MIPO", "直接退出 MIPO", "Quit MIPO", "MIPO を終了", "MIPO 종료",
            "Quitter MIPO", "MIPO beenden", "Salir de MIPO", "Sair do MIPO", "Выйти из MIPO"
        })},
        {"settings.webClipboardPermission", pick({
            "内置应用剪贴板权限", "內建應用剪貼簿權限", "Embedded App Clipboard Access",
            "内蔵アプリのクリップボード権限", "내장 앱 클립보드 권한",
            "Accès presse-papiers des apps intégrées", "Zwischenablage für integrierte Apps",
            "Permiso de portapapeles de apps integradas", "Permissão de área de transferência de apps",
            "Доступ встроенных приложений к буферу обмена"
        })},
        {"settings.webClipboardPermissionHint", pick({
            "控制 openIDE 等内置网页应用读取剪贴板时的策略；默认允许，不再反复弹窗询问",
            "控制 openIDE 等內建網頁應用讀取剪貼簿時的策略；預設允許，不再反覆彈窗詢問",
            "Controls clipboard read permission for embedded web apps like openIDE (allowed by default without repeated prompts)",
            "openIDE などの内蔵 Web アプリのクリップボード読み取り動作を設定します（既定では確認なしで許可）",
            "openIDE 등 내장 웹 앱의 클립보드 읽기 정책을 제어합니다(기본 허용, 반복 팝업 없음)",
            "Définit la lecture du presse-papiers pour les apps intégrées comme openIDE (autorisée par défaut)",
            "Steuert den Zwischenablagezugriff für integrierte Web-Apps wie openIDE (standardmäßig erlaubt)",
            "Controla la lectura del portapapeles en apps integradas como openIDE (permitida por defecto)",
            "Controla a leitura da área de transferência em apps como openIDE (permitida por padrão)",
            "Политика чтения буфера обмена для встроенных веб-приложений, таких как openIDE (по умолчанию разрешено)"
        })},
        {"settings.clipboardAllow", pick({
            "默认允许", "預設允許", "Allow by default", "既定で許可", "기본 허용",
            "Autoriser par défaut", "Standardmäßig erlauben", "Permitir por defecto", "Permitir por padrão", "Разрешить по умолчанию"
        })},
        {"settings.clipboardAsk", pick({
            "每次询问", "每次詢問", "Ask every time", "毎回確認", "매번 묻기",
            "Demander à chaque fois", "Jedes Mal fragen", "Preguntar siempre", "Perguntar sempre", "Спрашивать каждый раз"
        })},
        {"settings.clipboardDeny", pick({
            "禁止读取", "禁止讀取", "Block reading", "読み取りを禁止", "읽기 차단",
            "Bloquer la lecture", "Lesen blockieren", "Bloquear lectura", "Bloquear leitura", "Запретить чтение"
        })},
        {"settings.softwareUpdate", pick({
            "软件版本与内部更新", "軟體版本與內部更新", "Software Version & Updates", "バージョンと更新", "소프트웨어 버전 및 업데이트",
            "Version et mises à jour", "Version & Updates", "Versión y actualizaciones", "Versão e atualizações", "Версия и обновления"
        })},
        {"settings.softwareUpdateDesc", pick({
            "检测到新版本自动后台下载，退出软件或无操作 10 分钟后自动重启更新（最小化状态更新后保持最小化）",
            "偵測到新版本自動背景下載，退出軟體或無操作 10 分鐘後自動重啟更新（最小化狀態更新後保持最小化）",
            "Auto-downloads new versions in background and restarts on exit or 10 min idle (preserves minimized state)",
            "新バージョンを自動ダウンロードし、終了または 10 分無操作で自動再起動更新（最小化状態を維持）",
            "새 버전을 자동 다운로드하고 종료 또는 10분 미사용 시 자동 재시작 업데이트(최소화 상태 유지)",
            "Télécharge automatiquement les mises à jour et redémarre à la fermeture ou après 10 min d'inactivité",
            "Lädt Updates automatisch im Hintergrund und startet beim Beenden oder nach 10 Min. Leerlauf neu",
            "Descarga actualizaciones automáticamente y reinicia al salir o tras 10 min de inactividad",
            "Baixa atualizações automaticamente e reinicia ao sair ou após 10 min de inatividade",
            "Автоматически загружает обновления и перезапускается при выходе или через 10 мин простоя"
        })},
        {"settings.checkUpdate", pick({
            "检查更新", "檢查更新", "Check for Updates", "更新を確認", "업데이트 확인",
            "Vérifier les mises à jour", "Nach Updates suchen", "Buscar actualizaciones", "Verificar atualizações", "Проверить обновления"
        })},
        {"settings.clickCheckUpdate", pick({
            "点击右侧「检查更新」获取最新官方版本。", "點擊右側「檢查更新」取得最新官方版本。",
            "Click \"Check for Updates\" to check for the latest release.",
            "右の「更新を確認」をクリックして最新バージョンを確認します。",
            "오른쪽 「업데이트 확인」을 눌러 최신 버전을 확인하세요.",
            "Cliquez sur « Vérifier les mises à jour » pour rechercher la dernière version.",
            "Klicken Sie auf „Nach Updates suchen“, um nach neuen Versionen zu suchen.",
            "Haz clic en «Buscar actualizaciones» para comprobar la última versión.",
            "Clique em \"Verificar atualizações\" para buscar a versão mais recente.",
            "Нажмите «Проверить обновления», чтобы найти последнюю версию."
        })},
        {"settings.pauseDownload", pick({
            "暂停下载", "暫停下載", "Pause", "一時停止", "일시중지",
            "Mettre en pause", "Pausieren", "Pausar", "Pausar", "Пауза"
        })},
        {"settings.resumeDownloadPct", pick({
            "继续下载 (%1%)", "繼續下載 (%1%)", "Resume (%1%)", "再開 (%1%)", "이어받기 (%1%)",
            "Reprendre (%1%)", "Fortsetzen (%1%)", "Reanudar (%1%)", "Retomar (%1%)", "Продолжить (%1%)"
        })},
        {"settings.updateReady", pick({
            "已下载完成，待重启", "已下載完成，待重啟", "Ready to restart", "再起動待ち", "재시작 준비 완료",
            "Prêt à redémarrer", "Neustart bereit", "Listo para reiniciar", "Pronto para reiniciar", "Готово к перезапуску"
        })},
        {"settings.updateChecking", pick({
            "检查中…", "檢查中…", "Checking…", "確認中…", "확인 중…",
            "Vérification…", "Prüfe…", "Comprobando…", "Verificando…", "Проверка…"
        })},
        {"settings.updatePausedPct", pick({
            "已暂停 %1%", "已暫停 %1%", "Paused %1%", "一時停止 %1%", "일시중지 %1%",
            "En pause %1%", "Pausiert %1%", "En pausa %1%", "Pausado %1%", "Пауза %1%"
        })},
        {"settings.updateDownloadingPct", pick({
            "下载中 %1%", "下載中 %1%", "Downloading %1%", "ダウンロード中 %1%", "다운로드 중 %1%",
            "Téléchargement %1%", "Lädt %1%", "Descargando %1%", "Baixando %1%", "Загрузка %1%"
        })},
        {"settings.updateVerifying", pick({
            "正在校验完整性…", "正在校驗完整性…", "Verifying integrity…", "整合性を検証中…", "무결성 검증 중…",
            "Vérification de l'intégrité…", "Integrität wird geprüft…", "Verificando integridad…", "Verificando integridade…", "Проверка целостности…"
        })},
        {"settings.updateRestarting", pick({
            "正在重启更新…", "正在重啟更新…", "Restarting to update…", "再起動して更新中…", "업데이트 재시작 중…",
            "Redémarrage…", "Neustart für Update…", "Reiniciando…", "Reiniciando…", "Перезапуск для обновления…"
        })},
        {"settings.updateFoundVersion", pick({
            "发现新版本 v%1", "發現新版本 v%1", "Update v%1 available", "新バージョン v%1", "새 버전 v%1",
            "Version v%1 disponible", "Version v%1 verfügbar", "Nueva versión v%1", "Nova versão v%1", "Доступна v%1"
        })},
        {"settings.updateUpToDate", pick({
            "已是最新版本", "已是最新版本", "Up to date", "最新バージョン", "최신 버전",
            "À jour", "Aktuell", "Actualizado", "Atualizado", "Актуальная версия"
        })},
        {"settings.updateFailed", pick({
            "检查或更新失败", "檢查或更新失敗", "Update failed", "更新に失敗しました", "업데이트 실패",
            "Échec de la mise à jour", "Update fehlgeschlagen", "Error de actualización", "Falha na atualização", "Ошибка обновления"
        })},
        {"settings.updateIdle", pick({
            "内部更新就绪", "內部更新就緒", "Updater ready", "更新準備完了", "업데이트 준비됨",
            "Prêt", "Bereit", "Listo", "Pronto", "Готово"
        })},
        {"settings.updateNowVersion", pick({
            "立即更新至 v%1", "立即更新至 v%1", "Update to v%1", "v%1 に更新", "v%1(으)로 업데이트",
            "Mettre à jour vers v%1", "Auf v%1 aktualisieren", "Actualizar a v%1", "Atualizar para v%1", "Обновить до v%1"
        })},
        {"settings.packageLabel", pick({
            "安装包：", "安裝包：", "Package: ", "パッケージ：", "패키지: ",
            "Paquet : ", "Paket: ", "Paquete: ", "Pacote: ", "Пакет: "
        })},
        {"settings.shaVerified", pick({
            "已通过 SHA-256 完整性校验", "已通過 SHA-256 完整性校驗", "SHA-256 verified", "SHA-256 検証済み", "SHA-256 검증 완료",
            "SHA-256 vérifié", "SHA-256 verifiziert", "SHA-256 verificado", "SHA-256 verificado", "SHA-256 проверен"
        })},
        {"settings.shaSupported", pick({
            "支持 SHA-256 校验", "支援 SHA-256 校驗", "SHA-256 integrity checked", "SHA-256 検証対応", "SHA-256 검증 지원",
            "Contrôle SHA-256", "SHA-256-Prüfung", "Verificación SHA-256", "Verificação SHA-256", "Проверка SHA-256"
        })},
        {"entry.createLocalTitle", pick({
            "创建纯本地离线身份", "建立純本地離線身分", "Create Local Offline Identity", "ローカルオフラインIDを作成", "로컬 오프라인 ID 생성",
            "Créer une identité locale hors ligne", "Lokale Offline-Identität erstellen", "Crear identidad local sin conexión", "Criar identidade local offline", "Создать локальный офлайн-профиль"
        })},
        {"entry.createLocalHint", pick({
            "离线买断版支持纯本地加密记忆空间与自建服务器，无需后台配置即可永久离线使用。", "離線買斷版支援純本地加密記憶空間與自建伺服器，無需後台設定即可永久離線使用。", "Offline Buyout Edition supports pure local encrypted memory and custom self-hosted servers with no backend setup required.", "オフライン買い切り版は純ローカル暗号化メモリとカスタムサーバーに対応し、バックエンド設定なしで永久にオフライン利用できます。", "오프라인 영구 소장판은 순수 로컬 암호화 메모리와 자체 호스팅 서버를 백엔드 설정 없이 영구적으로 지원합니다.",
            "L'édition hors ligne à achat unique prend en charge le stockage local chiffré et un serveur personnalisé sans configuration backend.", "Die Offline-Kaufversion unterstützt rein lokale verschlüsselte Speicher sowie eigene Server dauerhaft ohne Backend-Konfiguration.", "La edición sin conexión de compra única admite espacio local cifrado y servidor propio de forma permanente sin configuración de backend.", "A edição offline vitalícia oferece espaço local criptografado e servidor próprio sem necessidade de configuração no servidor.", "Офлайн-версия с разовой покупкой поддерживает локальное зашифрованное хранилище и собственный сервер без настройки бэкенда."
        })},
        {"entry.unlockLocalTitle", pick({
            "解锁本地工作空间", "解鎖本地工作空間", "Unlock Local Workspace", "ローカルワークスペースのロック解除", "로컬 워크스페이스 잠금 해제",
            "Déverrouiller l'espace local", "Lokalen Arbeitsbereich entsperren", "Desbloquear espacio local", "Desbloquear espaço local", "Разблокировать локальную среду"
        })},
        {"entry.unlockLocalHint", pick({
            "本地加密库已锁定，请输入本地密码或独立解锁口令以恢复工作空间。", "本地加密庫已鎖定，請輸入本地密碼或獨立解鎖口令以恢復工作空間。", "Your encrypted local vault is locked. Enter your local password or independent unlock passcode.", "ローカル暗号化ボールトがロックされています。ローカルパスワードまたは独立解除パスコードを入力してください。", "로컬 암호화 금고가 잠겨 있습니다. 로컬 비밀번호 또는 독립 잠금 해제 암호를 입력하세요.",
            "Votre coffre local chiffré est verrouillé. Saisissez votre mot de passe ou code de déverrouillage local.", "Ihr verschlüsselter lokaler Tresor ist gesperrt. Geben Sie Ihr lokales Passwort oder Ihren Entsperrcode ein.", "Tu bóveda local cifrada está bloqueada. Ingresa tu contraseña o código de desbloqueo local.", "Seu cofre local criptografado está bloqueado. Digite sua senha ou código de desbloqueio local.", "Локальное зашифрованное хранилище заблокировано. Введите локальный пароль или код разблокировки."
        })},
        {"entry.localDisplayName", pick({
            "本地工作空间名称 / 昵称", "本地工作空間名稱 / 暱稱", "Local workspace name / nickname", "ローカルワークスペース名 / ニックネーム", "로컬 워크스페이스 이름 / 별명",
            "Nom de l'espace local / pseudo", "Lokaler Arbeitsbereich / Name", "Nombre del espacio local / apodo", "Nome do espaço local / apelido", "Имя локальной среды / никнейм"
        })},
        {"entry.localIdOptional", pick({
            "本地标识 / 邮箱（可选）", "本地識別 / 信箱（可選）", "Local ID / email (optional)", "ローカルID / メール（任意）", "로컬 ID / 이메일 (선택)",
            "Identifiant local / e-mail (optionnel)", "Lokale ID / E-Mail (optional)", "ID local / correo (opcional)", "ID local / e-mail (opcional)", "Локальный ID / email (опционально)"
        })},
        {"entry.localPasswordPlaceholder", pick({
            "设置本地解锁密码（至少 6 位，Argon2id 加密）", "設定本地解鎖密碼（至少 6 位，Argon2id 加密）", "Set local unlock password (min 6 chars, Argon2id)", "ローカルパスワード設定（6文字以上・Argon2id）", "로컬 비밀번호 설정 (6자 이상, Argon2id)",
            "Définir un mot de passe local (min. 6 car., Argon2id)", "Lokales Passwort festlegen (mind. 6 Zeichen, Argon2id)", "Establecer contraseña local (mín. 6 car., Argon2id)", "Definir senha local (mín. 6 car., Argon2id)", "Задайте локальный пароль (мин. 6 симв., Argon2id)"
        })},
        {"entry.unlockPasswordPlaceholder", pick({
            "输入本地密码或独立解锁口令", "輸入本地密碼或獨立解鎖口令", "Enter local password or unlock passcode", "ローカルパスワードまたは解除パスコードを入力", "로컬 비밀번호 또는 잠금 해제 암호 입력",
            "Saisissez le mot de passe ou code local", "Lokales Passwort oder Entsperrcode eingeben", "Ingresa la contraseña o código local", "Digite a senha ou código local", "Введите локальный пароль или код"
        })},
        {"entry.submitCreateLocal", pick({
            "创建纯本地身份并进入（免费）", "建立純本地身分並進入（免費）", "Create Local Identity & Enter (Free)", "ローカルIDを作成して開始（無料）", "로컬 ID 생성 및 시작 (무료)",
            "Créer l'identité locale et entrer (gratuit)", "Lokale Identität erstellen & starten (kostenlos)", "Crear identidad local y entrar (gratis)", "Criar identidade local e entrar (grátis)", "Создать локальный профиль и войти (бесплатно)"
        })},
        {"entry.submitUnlockLocal", pick({
            "解锁本地工作空间", "解鎖本地工作空間", "Unlock Local Workspace", "ロック解除", "잠금 해제",
            "Déverrouiller", "Entsperren", "Desbloquear", "Desbloquear", "Разблокировать"
        })},
        {"entry.offlineLocalFree", pick({
            "离线纯本地使用（永久免费，无需注册）", "離線純本地使用（永久免費，無需註冊）", "Use Offline Locally (Free Forever, No Sign-Up)", "オフラインでローカル利用（永久無料・登録不要）", "오프라인 순수 로컬 사용 (영구 무료, 가입 불필요)",
            "Utiliser hors ligne en local (gratuit, sans compte)", "Lokal offline nutzen (dauerhaft kostenlos, ohne Konto)", "Usar localmente sin conexión (gratis, sin registro)", "Usar offline localmente (grátis, sem cadastro)", "Использовать локально офлайн (бесплатно, без регистрации)"
        })},
        {"offline.banner.localOnly", pick({
            "纯本地模式（永久免费）· 官方服务器已保留但不传输任何数据", "純本地模式（永久免費）· 官方伺服器已保留但不傳輸任何資料", "Pure Local Mode (Free Forever) · Official server preserved with zero data transmission", "純ローカルモード（永久無料）· 公式サーバー保持・データ送信ゼロ", "순수 로컬 모드 (영구 무료) · 공식 서버 유지, 데이터 전송 없음",
            "Mode local pur (gratuit) · Serveur officiel conservé sans aucune transmission", "Reiner Lokalmodus (dauerhaft kostenlos) · Offizieller Server gespeichert, 0 Datenübertragung", "Modo local puro (gratis) · Servidor oficial conservado sin transmisión de datos", "Modo local puro (grátis) · Servidor oficial preservado sem transmissão de dados", "Чисто локальный режим (бесплатно) · Официальный сервер сохранён, передача данных отключена"
        })},
        {"offline.banner.manualOffline", pick({
            "主动离线模式 · 本地工作空间正常运行，已暂停全部远端通信", "主動離線模式 · 本地工作空間正常執行，已暫停全部遠端通訊", "Manual offline mode · Local workspace active; all remote traffic paused", "手動オフラインモード · ローカルワークスペース稼働中（リモート通信停止）", "수동 오프라인 모드 · 로컬 워크스페이스 정상 작동 중, 원격 통신 일시 중지됨",
            "Mode hors ligne manuel · Espace local actif, communications distantes en pause", "Manueller Offlinemodus · Lokaler Arbeitsbereich aktiv, Remote-Verkehr pausiert", "Modo sin conexión manual · Espacio local activo, tráfico remoto en pausa", "Modo offline manual · Espaço local ativo, tráfego remoto pausado", "Ручной офлайн-режим · Локальная среда работает, удалённый трафик приостановлен"
        })},
        {"offline.banner.internetOffline", pick({
            "互联网已断开 · 本地工作空间正常运行，联网后后台自动同步", "網際網路已斷開 · 本地工作空間正常執行，聯網後背景自動同步", "Internet disconnected · Local workspace active; will sync automatically once online", "インターネット切断 · ローカルワークスペース稼働中（接続回復後に自動同期）", "인터넷 연결 끊김 · 로컬 워크스페이스 정상 작동 중, 재연결 시 자동 동기화",
            "Internet déconnecté · Espace local actif, synchronisation auto au retour en ligne", "Internet getrennt · Lokaler Arbeitsbereich aktiv, automatische Synchronisierung bei Verbindung", "Sin conexión a internet · Espacio local activo, sincronizará al reconectar", "Sem conexão com a internet · Espaço local ativo, sincronizará ao reconectar", "Нет подключения к интернету · Локальная среда работает, автосинхронизация при восстановлении"
        })},
        {"offline.banner.serverUnreachable", pick({
            "服务器暂不可达 · 本地工作空间正常运行，服务恢复后自动同步", "伺服器暫不可達 · 本地工作空間正常執行，服務恢復後自動同步", "Server unreachable · Local workspace active; will sync automatically upon recovery", "サーバーに接続できません · ローカルワークスペース稼働中（復旧後に自動同期）", "서버에 연결할 수 없음 · 로컬 워크스페이스 정상 작동 중, 복구 시 자동 동기화",
            "Serveur inaccessible · Espace local actif, synchronisation auto au rétablissement", "Server nicht erreichbar · Lokaler Arbeitsbereich aktiv, automatischer Sync bei Wiederherstellung", "Servidor inaccesible · Espacio local activo, sincronizará al recuperarse", "Servidor indisponível · Espaço local ativo, sincronizará ao recuperar", "Сервер недоступен · Локальная среда работает, автосинхронизация после восстановления"
        })},
        {"offline.banner.sessionExpired", pick({
            "远程在线会话已失效 · 本地工作空间不受影响，可按需重新在线认证", "遠端線上工作階段已失效 · 本地工作空間不受影響，可按需重新線上認證", "Remote session expired · Local workspace unaffected; re-authenticate online whenever ready", "リモートセッション失効 · ローカルワークスペースには影響なし（必要時に再認証可能）", "원격 세션 만료 · 로컬 워크스페이스 정상 작동 중, 필요 시 온라인 재인증 가능",
            "Session distante expirée · Espace local intact, réauthentification en ligne possible", "Remote-Sitzung abgelaufen · Lokaler Arbeitsbereich unberührt, erneute Anmeldung möglich", "Sesión remota caducada · Espacio local intacto, reautentica en línea cuando quieras", "Sessão remota expirada · Espaço local intacto, reautentique online quando quiser", "Удалённая сессия истекла · Локальная среда работает, можно войти повторно при необходимости"
        })},
        {"offline.banner.syncPaused", pick({
            "云同步已暂停 · 本地写入已安全暂存待同步队列", "雲同步已暫停 · 本地寫入已安全暫存待同步佇列", "Cloud sync paused · Local writes safely queued in outbox", "クラウド同期一時停止 · ローカル書き込みは送信キューに安全に保存中", "클라우드 동기화 일시 중지됨 · 로컬 쓰기가 대기열에 안전하게 저장됨",
            "Synchronisation cloud en pause · Écritures locales mises en file d'attente", "Cloud-Synchronisierung pausiert · Lokale Schreibvorgänge sicher in der Warteschlange", "Sincronización en la nube pausada · Escrituras locales guardadas en cola", "Sincronização na nuvem pausada · Gravações locais salvas na fila", "Облачная синхронизация на паузе · Локальные записи сохранены в очереди"
        })},
        {"offline.banner.resumeOnline", pick({
            "恢复联网", "恢復聯網", "Go Online", "オンライン復帰", "온라인 복귀",
            "Se reconnecter", "Online gehen", "Volver en línea", "Voltar online", "Выйти в сеть"
        })},
        {"offline.banner.resumeSync", pick({
            "恢复同步", "恢復同步", "Resume Sync", "同期を再開", "동기화 재개",
            "Reprendre la synchro", "Sync fortsetzen", "Reanudar sincronización", "Retomar sincronização", "Возобновить синхр."
        })},
        {"offline.banner.reauthOnline", pick({
            "重新在线认证", "重新線上認證", "Re-authenticate", "オンライン再認証", "온라인 재인증",
            "Réauthentifier", "Neu anmelden", "Reautenticar", "Reautenticar", "Войти снова"
        })},
        {"offline.banner.settings", pick({
            "连接设置", "連線設定", "Connection", "接続設定", "연결 설정",
            "Connexion", "Verbindung", "Conexión", "Conexão", "Подключение"
        })},
        {"offline.state.online", pick({
            "在线已连接", "線上已連線", "Online", "オンライン接続中", "온라인 연결됨",
            "En ligne", "Online", "En línea", "Online", "В сети"
        })},
        {"offline.state.internetOffline", pick({
            "互联网已断开（本地运行中）", "網際網路已斷開（本地執行中）", "Internet Offline (Local Active)", "インターネット切断（ローカル稼働中）", "인터넷 끊김 (로컬 실행 중)",
            "Hors ligne (local actif)", "Internet getrennt (Lokal aktiv)", "Sin internet (Local activo)", "Sem internet (Local ativo)", "Нет интернета (локально)"
        })},
        {"offline.state.serverUnreachable", pick({
            "服务器暂不可达（本地运行中）", "伺服器暫不可達（本地執行中）", "Server Unreachable (Local Active)", "サーバー未接続（ローカル稼働中）", "서버 연결 불가 (로컬 실행 중)",
            "Serveur inaccessible (local actif)", "Server nicht erreichbar (Lokal aktiv)", "Servidor inaccesible (Local activo)", "Servidor indisponível (Local ativo)", "Сервер недоступен (локально)"
        })},
        {"offline.state.sessionExpired", pick({
            "远程会话已失效（本地可用）", "遠端工作階段已失效（本地可用）", "Remote Session Expired (Local OK)", "リモートセッション失効（ローカル利用可）", "원격 세션 만료 (로컬 사용 가능)",
            "Session expirée (local actif)", "Sitzung abgelaufen (Lokal nutzbar)", "Sesión caducada (Local activo)", "Sessão expirada (Local ativo)", "Сессия истекла (локально работает)"
        })},
        {"offline.state.manualOffline", pick({
            "主动离线模式", "主動離線模式", "Manual Offline", "手動オフライン", "수동 오프라인",
            "Hors ligne manuel", "Manuell offline", "Sin conexión manual", "Offline manual", "Ручной офлайн"
        })},
        {"offline.state.localOnly", pick({
            "纯本地模式（永久免费）", "純本地模式（永久免費）", "Pure Local (Free)", "純ローカル（無料）", "순수 로컬 (무료)",
            "Local pur (gratuit)", "Rein lokal (kostenlos)", "Local puro (gratis)", "Local puro (grátis)", "Локальный режим (бесплатно)"
        })},
        {"offline.state.syncPaused", pick({
            "云同步已暂停", "雲同步已暫停", "Sync Paused", "同期一時停止", "동기화 일시 중지",
            "Synchro en pause", "Sync pausiert", "Sincronización pausada", "Sincronização pausada", "Синхронизация на паузе"
        })},
        {"offline.state.signedOut", pick({
            "未登录", "未登入", "Signed Out", "未サインイン", "로그아웃됨",
            "Déconnecté", "Abgemeldet", "Sin sesión", "Desconectado", "Не выполнен вход"
        })},
        {"settings.serverOfflineTitle", pick({
            "服务器连接与离线运行模式", "伺服器連線與離線執行模式", "Server Connection & Offline Modes", "サーバー接続とオフライン動作モード", "서버 연결 및 오프라인 실행 모드",
            "Connexion serveur et modes hors ligne", "Serververbindung & Offline-Modi", "Conexión al servidor y modos sin conexión", "Conexão do servidor e modos offline", "Подключение к серверу и офлайн-режимы"
        })},
        {"settings.serverOfflineDesc", pick({
            "官方服务器永久内置保留，停用后完全停止 MIPO 管理的官方数据传输；纯本地模式永久免费。", "官方伺服器永久內建保留，停用後完全停止 MIPO 管理的官方資料傳輸；純本地模式永久免費。", "The official server is permanently built-in and preserved; disabling it halts all MIPO-managed official transmission. Pure local mode is always free.", "公式サーバーは永久内蔵・保持され、無効化すると MIPO 管理下の公式データ送信が完全に停止します。純ローカルモードは永久無料です。", "공식 서버는 영구 내장·보존되며 비활성화 시 MIPO가 관리하는 모든 공식 데이터 전송이 중단됩니다. 순수 로컬 모드는 영구 무료입니다.",
            "Le serveur officiel reste intégré en permanence ; sa désactivation arrête toute transmission officielle gérée par MIPO. Le mode local pur est toujours gratuit.", "Der offizielle Server bleibt fest integriert; beim Deaktivieren stoppt jegliche von MIPO verwaltete Übertragung. Der Lokalmodus ist immer kostenlos.", "El servidor oficial queda integrado de forma permanente; al desactivarlo cesa toda transmisión gestionada por MIPO. El modo local puro es siempre gratuito.", "O servidor oficial permanece integrado; ao desativá-lo cessa toda transmissão gerenciada pelo MIPO. O modo local puro é sempre gratuito.", "Официальный сервер встроен навсегда; при отключении полностью останавливается управляемая MIPO передача данных. Чисто локальный режим бесплатен всегда."
        })},
        {"settings.officialPreservedTitle", pick({
            "官方服务器（永久内置保留，不可删除）", "官方伺服器（永久內建保留，不可刪除）", "Official Server (Permanently Preserved)", "公式サーバー（永久内蔵・削除不可）", "공식 서버 (영구 내장·삭제 불가)",
            "Serveur officiel (conservé en permanence)", "Offizieller Server (dauerhaft integriert)", "Servidor oficial (conservado permanentemente)", "Servidor oficial (preservado permanentemente)", "Официальный сервер (встроен навсегда)"
        })},
        {"settings.scopeLabel", pick({
            "当前隔离作用域：", "目前隔離作用域：", "Active Scope: ", "現在の分離スコープ：", "현재 격리 범위: ",
            "Portée active : ", "Aktiver Bereich: ", "Ámbito activo: ", "Escopo ativo: ", "Текущая область изоляции: "
        })},
        {"settings.officialTransmitting", pick({
            "正在传输数据", "正在傳輸資料", "Transmitting", "通信中", "데이터 전송 중",
            "Transmission active", "Übertragung aktiv", "Transmitiendo", "Transmitindo", "Передача активна"
        })},
        {"settings.officialSilenced", pick({
            "已停用 · 0 官方传输", "已停用 · 0 官方傳輸", "Silenced · 0 Official Traffic", "停止中 · 公式送信ゼロ", "중단됨 · 공식 전송 0",
            "Désactivé · 0 trafic officiel", "Deaktiviert · 0 offizieller Traffic", "Silenciado · 0 tráfico oficial", "Desativado · 0 tráfego oficial", "Отключён · 0 официального трафика"
        })},
        {"settings.modeOfficial", pick({
            "官方服务器", "官方伺服器", "Official Server", "公式サーバー", "공식 서버",
            "Serveur officiel", "Offizieller Server", "Servidor oficial", "Servidor oficial", "Официальный сервер"
        })},
        {"settings.modeCustom", pick({
            "自定义服务器", "自訂伺服器", "Custom Server", "カスタムサーバー", "사용자 지정 서버",
            "Serveur personnalisé", "Eigener Server", "Servidor personalizado", "Servidor personalizado", "Свой сервер"
        })},
        {"settings.modeLocalOnly", pick({
            "纯本地模式（永久免费）", "純本地模式（永久免費）", "Pure Local Mode (Free)", "純ローカルモード（永久無料）", "순수 로컬 모드 (영구 무료)",
            "Mode local pur (gratuit)", "Reiner Lokalmodus (kostenlos)", "Modo local puro (gratis)", "Modo local puro (grátis)", "Чисто локальный режим (бесплатно)"
        })},
        {"settings.requiresLicense", pick({
            "需签名授权", "需簽章授權", "License Required", "署名ライセンス必要", "서명 라이선스 필요",
            "Licence requise", "Lizenz erforderlich", "Requiere licencia", "Requer licença", "Требуется лицензия"
        })},
        {"settings.customServerPlaceholder", pick({
            "输入自建服务器地址（HTTPS 或局域网 HTTP，如 http://127.0.0.1:8787）", "輸入自建伺服器位址（HTTPS 或區域網路 HTTP，如 http://127.0.0.1:8787）", "Custom server URL (HTTPS or LAN HTTP, e.g. http://127.0.0.1:8787)", "カスタムサーバー URL（HTTPS または LAN HTTP 例: http://127.0.0.1:8787）", "사용자 지정 서버 URL (HTTPS 또는 LAN HTTP, 예: http://127.0.0.1:8787)",
            "URL du serveur personnalisé (HTTPS ou HTTP local, ex. http://127.0.0.1:8787)", "Eigene Server-URL (HTTPS oder LAN-HTTP, z. B. http://127.0.0.1:8787)", "URL del servidor propio (HTTPS o HTTP local, ej. http://127.0.0.1:8787)", "URL do servidor próprio (HTTPS ou HTTP local, ex. http://127.0.0.1:8787)", "URL своего сервера (HTTPS или локальный HTTP, напр. http://127.0.0.1:8787)"
        })},
        {"settings.testConnection", pick({
            "测试连接", "測試連線", "Test Connection", "接続テスト", "연결 테스트",
            "Tester la connexion", "Verbindung testen", "Probar conexión", "Testar conexão", "Проверить связь"
        })},
        {"settings.testOk", pick({
            "连接正常，延迟 ", "連線正常，延遲 ", "Reachable, latency ", "接続正常、応答 ", "연결 정상, 지연 ",
            "Accessible, latence ", "Erreichbar, Latenz ", "Accesible, latencia ", "Acessível, latência ", "Доступен, задержка "
        })},
        {"settings.testFail", pick({
            "连接失败：", "連線失敗：", "Connection failed: ", "接続失敗：", "연결 실패: ",
            "Échec de connexion : ", "Verbindung fehlgeschlagen: ", "Error de conexión: ", "Falha na conexão: ", "Ошибка подключения: "
        })},
        {"settings.serverSwitchIsolationNote", pick({
            "切换自建服务器时自动隔离本地加密库与待同步队列，绝不默认上传、迁移或覆盖已有数据。", "切換自建伺服器時自動隔離本地加密庫與待同步佇列，絕不預設上傳、遷移或覆寫既有資料。", "Switching custom servers isolates local vaults and sync queues automatically without migrating or overwriting existing data.", "カスタムサーバー切替時にローカル暗号化保管庫と同期キューを自動分離し、既存データを移行・上書きしません。", "사용자 지정 서버 전환 시 로컬 암호화 금고와 동기화 대기열이 자동 격리되며 기존 데이터를 이전하거나 덮어쓰지 않습니다.",
            "Changer de serveur personnalisé isole automatiquement le coffre local et la file d'attente sans migrer ni écraser vos données.", "Beim Wechseln eigener Server werden lokaler Tresor und Warteschlange automatisch isoliert, ohne bestehende Daten zu überschreiben.", "Cambiar de servidor propio aísla automáticamente la bóveda local y la cola de sincronización sin migrar ni sobrescribir datos.", "Trocar de servidor próprio isola automaticamente o cofre local e a fila de sincronização sem migrar nem sobrescrever dados.", "При смене собственного сервера локальное хранилище и очередь синхронизации изолируются без перезаписи данных."
        })},
        {"settings.offlineEditionTitle", pick({
            "MIPO HUB 离线买断版", "MIPO HUB 離線買斷版", "MIPO HUB Offline Buyout Edition", "MIPO HUB オフライン買い切り版", "MIPO HUB 오프라인 영구 소장판",
            "MIPO HUB Édition Hors Ligne", "MIPO HUB Offline-Kaufversion", "MIPO HUB Edición Sin Conexión", "MIPO HUB Edição Offline", "MIPO HUB Офлайн-версия"
        })},
        {"settings.offlineEditionBadge", pick({
            "离线买断 · 本地 + 自建", "離線買斷 · 本地 + 自建", "Offline Buyout · Local + Custom", "買い切り・ローカル＋自建", "영구 소장 · 로컬 + 자체 서버",
            "Hors ligne · Local + Perso", "Offline · Lokal + Eigener Server", "Sin conexión · Local + Propio", "Offline · Local + Próprio", "Офлайн · Локально + Свой сервер"
        })},
        {"settings.offlineEditionDesc", pick({
            "当前为离线买断版：支持纯本地永久离线使用与自建服务器自由切换，无需后台配置、无 30 天重登限制；不包含应用商店、技能商店、子应用及应用自带技能。", "目前為離線買斷版：支援純本地永久離線使用與自建伺服器自由切換，無需後台設定、無 30 天重登限制；不包含應用商店、技能商店、子應用及應用自帶技能。", "Offline Buyout Edition: use pure local offline mode or connect your own custom server with no backend configuration or 30-day re-login limit. Does not include App Store, Skill Store, sub-apps, or built-in app skills.", "オフライン買い切り版：バックエンド設定や 30 日再ログイン制限なしで、純ローカルまたはカスタムサーバーを自由に切り替えられます（アプリ市場・スキル市場・サブアプリ・アプリ内蔵スキルは含まれません）。", "오프라인 영구 소장판: 백엔드 설정이나 30일 재로그인 제한 없이 순수 로컬 오프라인과 자체 호스팅 서버를 자유롭게 전환할 수 있습니다(앱 마켓·스킬 마켓·하위 앱·앱 기본 스킬 제외).",
            "Édition Hors Ligne à achat unique : utilisez le mode local permanent ou votre propre serveur sans configuration backend ni limite de 30 jours (sans boutiques, sous-apps ni skills intégrés).", "Offline-Kaufversion: nutzen Sie dauerhaft den reinen Lokalmodus oder einen eigenen Server ohne Backend-Konfiguration oder 30-Tage-Limit (ohne App-/Skill-Markt, Sub-Apps oder App-Skills).", "Edición Sin Conexión de compra única: usa el modo local permanente o tu servidor propio sin configuración de backend ni límite de 30 días (sin tiendas, subapps ni skills integrados).", "Edição Offline vitalícia: use o modo local permanente ou seu servidor próprio sem configuração de backend nem limite de 30 dias (sem lojas, subapps ou skills embutidos).", "Офлайн-версия: работайте локально бессрочно или подключайте свой сервер без настройки бэкенда и 30-дневного лимита (без магазинов, подприложений и встроенных навыков)."
        })},
        {"settings.offlineCustomServerDesc", pick({
            "关闭时纯本地永久离线运行；开启后连接您的自建服务器同步数据（无需后台配置，断网自动回退本地运行）。", "關閉時純本地永久離線運作；開啟後連線您的自建伺服器同步資料（無需後台設定，斷網自動回退本地運作）。", "When off, runs purely locally offline forever; when on, syncs with your custom server (no backend grant required; falls back offline automatically).", "オフ時は純ローカルで永久オフライン動作、オン時はカスタムサーバーへ同期します（バックエンド設定不要、通信断時は自動ローカル動作）。", "끄면 순수 로컬로 영구 오프라인 실행되며, 켜면 자체 서버와 동기화합니다(백엔드 설정 불필요, 네트워크 단절 시 자동 로컬 전환).",
            "Désactivé : fonctionnement local permanent ; activé : synchronisation avec votre serveur personnalisé (sans configuration backend, bascule locale automatique).", "Aus: dauerhaft rein lokal; Ein: Synchronisierung mit Ihrem eigenen Server (keine Backend-Freigabe nötig, automatischer Offline-Fallback).", "Desactivado: modo local permanente; activado: sincroniza con tu servidor propio (sin configuración de backend, respaldo local automático).", "Desativado: modo local permanente; ativado: sincroniza com seu servidor próprio (sem configuração de backend, fallback local automático).", "Выкл.: постоянная локальная работа; вкл.: синхронизация со своим сервером (без настройки бэкенда, автопереход в офлайн при сбое)."
        })},
        {"settings.offlineEnableCustomServerDesc", pick({
            "开启后数据同步至下方自建服务器；关闭后切回纯本地离线空间。", "開啟後資料同步至下方自建伺服器；關閉後切回純本地離線空間。", "When enabled, data syncs to your custom server below; turn off to switch back to pure local offline storage.", "オンにすると下のカスタムサーバーに同期し、オフにすると純ローカルオフライン空間に戻ります。", "켜면 아래의 자체 서버로 동기화되며, 끄면 순수 로컬 오프라인 공간으로 돌아갑니다.",
            "Activé : synchronise vers votre serveur personnalisé ci-dessous ; désactivé : revient à l'espace local hors ligne.", "Ein: Synchronisierung mit dem eigenen Server unten; Aus: Rückkehr zum rein lokalen Offline-Bereich.", "Activado: sincroniza con tu servidor propio abajo; desactivado: vuelve al espacio local sin conexión.", "Ativado: sincroniza com o servidor próprio abaixo; desativado: volta ao espaço local offline.", "Вкл.: синхронизация с вашим сервером ниже; выкл.: возврат в чисто локальное офлайн-пространство."
        })},
        {"settings.customServerTitle", pick({
            "自建服务器", "自建伺服器", "Custom Server", "カスタムサーバー", "자체 호스팅 서버",
            "Serveur personnalisé", "Eigener Server", "Servidor propio", "Servidor próprio", "Собственный сервер"
        })},
        {"settings.customServerDesc", pick({
            "当前账号已获授权，可按需启用并连接自建服务器。网络异常时自动切换离线运行，恢复后自动同步。", "目前帳號已獲授權，可按需啟用並連線自建伺服器。網路異常時自動切換離線執行，恢復後自動同步。", "Your account is authorized to connect a custom self-hosted server. Network failures fall back offline automatically and sync upon recovery.", "このアカウントではカスタムサーバーを有効化できます。通信障害時は自動でオフライン動作に切り替わり、復旧後に自動同期します。", "이 계정은 자체 호스팅 서버 연결 권한이 있습니다. 네트워크 오류 시 자동으로 오프라인 전환되며 복구 시 자동 동기화됩니다.",
            "Votre compte est autorisé à utiliser un serveur personnalisé. En cas de coupure réseau, le mode hors ligne prend le relais et synchronise automatiquement au retour.", "Ihr Konto ist für eigene Server freigeschaltet. Bei Netzwerkausfall wird automatisch offline weitergearbeitet und nach Wiederherstellung synchronisiert.", "Tu cuenta tiene permiso para conectar un servidor propio. Ante fallos de red pasa automáticamente a modo sin conexión y sincroniza al recuperarse.", "Sua conta tem permissão para conectar um servidor próprio. Em falhas de rede, entra em modo offline automaticamente e sincroniza ao recuperar.", "Вашему аккаунту разрешено подключение к собственному серверу. При сбое сети включается офлайн-режим с автосинхронизацией после восстановления."
        })},
        {"settings.enableCustomServer", pick({
            "启用自建服务器", "啟用自建伺服器", "Enable Custom Server", "カスタムサーバーを有効にする", "자체 호스팅 서버 사용",
            "Activer le serveur personnalisé", "Eigenen Server aktivieren", "Activar servidor propio", "Ativar servidor próprio", "Включить собственный сервер"
        })},
        {"settings.enableCustomServerDesc", pick({
            "开启后数据与同步仅指向下方自建服务器地址；关闭后恢复默认连接。", "開啟後資料與同步僅指向下方自建伺服器位址；關閉後恢復預設連線。", "When enabled, data and sync go exclusively to your custom server below; turn off to restore the default connection.", "有効にするとデータと同期は下のカスタムサーバーのみに接続します。オフにすると既定の接続に戻ります。", "활성화하면 데이터와 동기화가 아래의 자체 서버로만 연결됩니다. 끄면 기본 연결로 복원됩니다.",
            "Activé, vos données et la synchronisation utilisent uniquement l'adresse ci-dessous ; désactivez pour revenir à la connexion par défaut.", "Wenn aktiviert, werden Daten und Synchronisierung nur an den unten angegebenen Server gesendet; zum Wiederherstellen der Standardverbindung deaktivieren.", "Al activarlo, los datos y la sincronización usan solo la dirección indicada abajo; desactívalo para volver a la conexión predeterminada.", "Ao ativar, dados e sincronização usam apenas o endereço abaixo; desative para restaurar a conexão padrão.", "При включении данные и синхронизация работают только с указанным ниже сервером; отключение вернёт стандартное подключение."
        })},
        {"settings.saveCustomServer", pick({
            "保存并应用", "儲存並套用", "Save & Apply", "保存して適用", "저장 및 적용",
            "Enregistrer et appliquer", "Speichern & anwenden", "Guardar y aplicar", "Salvar e aplicar", "Сохранить и применить"
        })},
        {"settings.appMarketEnabled", pick({
            "应用市场：已开通", "應用市場：已開通", "App Store: Enabled", "アプリ市場：有効", "앱 마켓: 활성화됨",
            "Boutique d'apps : activée", "App-Markt: aktiviert", "Tienda de apps: activa", "Loja de apps: ativada", "Магазин приложений: активен"
        })},
        {"settings.appMarketAddonNeeded", pick({
            "应用市场：需独立加购", "應用市場：需獨立加購", "App Store: Add-on Required", "アプリ市場：追加契約が必要", "앱 마켓: 별도 추가 필요",
            "Boutique d'apps : option requise", "App-Markt: Zusatzoption nötig", "Tienda de apps: requiere complemento", "Loja de apps: requer complemento", "Магазин приложений: требуется опция"
        })},
        {"settings.skillMarketEnabled", pick({
            "技能市场：已开通", "技能市場：已開通", "Skill Store: Enabled", "スキル市場：有効", "스킬 마켓: 활성화됨",
            "Boutique de skills : activée", "Skill-Markt: aktiviert", "Tienda de skills: activa", "Loja de skills: ativada", "Магазин навыков: активен"
        })},
        {"settings.skillMarketAddonNeeded", pick({
            "技能市场：需独立加购", "技能市場：需獨立加購", "Skill Store: Add-on Required", "スキル市場：追加契約が必要", "스킬 마켓: 별도 추가 필요",
            "Boutique de skills : option requise", "Skill-Markt: Zusatzoption nötig", "Tienda de skills: requiere complemento", "Loja de skills: requer complemento", "Магазин навыков: требуется опция"
        })},
        {"settings.majorUpgradeAllowed", pick({
            "大版本更新：允许", "大版本更新：允許", "Major Upgrades: Allowed", "メジャー更新：許可", "메이저 업그레이드: 허용",
            "Mises à jour majeures : autorisées", "Major-Upgrades: erlaubt", "Actualizaciones mayores: permitidas", "Atualizações maiores: permitidas", "Крупные обновления: разрешены"
        })},
        {"settings.majorUpgradeCapped", pick({
            "更新范围：仅限 v", "更新範圍：僅限 v", "Updates: v", "更新範囲：v", "업데이트 범위: v",
            "Mises à jour : v", "Updates: v", "Actualizaciones: v", "Atualizações: v", "Обновления: только v"
        })},
        {"settings.majorUpgradeMinorOnly", pick({
            "更新范围：仅限同大版本小更新", "更新範圍：僅限同大版本小更新", "Updates: Minor Releases Only", "更新範囲：同一メジャー版のみ", "업데이트 범위: 동일 메이저 버전만",
            "Mises à jour : mineures uniquement", "Updates: nur Nebenreleases", "Actualizaciones: solo menores", "Atualizações: apenas menores", "Обновления: только минорные"
        })},
        {"settings.majorUpgradeAuto", pick({
            "更新范围：自动更新", "更新範圍：自動更新", "Updates: Automatic", "更新範囲：自動更新", "업데이트 범위: 자동 업데이트",
            "Mises à jour : automatiques", "Updates: automatisch", "Actualizaciones: automáticas", "Atualizações: automáticas", "Обновления: автоматически"
        })},
        {"settings.applyServerMode", pick({
            "保存并应用模式", "儲存並套用模式", "Save & Apply Mode", "保存して適用", "저장 및 적용",
            "Enregistrer et appliquer", "Speichern & anwenden", "Guardar y aplicar", "Salvar e aplicar", "Сохранить и применить"
        })},
        {"settings.manualOffline", pick({
            "主动离线模式", "主動離線模式", "Manual Offline Mode", "手動オフラインモード", "수동 오프라인 모드",
            "Mode hors ligne manuel", "Manueller Offlinemodus", "Modo sin conexión manual", "Modo offline manual", "Ручной офлайн-режим"
        })},
        {"settings.manualOfflineDesc", pick({
            "暂停全部 MIPO 管理的远端网络通信，仅在本地工作空间读写；关闭后后台自动恢复同步。", "暫停全部 MIPO 管理的遠端網路通訊，僅在本地工作空間讀寫；關閉後背景自動恢復同步。", "Pauses all MIPO-managed remote traffic and works strictly locally. Re-enabling automatically resumes background sync.", "MIPO 管理下の全リモート通信を停止しローカルのみで作業します。解除するとバックグラウンド同期が自動再開します。", "MIPO가 관리하는 모든 원격 통신을 중지하고 로컬에서만 작업합니다. 해제 시 백그라운드 동기화가 자동 재개됩니다.",
            "Met en pause tout trafic distant géré par MIPO ; la désactivation reprend la synchronisation en arrière-plan.", "Pausiert jeglichen von MIPO verwalteten Remote-Verkehr; beim Ausschalten startet die Hintergrund-Synchronisierung automatisch.", "Pausa todo el tráfico remoto gestionado por MIPO; al desactivar se reanuda la sincronización automática.", "Pausa todo o tráfego remoto gerenciado pelo MIPO; ao desativar, a sincronização em segundo plano é retomada.", "Приостанавливает весь управляемый MIPO сетевой трафик; при выключении фоновая синхронизация возобновится."
        })},
        {"settings.pauseSync", pick({
            "暂停后台云同步", "暫停背景雲同步", "Pause Background Cloud Sync", "バックグラウンド同期を一時停止", "백그라운드 클라우드 동기화 일시 중지",
            "Mettre en pause la synchronisation cloud", "Hintergrund-Synchronisierung pausieren", "Pausar sincronización en segundo plano", "Pausar sincronização em segundo plano", "Приостановить фоновую синхронизацию"
        })},
        {"settings.pauseSyncDesc", pick({
            "保留本地待同步队列（Outbox），仅暂缓上传与拉取。", "保留本地待同步佇列（Outbox），僅暫緩上傳與拉取。", "Keeps your persistent local outbox intact while deferring uploads and pulls.", "ローカル送信キュー（Outbox）を保持したまま送受信のみ一時停止します。", "로컬 동기화 대기열(Outbox)을 유지한 채 업로드와 풀만 보류합니다.",
            "Conserve la file d'attente locale (Outbox) en suspendant uniquement les échanges.", "Behält die lokale Warteschlange (Outbox) bei und pausiert nur den Datenaustausch.", "Mantiene intacta la cola local (Outbox) mientras aplaza subidas y descargas.", "Mantém a fila local (Outbox) intacta enquanto adia envios e downloads.", "Сохраняет локальную очередь (Outbox), временно откладывая отправку и загрузку."
        })},
        {"settings.thirdPartyBoundaryNote", pick({
            "说明：上述停用规则严格限制所有 MIPO 托管的网络通道；独立子应用或第三方进程主动发起的外部连接不受宿主单方面拦截。", "說明：上述停用規則嚴格限制所有 MIPO 託管的網路通道；獨立子應用或第三方行程主動發起的外部連線不受宿主單方面攔截。", "Note: Silence rules strictly block all MIPO-managed network channels. External connections initiated independently by standalone sub-apps or third-party processes are outside host interception.", "注：上記停止ポリシーは MIPO 管理下の全通信を遮断します。独立子アプリや外部プロセス自身が張る接続はホストの遮断範囲外です。", "참고: 위 중단 정책은 MIPO가 관리하는 모든 네트워크 채널을 차단합니다. 독립 하위 앱이나 타사 프로세스가 직접 시작하는 외부 연결은 호스트 차단 범위 밖입니다.",
            "Remarque : ces règles bloquent strictement les canaux gérés par MIPO ; les connexions directes d'applications tierces indépendantes restent hors périmètre.", "Hinweis: Diese Regeln sperren alle von MIPO verwalteten Kanäle. Eigenständige Drittanbieterprozesse liegen außerhalb der Host-Grenze.", "Nota: Estas reglas bloquean todos los canales gestionados por MIPO; las conexiones directas de procesos externos quedan fuera del control del host.", "Nota: Estas regras bloqueiam todos os canais gerenciados pelo MIPO; conexões diretas de processos externos estão fora do alcance do host.", "Примечание: правила блокируют все сетевые каналы, управляемые MIPO; прямые соединения сторонних процессов находятся вне контроля хоста."
        })},
        {"settings.localAuthTitle", pick({
            "本地身份与工作空间安全", "本地身分與工作空間安全", "Local Identity & Workspace Security", "ローカルID・ワークスペース保護", "로컬 ID 및 워크스페이스 보안",
            "Identité locale et sécurité de l'espace", "Lokale Identität & Arbeitsbereichssicherheit", "Identidad local y seguridad del espacio", "Identidade local e segurança do espaço", "Локальная учётная запись и безопасность"
        })},
        {"settings.localAuthDesc", pick({
            "为无独立 MIPO 密码的第三方/SSO 账号设置独立 Argon2id 本地解锁口令，并明确区分退出在线账号、锁定本地工作空间与删除本地数据。", "為無獨立 MIPO 密碼的第三方/SSO 帳號設定獨立 Argon2id 本地解鎖口令，並明確區分退出線上帳號、鎖定本地工作空間與刪除本地資料。", "Set an independent Argon2id local unlock passcode (for OAuth/SSO users without a MIPO password) and clearly separate signing out online, locking locally, and deleting local data.", "パスワードを持たない SSO/サードパーティアカウント向けに Argon2id ローカル解除パスコードを設定し、オンラインログアウト・ローカルロック・データ削除を明確に分離します。", "별도 비밀번호가 없는 SSO/외부 계정에 독립 Argon2id 로컬 잠금 해제 암호를 설정하고, 온라인 로그아웃·로컬 잠금·로컬 데이터 삭제를 명확히 분리합니다.",
            "Définissez un code local Argon2id indépendant (SSO/OAuth) et séparez clairement déconnexion en ligne, verrouillage local et suppression locale.", "Legen Sie einen unabhängigen Argon2id-Entsperrcode (für SSO/OAuth) fest und trennen Sie Online-Abmeldung, lokale Sperre und Datenlöschung.", "Configura un código local Argon2id independiente (para SSO/OAuth) y separa cerrar sesión en línea, bloquear localmente y eliminar datos locales.", "Defina um código local Argon2id independente (para SSO/OAuth) e separe sair da conta online, bloquear localmente e excluir dados locais.", "Задайте локальный код Argon2id (для SSO/OAuth) и чётко разделяйте выход из онлайн-аккаунта, локальную блокировку и удаление данных."
        })},
        {"settings.localPasscodePlaceholder", pick({
            "设置独立本地解锁口令（至少 6 位，Argon2id 加密保存）", "設定獨立本地解鎖口令（至少 6 位，Argon2id 加密儲存）", "Set local unlock passcode (min 6 chars, Argon2id)", "独立ローカル解除パスコード（6文字以上・Argon2id）", "독립 로컬 잠금 해제 암호 설정 (6자 이상, Argon2id)",
            "Code de déverrouillage local (min. 6 car., Argon2id)", "Lokaler Entsperrcode (mind. 6 Zeichen, Argon2id)", "Código de desbloqueo local (mín. 6 car., Argon2id)", "Código de desbloqueio local (mín. 6 car., Argon2id)", "Локальный код разблокировки (мин. 6 симв., Argon2id)"
        })},
        {"settings.saveLocalPasscode", pick({
            "保存本地口令", "儲存本地口令", "Save Passcode", "口令を保存", "암호 저장",
            "Enregistrer le code", "Code speichern", "Guardar código", "Salvar código", "Сохранить код"
        })},
        {"settings.signOutOnlineOnly", pick({
            "退出在线账号（保留本地工作空间）", "退出線上帳號（保留本地工作空間）", "Sign Out Online Only (Keep Local Workspace)", "オンラインのみサインアウト（ローカル保持）", "온라인 계정만 로그아웃 (로컬 유지)",
            "Déconnexion en ligne seule (garder le local)", "Nur online abmelden (Lokal behalten)", "Cerrar sesión en línea (conservar local)", "Sair da conta online (manter local)", "Выйти только онлайн (сохранить локально)"
        })},
        {"settings.lockLocalWorkspace", pick({
            "锁定本地工作空间", "鎖定本地工作空間", "Lock Local Workspace", "ローカルワークスペースをロック", "로컬 워크스페이스 잠금",
            "Verrouiller l'espace local", "Lokalen Arbeitsbereich sperren", "Bloquear espacio local", "Bloquear espaço local", "Заблокировать локальную среду"
        })},
        {"settings.deleteLocalData", pick({
            "删除本地账号数据", "刪除本地帳號資料", "Delete Local Account Data", "ローカルアカウントデータを削除", "로컬 계정 데이터 삭제",
            "Supprimer les données locales", "Lokale Kontodaten löschen", "Eliminar datos locales de cuenta", "Excluir dados locais da conta", "Удалить локальные данные"
        })},
        {"settings.cancelDeleteLocal", pick({
            "取消删除", "取消刪除", "Cancel Deletion", "削除をキャンセル", "삭제 취소",
            "Annuler la suppression", "Löschen abbrechen", "Cancelar eliminación", "Cancelar exclusão", "Отменить удаление"
        })},
        {"settings.deleteLocalWarn", pick({
            "此操作仅永久删除当前服务器作用域下的本地数据库、队列与本地凭证，不影响其他服务器或云端数据。请输入本地密码或解锁口令确认：", "此操作僅永久刪除目前伺服器作用域下的本地資料庫、佇列與本地憑證，不影響其他伺服器或雲端資料。請輸入本地密碼或解鎖口令確認：", "Permanently deletes ONLY the local DB, outbox, and local verifier for this server scope (other servers and cloud data remain untouched). Enter your local password/passcode to confirm:", "現在のサーバースコープのローカルDB・キュー・認証情報のみを完全削除します（他サーバー・クラウドには影響しません）。確認のためパスワードを入力してください：", "현재 서버 범위의 로컬 DB, 대기열 및 로컬 인증 정보만 영구 삭제합니다 (다른 서버 및 클라우드에는 영향 없음). 확인을 위해 로컬 비밀번호를 입력하세요:",
            "Supprime définitivement uniquement la base locale, la file et les identifiants de ce serveur. Saisissez votre mot de passe local pour confirmer :", "Löscht dauerhaft NUR lokale Datenbank, Warteschlange und Zugangsdaten dieses Servers. Zur Bestätigung lokales Passwort eingeben:", "Elimina permanentemente SOLO la base local, cola y credenciales de este servidor. Ingresa tu contraseña local para confirmar:", "Exclui permanentemente APENAS o banco local, fila e credenciais deste servidor. Digite sua senha local para confirmar:", "Безвозвратно удалит ТОЛЬКО локальную БД, очередь и учётные данные этого сервера. Введите локальный пароль для подтверждения:"
        })},
        {"settings.deleteLocalSecretPlaceholder", pick({
            "输入本地密码 / 解锁口令", "輸入本地密碼 / 解鎖口令", "Enter local password / passcode", "ローカルパスワード / パスコードを入力", "로컬 비밀번호 / 암호 입력",
            "Mot de passe / code local", "Lokales Passwort / Code", "Contraseña / código local", "Senha / código local", "Локальный пароль / код"
        })},
        {"settings.confirmDeleteLocal", pick({
            "确认永久删除", "確認永久刪除", "Confirm Permanent Delete", "完全削除を確認", "영구 삭제 확인",
            "Confirmer la suppression", "Endgültig löschen", "Confirmar eliminación", "Confirmar exclusão", "Подтвердить удаление"
        })},
        {"settings.licensesTitle", pick({
            "数字签名授权与永久买断", "數位簽章授權與永久買斷", "Signed Licenses & Perpetual Buyouts", "電子署名ライセンス・買い切り", "전자서명 라이선스 및 영구 구매",
            "Licences signées et achats perpétuels", "Signierte Lizenzen & Dauerlizenzen", "Licencias firmadas y compra perpetua", "Licenças assinadas e compra perpétua", "Подписанные и бессрочные лицензии"
        })},
        {"settings.customServerLicensed", pick({
            "自定义服务器已授权", "自訂伺服器已授權", "Custom Server Licensed", "カスタムサーバー認証済み", "사용자 지정 서버 라이선스 활성",
            "Serveur personnalisé sous licence", "Eigener Server lizenziert", "Servidor propio con licencia", "Servidor próprio licenciado", "Свой сервер лицензирован"
        })},
        {"settings.standardLicense", pick({
            "免费本地 + 官方版", "免費本地 + 官方版", "Free Local + Official", "無料ローカル + 公式版", "무료 로컬 + 공식 버전",
            "Local gratuit + Officiel", "Kostenlos lokal + Offiziell", "Local gratis + Oficial", "Local grátis + Oficial", "Бесплатный локальный + Официальный"
        })},
        {"settings.offlineRevocationNote", pick({
            "离线状态下使用内置可信 Ed25519 公钥本地验签；永久买断授权激活后无需联网续期。离线状态下无法实时获知远端退款或吊销，联网同步后刷新。", "離線狀態下使用內建可信 Ed25519 公鑰本地驗簽；永久買斷授權啟用後無需聯網續期。離線狀態下無法即時獲知遠端退款或撤銷，聯網同步後重新整理。", "Verified locally offline using the pinned Ed25519 public key; perpetual buyouts require no periodic phone-home. Note: remote refunds/revocations cannot be detected while offline until reconnection.", "内蔵の信頼済み Ed25519 公開鍵でオフライン検証します。買い切りライセンスは定期的なオンライン確認不要です（オフライン中は遠隔失効を即時検知できず、再接続時に更新されます）。", "내장된 신뢰 Ed25519 공개키로 오프라인 검증되며, 영구 구매 라이선스는 주기적 온라인 확인이 필요 없습니다. 오프라인 중 원격 취소/환불은 재연결 시 반영됩니다.",
            "Vérifié hors ligne via la clé publique Ed25519 intégrée ; les licences perpétuelles ne requièrent aucun contrôle périodique. Les révocations distantes sont actualisées à la reconnexion.", "Offline-Prüfung per integriertem Ed25519-Schlüssel; Dauerlizenzen benötigen keinen periodischen Serverkontakt. Widerrufe werden erst beim nächsten Online-Abgleich erkannt.", "Verificado sin conexión con clave pública Ed25519 integrada; las compras perpetuas no requieren validación periódica. Las revocaciones remotas se actualizan al reconectar.", "Verificado offline pela chave pública Ed25519 integrada; licenças perpétuas não exigem validação periódica. Revogações remotas são sincronizadas ao reconectar.", "Проверяется офлайн встроенным публичным ключом Ed25519; бессрочные лицензии не требуют периодической проверки. Удалённый отзыв обновляется при выходе в сеть."
        })},
        {"settings.licenseValid", pick({
            "验签通过", "驗簽通過", "Signature Valid", "署名検証済み", "서명 유효",
            "Signature valide", "Signatur gültig", "Firma válida", "Assinatura válida", "Подпись верна"
        })},
        {"settings.importLicensePlaceholder", pick({
            "粘贴官方签发的 Ed25519 数字签名授权 JSON（支持完全离线导入验证）", "貼上官方簽發的 Ed25519 數位簽章授權 JSON（支援完全離線匯入驗證）", "Paste official Ed25519 signed license JSON (verifies 100% offline)", "公式発行の Ed25519 署名ライセンス JSON を貼り付け（完全オフライン検証）", "공식 발급 Ed25519 서명 라이선스 JSON 붙여넣기 (완전 오프라인 검증)",
            "Collez le JSON de licence signée Ed25519 (vérification 100 % hors ligne)", "Offizielles Ed25519-signiertes Lizenz-JSON einfügen (100 % offline)", "Pega el JSON de licencia firmada Ed25519 (verificación 100 % sin conexión)", "Cole o JSON da licença assinada Ed25519 (verificação 100% offline)", "Вставьте подписанный JSON лицензии Ed25519 (проверка 100% офлайн)"
        })},
        {"settings.importLicense", pick({
            "离线导入授权", "離線匯入授權", "Import Offline", "オフライン取込", "오프라인 가져오기",
            "Importer hors ligne", "Offline importieren", "Importar sin conexión", "Importar offline", "Импорт офлайн"
        })},
        {"settings.storeCacheTitle", pick({
            "应用商店与技能商店临时缓存", "應用商店與技能商店暫存快取", "App Store & Skill Store Cache", "アプリ・スキルストア一時キャッシュ", "앱·스킬 스토어 임시 캐시",
            "Cache temporaire des boutiques", "Temporärer Store-Cache", "Caché temporal de tiendas", "Cache temporário das lojas", "Временный кэш магазинов"
        })},
        {"settings.storeCacheDesc", pick({
            "独立磁盘临时缓存（上限 20 MB，不纳入云同步），支持断网浏览历史目录。清理缓存绝不会删除已安装应用、已安装 Skill、自定义 Skill、数字授权或加密记忆库。", "獨立磁碟暫存快取（上限 20 MB，不納入雲同步），支援斷網瀏覽歷史目錄。清理快取絕不會刪除已安裝應用、已安裝 Skill、自訂 Skill、數位授權或加密記憶庫。", "Isolated ephemeral disk cache (20 MB cap, never synced) for offline browsing. Clearing cache NEVER removes installed apps, installed/custom skills, licenses, or vault data.", "独立した一時ディスクキャッシュ（上限 20 MB・同期対象外）でオフライン閲覧に対応。削除してもインストール済みアプリ・スキル・ライセンス・記憶データは消えません。", "클라우드 동기화에서 제외되는 독립 디스크 캐시(최대 20MB)입니다. 캐시를 지워도 설치된 앱, 스킬, 사용자 지정 스킬, 라이선스 및 암호화 금고는 삭제되지 않습니다.",
            "Cache disque isolé (max. 20 Mo, jamais synchronisé) pour la navigation hors ligne. Le vider ne supprime jamais les apps, skills, licences ou le coffre-fort.", "Isolierter temporärer Cache (max. 20 MB, nie synchronisiert) zum Offline-Stöbern. Das Leeren löscht niemals Apps, Skills, Lizenzen oder Tresordaten.", "Caché de disco aislada (límite 20 MB, nunca sincronizada) para navegar sin conexión. Borrarla nunca elimina apps, skills, licencias ni la bóveda.", "Cache de disco isolado (limite 20 MB, nunca sincronizado) para navegar offline. Limpar nunca remove apps, skills, licenças ou dados do cofre.", "Изолированный временный кэш на диске (до 20 МБ, не синхронизируется). Очистка никогда не удалит приложения, навыки, лицензии или хранилище."
        })},
        {"settings.clearStoreCache", pick({
            "清理商店缓存", "清理商店快取", "Clear Store Cache", "キャッシュを削除", "스토어 캐시 삭제",
            "Vider le cache", "Cache leeren", "Borrar caché", "Limpar cache", "Очистить кэш"
        })},
        {"settings.cacheFiles", pick({
            "缓存文件：", "快取檔案：", "Cached files: ", "キャッシュ件数：", "캐시 파일: ",
            "Fichiers en cache : ", "Cache-Dateien: ", "Archivos en caché: ", "Arquivos em cache: ", "Файлов в кэше: "
        })},
        {"settings.cacheSize", pick({
            "占用空间：", "佔用空間：", "Disk usage: ", "使用容量：", "사용 공간: ",
            "Espace utilisé : ", "Speicherplatz: ", "Espacio usado: ", "Espaço usado: ", "Размер кэша: "
        })},
        {"settings.appCacheEmpty", pick({
            "应用目录：未缓存", "應用目錄：未快取", "App Catalog: Not Cached", "アプリ一覧：未キャッシュ", "앱 목록: 캐시 없음",
            "Catalogue apps : vide", "App-Katalog: nicht im Cache", "Catálogo apps: sin caché", "Catálogo apps: sem cache", "Каталог приложений: пуст"
        })},
        {"settings.appCacheFresh", pick({
            "应用目录：已缓存", "應用目錄：已快取", "App Catalog: Cached", "アプリ一覧：キャッシュ済", "앱 목록: 캐시됨",
            "Catalogue apps : en cache", "App-Katalog: im Cache", "Catálogo apps: en caché", "Catálogo apps: em cache", "Каталог приложений: в кэше"
        })},
        {"settings.appCacheStale", pick({
            "应用目录：旧缓存", "應用目錄：舊快取", "App Catalog: Stale Cache", "アプリ一覧：旧キャッシュ", "앱 목록: 오래된 캐시",
            "Catalogue apps : ancien", "App-Katalog: veraltet", "Catálogo apps: antiguo", "Catálogo apps: antigo", "Каталог приложений: устарел"
        })},
        {"settings.skillCacheEmpty", pick({
            "技能目录：未缓存", "技能目錄：未快取", "Skill Catalog: Not Cached", "スキル一覧：未キャッシュ", "스킬 목록: 캐시 없음",
            "Catalogue skills : vide", "Skill-Katalog: nicht im Cache", "Catálogo skills: sin caché", "Catálogo skills: sem cache", "Каталог навыков: пуст"
        })},
        {"settings.skillCacheFresh", pick({
            "技能目录：已缓存", "技能目錄：已快取", "Skill Catalog: Cached", "スキル一覧：キャッシュ済", "스킬 목록: 캐시됨",
            "Catalogue skills : en cache", "Skill-Katalog: im Cache", "Catálogo skills: en caché", "Catálogo skills: em cache", "Каталог навыков: в кэше"
        })},
        {"settings.skillCacheStale", pick({
            "技能目录：旧缓存", "技能目錄：舊快取", "Skill Catalog: Stale Cache", "スキル一覧：旧キャッシュ", "스킬 목록: 오래된 캐시",
            "Catalogue skills : ancien", "Skill-Katalog: veraltet", "Catálogo skills: antiguo", "Catálogo skills: antigo", "Каталог навыков: устарел"
        })},
        {"offline.state.graceExpired", pick({
            "30天离线已到期（需重新登录）", "30天離線已到期（需重新登入）", "30-day offline grace expired (sign-in required)", "30日間のオフライン猶予期限切れ（再ログイン必要）", "30일 오프라인 유예 만료 (재로그인 필요)",
            "Délai hors ligne de 30 jours expiré (connexion requise)", "30-Tage-Offline-Frist abgelaufen (Anmeldung erforderlich)", "Período sin conexión de 30 días vencido (requiere inicio de sesión)", "Prazo offline de 30 dias expirado (login necessário)", "30-дневный офлайн-период истёк (нужен вход)"
        })},
        {"settings.graceUnlimited", pick({
            "不用服务器买断 · 永久离线", "不用伺服器買斷 · 永久離線", "No-Server Buyout · Unlimited Offline", "サーバー不要買い切り・無期限オフライン", "서버 불필요 구매 · 영구 오프라인",
            "Licence sans serveur · Hors ligne illimité", "Ohne-Server-Lizenz · Unbegrenzt offline", "Licencia sin servidor · Sin conexión ilimitado", "Licença sem servidor · Offline ilimitado", "Лицензия без сервера · Безлимитный офлайн"
        })},
        {"settings.graceExpired", pick({
            "30 天离线已过期 · 需重登", "30 天離線已過期 · 需重登", "30-day offline grace expired · Re-login required", "30日間オフライン期限切れ・再ログイン必要", "30일 오프라인 만료 · 재로그인 필요",
            "Délai hors ligne 30 j expiré · Reconnexion requise", "30-Tage-Offline abgelaufen · Neuanmeldung nötig", "30 días sin conexión vencidos · Requiere reingreso", "30 dias offline expirados · Novo login necessário", "30 дн. офлайн истекли · Требуется вход"
        })},
        {"settings.graceRemainingPrefix", pick({
            "离线宽限剩余 ", "離線寬限剩餘 ", "Offline grace: ", "オフライン猶予 残り ", "오프라인 유예 남음 ",
            "Hors ligne restant : ", "Offline-Frist noch ", "Gracia sin conexión: ", "Prazo offline restante: ", "Офлайн-запас: "
        })},
        {"settings.graceRemainingSuffix", pick({
            " 天", " 天", " d", " 日", "일",
            " j", " T.", " d", " d", " дн."
        })},
        {"settings.gracePolicy30d", pick({
            "30 天离线宽限", "30 天離線寬限", "30-day offline grace", "30日間オフライン猶予", "30일 오프라인 유예",
            "Délai hors ligne 30 jours", "30 Tage Offline-Frist", "30 días sin conexión", "30 dias offline", "30 дней офлайн"
        })},
        {"settings.requiresBuyout", pick({
            "需一次性买断", "需一次性買斷", "One-Time Buyout Required", "買い切りライセンス必要", "일회성 구매 필요",
            "Achat unique requis", "Einmalkauf erforderlich", "Requiere compra única", "Requer compra única", "Требуется разовая лицензия"
        })},
        {"entry.importLicenseTitle", pick({
            "导入一次性买断授权", "匯入一次性買斷授權", "Import One-Time Buyout License", "買い切りライセンスをインポート", "일회성 구매 라이선스 가져오기",
            "Importer une licence perpétuelle", "Einmalkauf-Lizenz importieren", "Importar licencia perpetua", "Importar licença perpétua", "Импорт бессрочной лицензии"
        })},
        {"entry.offlineGraceExpiredNotice", pick({
            "当前账号已超过 30 天未联网验证，请重新登录服务器继续使用（本地数据完整保留），或导入「不用服务器」一次性买断授权永久离线使用。", "目前帳號已超過 30 天未聯網驗證，請重新登入伺服器繼續使用（本地資料完整保留），或匯入「不用伺服器」一次性買斷授權永久離線使用。", "This server account has not been verified online for over 30 days. Sign in to your server to renew (all local data is preserved), or import a No-Server buyout license for permanent offline use.", "このアカウントは30日以上オンライン検証されていません。サーバーに再ログインして更新するか（ローカルデータは保持されます）、サーバー不要の買い切りライセンスをインポートしてください。", "이 계정은 30일 이상 온라인 확인되지 않았습니다. 서버에 다시 로그인하여 갱신하거나(로컬 데이터 보존), 서버 불필요 구매 라이선스를 가져오세요.",
            "Ce compte n'a pas été vérifié en ligne depuis plus de 30 jours. Reconnectez-vous au serveur (vos données locales sont conservées) ou importez une licence sans serveur.", "Dieses Konto wurde über 30 Tage nicht online geprüft. Melden Sie sich am Server neu an (lokale Daten bleiben erhalten) oder importieren Sie eine Ohne-Server-Lizenz.", "Esta cuenta lleva más de 30 días sin verificación en línea. Inicia sesión en tu servidor para renovar (datos locales conservados) o importa una licencia sin servidor.", "Esta conta está há mais de 30 dias sem verificação online. Entre novamente no servidor (seus dados locais são mantidos) ou importe uma licença sem servidor.", "Аккаунт не проверялся в сети более 30 дней. Войдите на сервер снова (локальные данные сохранены) или импортируйте лицензию без сервера."
        })},
        {"entry.importLicenseHint", pick({
            "粘贴管理员签发的 Ed25519 数字签名买断授权 JSON（支持离线验证），激活后可彻底不用服务器永久离线使用，或配置自定义服务器。", "貼上管理員簽發的 Ed25519 數位簽章買斷授權 JSON（支援離線驗證），啟用後可徹底不用伺服器永久離線使用，或設定自訂伺服器。", "Paste the Ed25519 digitally signed buyout license JSON issued by your administrator (verifies 100% offline) to unlock permanent no-server local mode or custom servers.", "管理者が発行した Ed25519 署名済み買い切りライセンス JSON を貼り付けてください（オフライン検証対応）。有効化するとサーバー不要の永久ローカル利用が可能になります。", "관리자가 발급한 Ed25519 서명 구매 라이선스 JSON을 붙여넣으세요(오프라인 검증 지원). 활성화 시 서버 없이 영구 오프라인 사용이 가능합니다.",
            "Collez le JSON de licence signée Ed25519 (vérification hors ligne) pour activer le mode local permanent sans serveur ou un serveur personnalisé.", "Fügen Sie das Ed25519-signierte Lizenz-JSON ein (Offline-Prüfung), um den dauerhaften Lokalmodus ohne Server oder eigene Server freizuschalten.", "Pega el JSON de licencia firmada Ed25519 (verificación sin conexión) para activar el modo local permanente sin servidor o servidores propios.", "Cole o JSON da licença assinada Ed25519 (verificação offline) para ativar o modo local permanente sem servidor ou servidores próprios.", "Вставьте JSON подписанной Ed25519-лицензии (проверяется офлайн), чтобы открыть бессрочный локальный режим без сервера или собственный сервер."
        })},
        {"entry.importLicensePlaceholder", pick({
            "粘贴完整的签名授权 JSON…", "貼上完整的簽章授權 JSON…", "Paste signed license JSON…", "署名済みライセンス JSON を貼り付け…", "서명된 라이선스 JSON 붙여넣기…",
            "Coller le JSON de licence signée…", "Signiertes Lizenz-JSON einfügen…", "Pega el JSON de licencia firmada…", "Cole o JSON da licença assinada…", "Вставьте JSON подписанной лицензии…"
        })},
        {"entry.submitImportLicense", pick({
            "离线验证并激活买断授权", "離線驗證並啟用買斷授權", "Verify Offline & Activate Buyout License", "オフライン検証してライセンスを有効化", "오프라인 검증 및 라이선스 활성화",
            "Vérifier hors ligne et activer la licence", "Offline prüfen & Lizenz aktivieren", "Verificar sin conexión y activar licencia", "Verificar offline e ativar licença", "Проверить офлайн и активировать лицензию"
        })},
        {"entry.offlineLocalEntitled", pick({
            "不用服务器：创建纯本地离线身份（已获买断授权）", "不用伺服器：建立純本地離線身分（已獲買斷授權）", "No-Server: Create Local Identity (Licensed)", "サーバー不要：ローカルIDを作成（ライセンス済）", "서버 불필요: 로컬 오프라인 ID 생성 (라이선스 보유)",
            "Sans serveur : créer une identité locale (autorisé)", "Ohne Server: Lokale Identität erstellen (lizenziert)", "Sin servidor: crear identidad local (autorizado)", "Sem servidor: criar identidade local (licenciado)", "Без сервера: создать локальный профиль (лицензия)"
        })},
        {"entry.offlineLocalBuyout", pick({
            "导入买断授权 / 启用不用服务器纯本地模式", "匯入買斷授權 / 啟用不用伺服器純本地模式", "Import Buyout License / Enable No-Server Local Mode", "買い切りライセンスをインポート / サーバー不要モードを有効化", "구매 라이선스 가져오기 / 서버 불필요 로컬 모드 활성화",
            "Importer licence / Activer mode local sans serveur", "Lizenz importieren / Lokalmodus ohne Server aktivieren", "Importar licencia / Activar modo local sin servidor", "Importar licença / Ativar modo local sem servidor", "Импорт лицензии / Включить локальный режим без сервера"
        })},
        {"offline.banner.graceExpired", pick({
            "当前账号已超过 30 天未联网校验 · 请重新登录以继续同步与使用", "目前帳號已超過 30 天未聯網校驗 · 請重新登入以繼續同步與使用", "30-day offline grace expired · Sign in again to resume syncing and access", "30日間のオフライン猶予が期限切れです・再ログインして同期と利用を再開してください", "30일 오프라인 유예가 만료되었습니다 · 계속 동기화하고 사용하려면 다시 로그인하세요",
            "Délai hors ligne de 30 jours expiré · Reconnectez-vous pour reprendre la synchronisation", "30-Tage-Offline-Frist abgelaufen · Melden Sie sich erneut an, um fortzufahren", "Período sin conexión de 30 días vencido · Inicia sesión nuevamente para continuar", "Prazo offline de 30 dias expirado · Faça login novamente para continuar", "30-дневный офлайн-период истёк · Войдите снова для продолжения работы"
        })},
        {"offline.banner.graceRemainingPrefix", pick({
            "离线宽限剩余 ", "離線寬限剩餘 ", "Offline grace: ", "オフライン猶予 残り ", "오프라인 유예 남음 ",
            "Hors ligne restant : ", "Offline-Frist noch ", "Gracia sin conexión: ", "Prazo offline restante: ", "Офлайн-запас: "
        })},
        {"offline.banner.graceRemainingSuffix", pick({
            " 天", " 天", " d", " 日", "일",
            " j", " T.", " d", " d", " дн."
        })}
    };
}

} // namespace LocaleMessages
