#include "standaloneapp_platform.h"
#include "standaloneapp.h"

#include <QGuiApplication>

#ifdef Q_OS_WIN
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

void setMacPlatformAppIcon(const QByteArray &)
{
}

void setProcessPlatformAppIdentity(const QString &appId,
                                   const QString &displayTitle)
{
    if (!displayTitle.trimmed().isEmpty()) {
        QGuiApplication::setApplicationDisplayName(displayTitle.trimmed());
    }
#ifdef Q_OS_LINUX
    QGuiApplication::setDesktopFileName(StandaloneApp::linuxDesktopId(appId));
#elif defined(Q_OS_WIN)
    const QString aumid = StandaloneApp::windowsAppUserModelId(appId);
    if (!aumid.isEmpty()) {
        if (HMODULE shell32 = LoadLibraryW(L"shell32.dll")) {
            using SetAumidFn = HRESULT (WINAPI *)(LPCWSTR);
            if (auto setAumid = reinterpret_cast<SetAumidFn>(
                    reinterpret_cast<void *>(GetProcAddress(shell32, "SetCurrentProcessExplicitAppUserModelID")))) {
                setAumid(reinterpret_cast<LPCWSTR>(aumid.utf16()));
            }
        }
    }
#else
    Q_UNUSED(appId);
#endif
}

void ensureCanonicalMacBundleRegistration(const QString &)
{
}

void configureMacStandaloneMultiWindowApp(const QString &,
                                          const QByteArray &,
                                          QObject *,
                                          std::function<void()>,
                                          std::function<void()>,
                                          std::function<void()>,
                                          std::function<void()>)
{
}
