cmake_minimum_required(VERSION 3.24)

if(APPLE AND NOT CMAKE_OSX_DEPLOYMENT_TARGET)
    set(CMAKE_OSX_DEPLOYMENT_TARGET "14.0" CACHE STRING "Minimum macOS deployment target (macOS 14 Sonoma)" FORCE)
endif()

project(MipoAi VERSION 4.5.1 LANGUAGES CXX)

option(MIPO_HARDENED_BUILD "Strip QML sources, symbols, debug paths, and build Rust host in release mode" ON)
option(MIPO_STORE_BUILD "Build for Microsoft Store / App Store without restricted proxy apps or external self-update" OFF)
set(MIPO_BUILD_TARGET "opensource-core" CACHE STRING "Build target: official-full or opensource-core")
set_property(CACHE MIPO_BUILD_TARGET PROPERTY STRINGS official-full opensource-core)
set(MIPO_EDITION "standard" CACHE STRING "Deprecated build edition alias: standard or offline (use MIPO_BUILD_TARGET)")
set_property(CACHE MIPO_EDITION PROPERTY STRINGS standard offline)
if(MIPO_EDITION STREQUAL "offline")
    message(DEPRECATION "MIPO_EDITION=offline is deprecated and will be removed in a future release; use -DMIPO_BUILD_TARGET=opensource-core instead.")
    set(MIPO_BUILD_TARGET "opensource-core")
endif()
if(NOT MIPO_BUILD_TARGET STREQUAL "official-full" AND NOT MIPO_BUILD_TARGET STREQUAL "opensource-core")
    message(FATAL_ERROR "Invalid MIPO_BUILD_TARGET='${MIPO_BUILD_TARGET}'. Expected 'official-full' or 'opensource-core'.")
endif()
if(MIPO_BUILD_TARGET STREQUAL "official-full")
    set(MIPO_OFFICIAL_FULL TRUE)
    set(MIPO_OPENSOURCE_CORE_ENABLED FALSE)
    set(MIPO_APP_IDENTIFIER "dev.mipo.core")
    set(MIPO_DAEMON_IDENTIFIER "dev.mipo.core.daemon")
    set(MIPO_MAIN_BUNDLE_ID "dev.mipo.core.memory")
else()
    set(MIPO_OFFICIAL_FULL FALSE)
    set(MIPO_OPENSOURCE_CORE_ENABLED TRUE)
    set(MIPO_APP_IDENTIFIER "dev.mipo.core")
    set(MIPO_DAEMON_IDENTIFIER "dev.mipo.core.daemon")
    set(MIPO_MAIN_BUNDLE_ID "dev.mipo.core.memory")
endif()

if(APPLE)
    enable_language(OBJCXX)
endif()

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)
set(CMAKE_AUTORCC ON)
set(CMAKE_AUTOUIC ON)

find_package(Qt6 6.6 REQUIRED COMPONENTS Core Gui Network Qml Quick QuickControls2 QuickDialogs2 Test Widgets)
find_package(Qt6 6.6 QUIET COMPONENTS WebView WebViewQuick)
qt_policy(SET QTP0001 NEW)
qt_policy(SET QTP0004 NEW)
find_program(RUSTUP_EXECUTABLE rustup)
find_program(CARGO_EXECUTABLE cargo REQUIRED)

set(RUST_MANIFEST "${CMAKE_CURRENT_SOURCE_DIR}/service/Cargo.toml")
set(RUST_TARGET_DIR "${CMAKE_CURRENT_BINARY_DIR}/rust")
set(MIPO_STORE_MANAGED_ENV)
if(MIPO_STORE_BUILD)
    set(MIPO_STORE_MANAGED_ENV "MIPO_STORE_MANAGED_UPDATES=1")
endif()
# Do NOT pass MACOSX_DEPLOYMENT_TARGET into Cargo: Rust 1.95.0 naturally targets macOS 11.0 (arm64) /
# 10.12 (x86_64) (both <= macOS 14.0 Sonoma) and overriding MACOSX_DEPLOYMENT_TARGET triggers a
# rustc 1.95 proc-macro metadata mismatch on zeroize_derive during clean builds.
set(MIPO_MACOSX_DEPLOYMENT_ENV)
if(MIPO_HARDENED_BUILD)
    set(MIPO_RUST_PROFILE_DIR "release")
    set(MIPO_RUST_PROFILE_ARGS --release)
    string(ASCII 31 MIPO_US)
    set(MIPO_RUST_ENCODED_FLAGS
        "--remap-path-prefix=$ENV{HOME}=/h${MIPO_US}--remap-path-prefix=${CMAKE_CURRENT_SOURCE_DIR}=/m")
else()
    set(MIPO_RUST_PROFILE_DIR "debug")
    set(MIPO_RUST_PROFILE_ARGS)
    set(MIPO_RUST_ENCODED_FLAGS "")
endif()
set(RUST_HOST_BINARY "${RUST_TARGET_DIR}/${MIPO_RUST_PROFILE_DIR}/mipo-ai-host")
set(MIPO_RUST_TARGET "" CACHE STRING "Optional Rust target triple for cross-platform packaging")
set(MIPO_RUST_TARGET_ARGS)
if(MIPO_RUST_TARGET)
    set(RUST_HOST_BINARY "${RUST_TARGET_DIR}/${MIPO_RUST_TARGET}/${MIPO_RUST_PROFILE_DIR}/mipo-ai-host")
    if(MIPO_RUST_TARGET MATCHES "windows")
        string(APPEND RUST_HOST_BINARY ".exe")
    endif()
    list(APPEND MIPO_RUST_TARGET_ARGS --target "${MIPO_RUST_TARGET}")
endif()
if(NOT MIPO_RUST_TARGET AND WIN32)
    string(APPEND RUST_HOST_BINARY ".exe")
endif()

set(MIPO_EXTERNAL_MEMORY_PROVIDER_MANIFEST "" CACHE FILEPATH "Optional Cargo.toml path for external memory intelligence provider")
set(MIPO_EXTERNAL_MEMORY_PROVIDER_BIN_NAME "" CACHE STRING "Optional binary name (without extension) for external memory intelligence provider")
set(MIPO_EXTERNAL_MEMORY_PROVIDER_SIGNED_MANIFEST "" CACHE FILEPATH "Optional signed manifest JSON path for external memory intelligence provider")

set(MIPO_RUST_FEATURE_ARGS)
if(MIPO_OPENSOURCE_CORE_ENABLED)
    list(APPEND MIPO_RUST_FEATURE_ARGS --no-default-features --features opensource-core)
    if(MIPO_EDITION STREQUAL "offline")
        list(APPEND MIPO_RUST_FEATURE_ARGS --features offline-edition)
    endif()
elseif(MIPO_EDITION STREQUAL "offline")
    list(APPEND MIPO_RUST_FEATURE_ARGS --features offline-edition)
endif()

# Generate a fresh per-build 256-bit mutual IPC pairing key (cached per build dir) shared
# exclusively between mipo-ai and mipo-ai-host to block host binary swapping.
set(MIPO_IPC_BUILD_KEY "" CACHE INTERNAL "Per-build 256-bit mutual IPC pairing key")
if(NOT MIPO_IPC_BUILD_KEY)
    string(RANDOM LENGTH 64 ALPHABET "0123456789abcdef" _mipo_gen_ipc_key)
    set(MIPO_IPC_BUILD_KEY "${_mipo_gen_ipc_key}" CACHE INTERNAL "Per-build 256-bit mutual IPC pairing key" FORCE)
endif()
set(_mipo_ipc_masked_elems "")
foreach(_i RANGE 0 31)
    math(EXPR _off "${_i} * 2")
    string(SUBSTRING "${MIPO_IPC_BUILD_KEY}" ${_off} 2 _hex_byte)
    math(EXPR _mask "(0x5A ^ ((${_i} * 29) & 0xFF)) & 0xFF")
    math(EXPR _masked "(0x${_hex_byte} ^ ${_mask}) & 0xFF")
    if(_i GREATER 0)
        string(APPEND _mipo_ipc_masked_elems ", ")
    endif()
    string(APPEND _mipo_ipc_masked_elems "${_masked}u")
endforeach()
set(MIPO_IPC_KEY_HEADER "${CMAKE_CURRENT_BINARY_DIR}/mipo_ipc_key.h")
file(WRITE "${MIPO_IPC_KEY_HEADER}"
    "#pragma once\n#include <cstdint>\nnamespace MipoIpcKey {\nstatic constexpr uint8_t kMasked[32] = { ${_mipo_ipc_masked_elems} };\ninline void unmask(uint8_t out[32]) {\n    for (int i = 0; i < 32; ++i) {\n        const uint8_t mask = static_cast<uint8_t>(0x5Au ^ ((i * 29) & 0xFF));\n        out[i] = static_cast<uint8_t>(kMasked[i] ^ mask);\n    }\n}\n}\n"
)

set(SIDECARS_MANIFEST "${CMAKE_CURRENT_SOURCE_DIR}/sidecars/Cargo.toml")
set(SIDECARS_TARGET_DIR "${CMAKE_CURRENT_BINARY_DIR}/sidecars")
set(SIDECARS_BIN_DIR "${SIDECARS_TARGET_DIR}/${MIPO_RUST_PROFILE_DIR}")
set(MIPO_SIDECAR_EXE_SUFFIX "")
if(MIPO_RUST_TARGET)
    set(SIDECARS_BIN_DIR "${SIDECARS_TARGET_DIR}/${MIPO_RUST_TARGET}/${MIPO_RUST_PROFILE_DIR}")
    if(MIPO_RUST_TARGET MATCHES "windows")
        set(MIPO_SIDECAR_EXE_SUFFIX ".exe")
    endif()
elseif(WIN32)
    set(MIPO_SIDECAR_EXE_SUFFIX ".exe")
endif()
set(MIPO_SIDECAR_NAMES
    mipo-sidecar-concat
    mipo-sidecar-devproxy
    mipo-sidecar-gcompute
    mipo-sidecar-openide
    mipo-sidecar-loadtest
    mipo-sidecar-sniffer
    mipo-sidecar-appguard
    mipo-sidecar-netcatty
    mipo-sidecar-remote
    mipo-sidecar-solidcraft
    mipo-sidecar-emulator
    mipo-sidecar-devstack
    mipo-sidecar-openstore
    mipo-sidecar-streamtv
)
set(MIPO_SIDECAR_BINARIES)
foreach(_sc_name IN LISTS MIPO_SIDECAR_NAMES)
    list(APPEND MIPO_SIDECAR_BINARIES "${SIDECARS_BIN_DIR}/${_sc_name}${MIPO_SIDECAR_EXE_SUFFIX}")
endforeach()

if(RUSTUP_EXECUTABLE)
    execute_process(
        COMMAND "${RUSTUP_EXECUTABLE}" which rustc --toolchain 1.95.0
        OUTPUT_VARIABLE RUSTC_195_EXECUTABLE
        OUTPUT_STRIP_TRAILING_WHITESPACE
        RESULT_VARIABLE RUSTC_195_LOOKUP_RESULT
    )
    if(NOT RUSTC_195_LOOKUP_RESULT EQUAL 0 OR NOT EXISTS "${RUSTC_195_EXECUTABLE}")
        message(FATAL_ERROR "The pinned Rust 1.95.0 toolchain is not installed")
    endif()
    add_custom_target(mipo-ai-host ALL
        COMMAND "${CMAKE_COMMAND}" -E env
            CARGO_TARGET_DIR=${RUST_TARGET_DIR}
            RUSTC=${RUSTC_195_EXECUTABLE}
            "CARGO_ENCODED_RUSTFLAGS=${MIPO_RUST_ENCODED_FLAGS}"
            "MIPO_IPC_BUILD_KEY=${MIPO_IPC_BUILD_KEY}"
            ${MIPO_STORE_MANAGED_ENV}
            ${MIPO_MACOSX_DEPLOYMENT_ENV}
            "${RUSTUP_EXECUTABLE}" run 1.95.0 cargo build --manifest-path "${RUST_MANIFEST}" ${MIPO_RUST_PROFILE_ARGS} ${MIPO_RUST_TARGET_ARGS} ${MIPO_RUST_FEATURE_ARGS}
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/service"
        COMMENT "Building the Rust memory host with Rust 1.95 (${MIPO_RUST_PROFILE_DIR}, target=${MIPO_BUILD_TARGET})"
        VERBATIM
    )
    if(EXISTS "${SIDECARS_MANIFEST}")
    add_custom_target(mipo-sidecars ALL
        COMMAND "${CMAKE_COMMAND}" -E env
            CARGO_TARGET_DIR=${SIDECARS_TARGET_DIR}
            RUSTC=${RUSTC_195_EXECUTABLE}
            "CARGO_ENCODED_RUSTFLAGS=${MIPO_RUST_ENCODED_FLAGS}"
            ${MIPO_MACOSX_DEPLOYMENT_ENV}
            "${RUSTUP_EXECUTABLE}" run 1.95.0 cargo build --workspace --manifest-path "${SIDECARS_MANIFEST}" ${MIPO_RUST_PROFILE_ARGS} ${MIPO_RUST_TARGET_ARGS}
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/sidecars"
        COMMENT "Building MAPS v4 Rust sub-app sidecars with Rust 1.95 (${MIPO_RUST_PROFILE_DIR})"
        VERBATIM
    )
    endif()
else()
    add_custom_target(mipo-ai-host ALL
        COMMAND "${CMAKE_COMMAND}" -E env
            CARGO_TARGET_DIR=${RUST_TARGET_DIR}
            "CARGO_ENCODED_RUSTFLAGS=${MIPO_RUST_ENCODED_FLAGS}"
            "MIPO_IPC_BUILD_KEY=${MIPO_IPC_BUILD_KEY}"
            ${MIPO_STORE_MANAGED_ENV}
            ${MIPO_MACOSX_DEPLOYMENT_ENV}
            "${CARGO_EXECUTABLE}" build --manifest-path "${RUST_MANIFEST}" ${MIPO_RUST_PROFILE_ARGS} ${MIPO_RUST_TARGET_ARGS} ${MIPO_RUST_FEATURE_ARGS}
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/service"
        COMMENT "Building the Rust memory host (${MIPO_RUST_PROFILE_DIR}, target=${MIPO_BUILD_TARGET})"
        VERBATIM
    )
    if(EXISTS "${SIDECARS_MANIFEST}")
    add_custom_target(mipo-sidecars ALL
        COMMAND "${CMAKE_COMMAND}" -E env
            CARGO_TARGET_DIR=${SIDECARS_TARGET_DIR}
            "CARGO_ENCODED_RUSTFLAGS=${MIPO_RUST_ENCODED_FLAGS}"
            ${MIPO_MACOSX_DEPLOYMENT_ENV}
            "${CARGO_EXECUTABLE}" build --workspace --manifest-path "${SIDECARS_MANIFEST}" ${MIPO_RUST_PROFILE_ARGS} ${MIPO_RUST_TARGET_ARGS}
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/sidecars"
        COMMENT "Building MAPS v4 Rust sub-app sidecars (${MIPO_RUST_PROFILE_DIR})"
        VERBATIM
    )
    endif()
endif()

set(MIPO_EXTERNAL_PROVIDER_ENABLED FALSE)
set(MIPO_EXTERNAL_PROVIDER_BINARY "")
if(MIPO_OFFICIAL_FULL
   AND MIPO_EXTERNAL_MEMORY_PROVIDER_MANIFEST
   AND MIPO_EXTERNAL_MEMORY_PROVIDER_BIN_NAME
   AND EXISTS "${MIPO_EXTERNAL_MEMORY_PROVIDER_MANIFEST}")
    set(MIPO_EXTERNAL_PROVIDER_ENABLED TRUE)
    set(MIPO_EXTERNAL_PROVIDER_TARGET_DIR "${CMAKE_CURRENT_BINARY_DIR}/external-provider")
    set(MIPO_EXTERNAL_PROVIDER_BIN_DIR "${MIPO_EXTERNAL_PROVIDER_TARGET_DIR}/${MIPO_RUST_PROFILE_DIR}")
    if(MIPO_RUST_TARGET)
        set(MIPO_EXTERNAL_PROVIDER_BIN_DIR "${MIPO_EXTERNAL_PROVIDER_TARGET_DIR}/${MIPO_RUST_TARGET}/${MIPO_RUST_PROFILE_DIR}")
    endif()
    set(MIPO_EXTERNAL_PROVIDER_BINARY "${MIPO_EXTERNAL_PROVIDER_BIN_DIR}/${MIPO_EXTERNAL_MEMORY_PROVIDER_BIN_NAME}${MIPO_SIDECAR_EXE_SUFFIX}")
    get_filename_component(MIPO_EXTERNAL_PROVIDER_WORK_DIR "${MIPO_EXTERNAL_MEMORY_PROVIDER_MANIFEST}" DIRECTORY)
    if(RUSTUP_EXECUTABLE)
        add_custom_target(mipo-external-memory-provider ALL
            COMMAND "${CMAKE_COMMAND}" -E env
                CARGO_TARGET_DIR=${MIPO_EXTERNAL_PROVIDER_TARGET_DIR}
                RUSTC=${RUSTC_195_EXECUTABLE}
                "CARGO_ENCODED_RUSTFLAGS=${MIPO_RUST_ENCODED_FLAGS}"
                ${MIPO_MACOSX_DEPLOYMENT_ENV}
                "${RUSTUP_EXECUTABLE}" run 1.95.0 cargo build --manifest-path "${MIPO_EXTERNAL_MEMORY_PROVIDER_MANIFEST}" ${MIPO_RUST_PROFILE_ARGS} ${MIPO_RUST_TARGET_ARGS}
            WORKING_DIRECTORY "${MIPO_EXTERNAL_PROVIDER_WORK_DIR}"
            COMMENT "Building external memory intelligence provider (${MIPO_RUST_PROFILE_DIR})"
            VERBATIM
        )
    else()
        add_custom_target(mipo-external-memory-provider ALL
            COMMAND "${CMAKE_COMMAND}" -E env
                CARGO_TARGET_DIR=${MIPO_EXTERNAL_PROVIDER_TARGET_DIR}
                "CARGO_ENCODED_RUSTFLAGS=${MIPO_RUST_ENCODED_FLAGS}"
                ${MIPO_MACOSX_DEPLOYMENT_ENV}
                "${CARGO_EXECUTABLE}" build --manifest-path "${MIPO_EXTERNAL_MEMORY_PROVIDER_MANIFEST}" ${MIPO_RUST_PROFILE_ARGS} ${MIPO_RUST_TARGET_ARGS}
            WORKING_DIRECTORY "${MIPO_EXTERNAL_PROVIDER_WORK_DIR}"
            COMMENT "Building external memory intelligence provider (${MIPO_RUST_PROFILE_DIR})"
            VERBATIM
        )
    endif()
endif()

# Shared MAPS v4 Platform Core library (linked by mipo-ai, mipo-app-runtime, and tests)
add_library(MipoPlatformCore STATIC
    app/capabilityregistry.cpp
    app/capabilityregistry.h
    app/appregistry.cpp
    app/appregistry.h
    app/appregistry_internal.h
    app/appregistry_helpers.cpp
    app/appregistry_models.cpp
    app/appregistry_packages.cpp
    app/appregistry_permissions.cpp
    app/appregistry_standalone.cpp
    app/appregistry_workspace.cpp
    app/sidecarmanager.cpp
    app/sidecarmanager.h
    app/openidewindowmanager.cpp
    app/openidewindowmanager.h
    app/standaloneapp.cpp
    app/standaloneapp_internal.h
    app/standaloneapp_shortcuts.cpp
    app/standaloneapp.h
    app/standaloneapp_platform.h
    app/autostart.cpp
    app/autostart.h
)
target_include_directories(MipoPlatformCore PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}/app")
target_compile_definitions(MipoPlatformCore PUBLIC MIPO_ENABLE_RUNTIME_CONTROLLERS=1)
target_link_libraries(MipoPlatformCore PUBLIC
    Qt6::Core
    Qt6::Gui
    Qt6::Network
    Qt6::Widgets
)
if(APPLE)
    target_sources(MipoPlatformCore PRIVATE app/accessibility.mm)
    target_link_libraries(MipoPlatformCore PUBLIC "-framework AppKit" "-framework ApplicationServices")
else()
    target_sources(MipoPlatformCore PRIVATE app/accessibility.cpp)
endif()
if(WIN32)
    target_compile_definitions(MipoPlatformCore PUBLIC
        WINVER=0x0A00
        _WIN32_WINNT=0x0A00
        NTDDI_VERSION=0x0A000006
    )
    target_link_libraries(MipoPlatformCore PUBLIC user32 gdi32 dwmapi ole32 shell32 uuid)
endif()
target_compile_definitions(MipoPlatformCore PUBLIC
    MIPO_APP_IDENTIFIER="${MIPO_APP_IDENTIFIER}"
    MIPO_DAEMON_IDENTIFIER="${MIPO_DAEMON_IDENTIFIER}"
)
if(MIPO_OPENSOURCE_CORE_ENABLED)
    target_compile_definitions(MipoPlatformCore PUBLIC MIPO_OPENSOURCE_CORE=1)
endif()
if(MIPO_EDITION STREQUAL "offline")
    target_compile_definitions(MipoPlatformCore PUBLIC MIPO_OFFLINE_EDITION=1)
endif()
if(MIPO_STORE_BUILD)
    target_compile_definitions(MipoPlatformCore PUBLIC MIPO_STORE_BUILD=1)
endif()
if(MIPO_HARDENED_BUILD)
    target_compile_definitions(MipoPlatformCore PUBLIC MIPO_HARDENED_BUILD=1)
    if(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
        target_compile_options(MipoPlatformCore PRIVATE
            -fvisibility=hidden
            -fvisibility-inlines-hidden
            "-ffile-prefix-map=${CMAKE_SOURCE_DIR}=/m"
            "-ffile-prefix-map=${CMAKE_BINARY_DIR}=/b"
        )
    endif()
else()
    target_compile_definitions(MipoPlatformCore PUBLIC
        MIPO_OFFICIAL_APPS_SOURCE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/apps"
        MIPO_SIDECARS_BUILD_DIR="${SIDECARS_BIN_DIR}"
    )
endif()

# Shared UI & Viewport primitives linked by both mipo-ai and mipo-app-runtime
add_library(MipoPlatformUi STATIC
    app/browserhelper.h
    app/iconprovider.cpp
    app/iconprovider.h
    app/cadviewport.cpp
    app/cadviewport_internal.h
    app/cadviewport_render.cpp
    app/cadviewport.h
    app/theme.cpp
    app/theme.h
    app/localemanager.cpp
    app/localemanager.h
    app/localemessages.cpp
    app/localemessages.h
    app/windowcontroller.cpp
    app/windowcontroller.h
    app/windowcontroller_platform.h
    app/nativewebview.cpp
    app/nativewebview.h
    app/terminalcanvas.cpp
    app/terminalcanvas.h
)
target_link_libraries(MipoPlatformUi PUBLIC
    MipoPlatformCore
    Qt6::Qml
    Qt6::Quick
    Qt6::QuickControls2
    Qt6::QuickDialogs2
)
if(APPLE)
    target_sources(MipoPlatformUi PRIVATE app/browserhelper.mm app/standaloneapp_mac.mm app/windowcontroller_mac.mm)
    target_link_libraries(MipoPlatformUi PUBLIC "-framework WebKit")
else()
    target_sources(MipoPlatformUi PRIVATE app/browserhelper.cpp app/standaloneapp_platform.cpp app/windowcontroller_platform.cpp)
    if(UNIX)
        target_sources(MipoPlatformUi PRIVATE app/nativewebview_linux.cpp)
        target_link_libraries(MipoPlatformUi PUBLIC ${CMAKE_DL_LIBS})
    endif()
endif()
if(WIN32)
    target_sources(MipoPlatformUi PRIVATE app/nativewebview_win.cpp)
    target_include_directories(MipoPlatformUi PRIVATE third_party/webview2)
endif()
if(TARGET Qt6::WebView)
    target_link_libraries(MipoPlatformUi PUBLIC Qt6::WebView)
    if(TARGET Qt6::WebViewQuick)
        target_link_libraries(MipoPlatformUi PUBLIC Qt6::WebViewQuick)
    endif()
    target_compile_definitions(MipoPlatformUi PUBLIC MIPO_HAVE_QT_WEBVIEW=1)
endif()
if(MIPO_HARDENED_BUILD)
    target_compile_definitions(MipoPlatformUi PRIVATE MIPO_HOST_BINARY_PATH="mipo-ai-host")
    if(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
        target_compile_options(MipoPlatformUi PRIVATE
            -fvisibility=hidden
            -fvisibility-inlines-hidden
            "-ffile-prefix-map=${CMAKE_SOURCE_DIR}=/m"
            "-ffile-prefix-map=${CMAKE_BINARY_DIR}=/b"
        )
    endif()
else()
    target_compile_definitions(MipoPlatformUi PRIVATE MIPO_HOST_BINARY_PATH="${RUST_HOST_BINARY}")
endif()

# MAPS v4 Main Platform executable: ZERO official sub-app QML compiled into QRC (all QML apps load
# dynamically from external MAPS v4 app directories on disk).
qt_add_executable(mipo-ai
    app/main.cpp
    app/memorybridge.cpp
    app/memorybridge.h
    app/graphview.cpp
    app/graphview_internal.h
    app/graphview_nodes.cpp
    app/graphview_render.cpp
    app/graphview.h
)

if(APPLE)
    target_sources(mipo-ai PRIVATE assets/mipo-ai.icns)
    set_source_files_properties(assets/mipo-ai.icns PROPERTIES
        MACOSX_PACKAGE_LOCATION Resources
    )
endif()

if(WIN32)
    configure_file(app/mipo-ai.rc "${CMAKE_CURRENT_BINARY_DIR}/mipo-ai.rc" @ONLY)
    target_sources(mipo-ai PRIVATE "${CMAKE_CURRENT_BINARY_DIR}/mipo-ai.rc")
endif()

    if(MIPO_EDITION STREQUAL "offline")
        set(MIPO_BUNDLE_DISPLAY_NAME "MIPO HUB Offline")
    elseif(MIPO_OPENSOURCE_CORE_ENABLED)
        set(MIPO_BUNDLE_DISPLAY_NAME "MIPO HUB Core")
    else()
        set(MIPO_BUNDLE_DISPLAY_NAME "MIPO HUB")
    endif()

set_target_properties(mipo-ai PROPERTIES
    MACOSX_BUNDLE TRUE
    MACOSX_BUNDLE_INFO_PLIST "${CMAKE_CURRENT_SOURCE_DIR}/packaging/MacOSXBundleInfo.plist.in"
    MACOSX_BUNDLE_GUI_IDENTIFIER "${MIPO_MAIN_BUNDLE_ID}"
    MACOSX_BUNDLE_BUNDLE_NAME "${MIPO_BUNDLE_DISPLAY_NAME}"
    MACOSX_BUNDLE_ICON_FILE "mipo-ai.icns"
    MACOSX_BUNDLE_SHORT_VERSION_STRING "${PROJECT_VERSION}"
    MACOSX_BUNDLE_BUNDLE_VERSION "${PROJECT_VERSION}"
    WIN32_EXECUTABLE TRUE
)

if(APPLE)
    # macdeployqt deploys frameworks beside the executable. Use that RPATH in
    # the build tree too, so CMake's later install step doesn't try to remove a
    # Homebrew build RPATH that macdeployqt has already rewritten.
    set_target_properties(mipo-ai PROPERTIES
        INSTALL_RPATH "@executable_path/../Frameworks"
        BUILD_WITH_INSTALL_RPATH TRUE
    )
endif()


set(MIPO_QML_DISCARD_OPT)
if(MIPO_HARDENED_BUILD)
    set(MIPO_QML_DISCARD_OPT DISCARD_QML_CONTENTS)
endif()

set(MIPO_OPEN_QML_FILES
        qml/Main.qml
        qml/MainHelpers.js
        qml/MainBridgeConnections.qml
        qml/GraphData.js
        qml/GraphLoad.js
        qml/MemoryState.js
        qml/PagedRequests.js
        qml/MemoryFiltering.js
        qml/RecordQueries.js
        qml/AgentMeta.js
        qml/Icon.qml
        qml/MipoLogoTile.qml
        qml/MipoBadge.qml
        qml/MipoCard.qml
        qml/MipoButton.qml
        qml/MipoIconTabStrip.qml
        qml/MipoIconButton.qml
        qml/MipoTextField.qml
        qml/MipoTextArea.qml
        qml/MipoComboBox.qml
        qml/MipoCheckBox.qml
        qml/MipoToolTipHost.qml
        qml/MipoSwitch.qml
        qml/MipoLoadingOverlay.qml
        qml/MipoLoadingIndicator.qml
        qml/PageLoadState.js
        qml/PlatformHomePage.qml
        qml/PlatformNavRail.qml
        qml/RefreshButton.qml
        qml/RefreshFeedback.qml
        qml/AppLauncherPopup.qml
        qml/SkillMarketPage.qml
        qml/EmbeddedAppWorkspace.qml
        qml/OpenIdeHost.qml
        qml/OpenIdeWindow.qml
        qml/AppViewLoader.qml
        qml/McpActivityPanel.qml
        qml/AiOperationZone.qml
        qml/WorkspacePages.qml
        qml/AppSidebar.qml
        qml/SectionSubTabBar.qml
        qml/MemoryOverviewPage.qml
        qml/MemoryDayPage.qml
        qml/MemoryGraphPage.qml
        qml/MemoryRecordsPage.qml
        qml/MemoryReviewPage.qml
        qml/MemoryIntelWorkbenchTab.qml
        qml/MemoryConsolidationTab.qml
        qml/MemoryConflictTab.qml
        qml/MemoryRecallTab.qml
        qml/MemoryEngineLicenseTab.qml
        qml/MemoryTranslatePage.qml
        qml/MemoryTransferPage.qml
        qml/MemoryRelationPanel.qml
        qml/AdvancedSearchPanel.qml
        qml/MemorySkillsPage.qml
        qml/TaskCenterPage.qml
        qml/DevBranchRadarPage.qml
        qml/DevWorkSummaryPage.qml
        qml/AgentCenterPage.qml
        qml/NotificationDrawer.qml
        qml/UpdateAvatarToast.qml
        qml/BeginnerGuideOverlay.qml
        qml/AccountMenu.qml
        qml/MemoryEditor.qml
        qml/MemoryHistoryDialog.qml
        qml/TaskEditor.qml
        qml/SkillEditor.qml
        qml/SkillAttachmentsDialog.qml
        qml/TopNavButton.qml
        qml/WindowChrome.qml
        qml/SettingsPage.qml
        qml/AppMarketPage.qml
        qml/AppMarketCatalogTab.qml
        qml/AppMarketInstalledTab.qml
        qml/AppMarketDialogs.qml
        qml/AppInstallQueue.js
        qml/AppInstallQueuePanel.qml
        qml/AccountEntryPage.qml
        qml/SettingsVaultSyncCard.qml
        qml/SyncActionDialog.qml
        qml/ManualPaymentRequestPanel.qml
        qml/LocaleStrings.js
        qml/McpConnectionActions.qml
        qml/McpConnectionHelpers.js
        qml/McpDetectedAgentsDialog.qml
        qml/SettingsLocalAppsCard.qml
        qml/SettingsLicenseCard.qml
        qml/SettingsServerOfflineCard.qml
        qml/SettingsFeedbackCard.qml
        qml/SettingsAboutCard.qml
        qml/PluginCenterPage.qml
        qml/PluginCreatorDialog.qml
        qml/MipoLegalDialog.qml
        qml/AgentOverviewTab.qml
        qml/AgentConnectedTab.qml
        qml/AgentModelsTab.qml
        qml/AgentMcpTab.qml
        qml/AgentPermissionsTab.qml
        qml/AgentRulesTab.qml
        qml/AgentLogsTab.qml
        qml/AiZoneHelpers.js
        qml/AiZoneWorkspaceTab.qml
        qml/AiZoneSandboxTab.qml
        qml/AiZoneActivityTab.qml
        qml/EmbeddedNativeAppPanel.qml
        qml/MainReplyHandler.js
        qml/MainActions.js
        qml/MainSession.js
        qml/MainWorkspaceHost.qml
        qml/MainCloseDialog.qml
        qml/MainResizeHandles.qml
        qml/MemoryGraphHeader.qml
        qml/MemoryGraphSettingsPopover.qml
        qml/MemoryGraphStatsPanel.qml
        qml/MemoryGraphOverlays.qml
        qml/MemoryGraphDetailDrawer.qml
        qml/SkillMarketDialogs.qml
        qml/SkillMarketInstalledTab.qml
        qml/SkillMarketCatalogTab.qml
        qml/SkillMarketBuiltinTab.qml
        qml/SkillMarketAssemblerTab.qml
        qml/StandaloneShortcutPopup.qml
        qml/WindowDragArea.qml
        qml/WindowTrafficLights.qml
        qml/WindowCaptionButtons.qml
)
set(MIPO_CLOSED_QML_FILES)
set(MIPO_MODULE_QML_FILES ${MIPO_OPEN_QML_FILES})
if(MIPO_OFFICIAL_FULL)
    list(APPEND MIPO_MODULE_QML_FILES ${MIPO_CLOSED_QML_FILES})
endif()

# Pure MAPS v3 Main Platform QML module: ZERO official sub-apps compiled into mipo-ai.
qt_add_qml_module(mipo-ai
    URI MipoAi
    VERSION 1.0
    ${MIPO_QML_DISCARD_OPT}
    QML_FILES
        ${MIPO_MODULE_QML_FILES}
    RESOURCES
        qml/assets/icons/back.svg
        qml/assets/icons/forward.svg
        qml/assets/icons/search.svg
        qml/assets/icons/chart.svg
        qml/assets/icons/folder.svg
        qml/assets/icons/history.svg
        qml/assets/icons/bolt.svg
        qml/assets/icons/toolbox.svg
        qml/assets/icons/reader.svg
        qml/assets/icons/agent.svg
        qml/assets/icons/user.svg
        qml/assets/icons/settings.svg
        qml/assets/icons/fullscreen.svg
        qml/assets/icons/plus.svg
        qml/assets/icons/minus.svg
        qml/assets/icons/chevron-right.svg
        qml/assets/icons/warning.svg
        qml/assets/icons/shield.svg
        qml/assets/icons/sync.svg
        qml/assets/icons/bell.svg
        qml/assets/icons/window.svg
        qml/assets/icons/database.svg
        qml/assets/icons/checkbox.svg
        qml/assets/icons/layers.svg
        qml/assets/icons/evidence.svg
        qml/assets/icons/target.svg
        qml/assets/icons/cube.svg
        qml/assets/icons/sparkles.svg
        qml/assets/icons/star.svg
        qml/assets/icons/stop.svg
        qml/assets/icons/trash.svg
        qml/assets/icons/download.svg
        qml/assets/icons/lock.svg
        qml/assets/icons/globe.svg
        qml/assets/icons/graph.svg
        qml/assets/icons/grid.svg
        qml/assets/icons/calendar.svg
        qml/assets/icons/list.svg
        qml/assets/icons/bulb.svg
        qml/assets/icons/translate.svg
        qml/assets/icons/key.svg
        qml/assets/icons/win-minimize.svg
        qml/assets/icons/win-maximize.svg
        qml/assets/icons/win-restore.svg
        qml/assets/icons/win-close.svg
        qml/assets/window/mac-close.svg
        qml/assets/window/mac-minimize.svg
        qml/assets/window/mac-fullscreen.svg
        qml/assets/window/mac-fullscreen-exit.svg
        qml/assets/window/mac-zoom.svg
        qml/assets/mipo-mark-inverse.svg
)

set(MIPO_I18N_BUNDLE_FILES
    i18n/zh-TW.json
    i18n/en-US.json
    i18n/ja.json
    i18n/ko.json
    i18n/fr.json
    i18n/de.json
    i18n/es.json
    i18n/pt-BR.json
    i18n/ru.json
)

qt_add_resources(mipo-ai mipo_i18n_bundles
    PREFIX "/mipo/i18n"
    BASE i18n
    FILES ${MIPO_I18N_BUNDLE_FILES}
)

qt_add_resources(mipo-ai mipo_tray_icon
    PREFIX "/qt/qml/MipoAi/assets"
    BASE assets
    FILES assets/mipo-ai.png assets/mipo-logo.png assets/mipo-win-icon.png assets/mipo-ai.ico
)

target_link_libraries(mipo-ai PRIVATE
    MipoPlatformUi
)

if(APPLE AND NOT CMAKE_CROSSCOMPILING)
    # macdeployqt handles the macOS bundle layout and QML import tree. Running
    # it after linking ensures both local launches and CPack use the same
    # self-contained app bundle instead of relying on Homebrew/Qt install paths.
    find_program(MIPO_MACDEPLOYQT_EXECUTABLE macdeployqt
        HINTS "${Qt6_DIR}/../../../bin"
        REQUIRED
    )
    find_program(MIPO_CODESIGN_EXECUTABLE codesign REQUIRED)
    find_program(MIPO_STRIP_EXECUTABLE strip)
    if(NOT EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/apps/mipo.browser" OR NOT TARGET mipo-sidecars)
        set(MIPO_OFFICIAL_APPS_STEP
            COMMAND "${CMAKE_COMMAND}" -E rm -rf
                "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/official-apps"
                "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/sidecars"
            COMMAND "${CMAKE_COMMAND}" -E copy_if_different
                "$<TARGET_FILE:mipo-app-runtime>"
                "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/MacOS/mipo-app-runtime"
        )
    else()
        set(MIPO_OFFICIAL_APPS_STEP
            COMMAND "${CMAKE_COMMAND}" -E rm -rf
                "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/official-apps"
                "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/sidecars"
            COMMAND "${CMAKE_COMMAND}"
                "-DSRC_DIR=${CMAKE_CURRENT_SOURCE_DIR}/apps"
                "-DDST_DIR=$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/official-apps"
                -P "${CMAKE_CURRENT_SOURCE_DIR}/packaging/copy-official-apps.cmake"
            COMMAND "${CMAKE_COMMAND}" -E make_directory
                "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/sidecars"
            COMMAND "${CMAKE_COMMAND}" -E copy_if_different
                ${MIPO_SIDECAR_BINARIES}
                "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/sidecars/"
            COMMAND "${CMAKE_COMMAND}" -E copy_if_different
                "$<TARGET_FILE:mipo-app-runtime>"
                "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/MacOS/mipo-app-runtime"
        )
    endif()
    set(MIPO_BUILTIN_PLUGINS_STEP
        COMMAND "${CMAKE_COMMAND}" -E rm -rf
            "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/plugins"
    )
    if(EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/plugins")
        set(MIPO_BUILTIN_PLUGINS_STEP
            COMMAND "${CMAKE_COMMAND}" -E rm -rf
                "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/plugins"
            COMMAND "${CMAKE_COMMAND}" -E copy_directory
                "${CMAKE_CURRENT_SOURCE_DIR}/plugins"
                "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/plugins"
        )
    endif()
    set(MIPO_EXTERNAL_PROVIDER_STEP
        COMMAND "${CMAKE_COMMAND}" -E rm -rf
            "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/providers"
    )
    if(MIPO_EXTERNAL_PROVIDER_ENABLED)
        set(MIPO_BUILTIN_PLUGINS_STEP
        COMMAND "${CMAKE_COMMAND}" -E rm -rf
            "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/plugins"
    )
    if(EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/plugins")
        set(MIPO_BUILTIN_PLUGINS_STEP
            COMMAND "${CMAKE_COMMAND}" -E rm -rf
                "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/plugins"
            COMMAND "${CMAKE_COMMAND}" -E copy_directory
                "${CMAKE_CURRENT_SOURCE_DIR}/plugins"
                "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/plugins"
        )
    endif()
    set(MIPO_EXTERNAL_PROVIDER_STEP
            COMMAND "${CMAKE_COMMAND}" -E rm -rf
                "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/providers"
            COMMAND "${CMAKE_COMMAND}" -E make_directory
                "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/providers"
            COMMAND "${CMAKE_COMMAND}" -E copy_if_different
                "${MIPO_EXTERNAL_PROVIDER_BINARY}"
                "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/providers/"
        )
        if(MIPO_EXTERNAL_MEMORY_PROVIDER_SIGNED_MANIFEST AND EXISTS "${MIPO_EXTERNAL_MEMORY_PROVIDER_SIGNED_MANIFEST}")
            list(APPEND MIPO_EXTERNAL_PROVIDER_STEP
                COMMAND "${CMAKE_COMMAND}" -E copy_if_different
                    "${MIPO_EXTERNAL_MEMORY_PROVIDER_SIGNED_MANIFEST}"
                    "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/providers/provider-manifest.json"
            )
        endif()
    endif()
    set(MIPO_STRIP_STEP)
    if(MIPO_HARDENED_BUILD AND MIPO_STRIP_EXECUTABLE)
        set(MIPO_STRIP_STEP
            COMMAND "${MIPO_STRIP_EXECUTABLE}" -x "$<TARGET_FILE:mipo-ai>"
            COMMAND "${MIPO_STRIP_EXECUTABLE}" -x "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/MacOS/mipo-app-runtime"
        )
    endif()
    set(MIPO_WEBVIEW_QMLSCAN_ARGS)
    if(TARGET Qt6::WebView)
        set(MIPO_WEBVIEW_QMLSCAN_DIR "${CMAKE_CURRENT_BINARY_DIR}/webview-qml-scan")
        file(MAKE_DIRECTORY "${MIPO_WEBVIEW_QMLSCAN_DIR}")
        file(WRITE "${MIPO_WEBVIEW_QMLSCAN_DIR}/WebViewImportProbe.qml"
            "import QtQuick 6.8\nimport QtWebView\nWebView {}\n"
        )
        list(APPEND MIPO_WEBVIEW_QMLSCAN_ARGS "-qmldir=${MIPO_WEBVIEW_QMLSCAN_DIR}")
    endif()
    set(MIPO_APPS_QMLDIR_ARG)
    if(EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/apps")
        set(MIPO_APPS_QMLDIR_ARG "-qmldir=${CMAKE_CURRENT_SOURCE_DIR}/apps")
    endif()
    add_custom_command(TARGET mipo-ai POST_BUILD
        COMMAND "${CMAKE_COMMAND}" -E rm -rf
            "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Frameworks"
            "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/PlugIns"
            "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/qml"
            "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/qt.conf"
        COMMAND "${MIPO_MACDEPLOYQT_EXECUTABLE}"
            "$<TARGET_BUNDLE_DIR:mipo-ai>"
            "-qmldir=${CMAKE_CURRENT_SOURCE_DIR}/qml"
            ${MIPO_APPS_QMLDIR_ARG}
            ${MIPO_WEBVIEW_QMLSCAN_ARGS}
        COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${CMAKE_CURRENT_SOURCE_DIR}/packaging/macos-qt.conf"
            "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/qt.conf"
        ${MIPO_OFFICIAL_APPS_STEP}
        ${MIPO_BUILTIN_PLUGINS_STEP}
        ${MIPO_EXTERNAL_PROVIDER_STEP}
        COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${RUST_HOST_BINARY}"
            "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/mipo-ai-host"
        COMMAND "${CMAKE_COMMAND}"
            "-DBUNDLE_DIR=$<TARGET_BUNDLE_DIR:mipo-ai>"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/packaging/macos-finalize-webview.cmake"
        ${MIPO_STRIP_STEP}
        # Ad-hoc signing restores local launchability after framework deployment;
        # it is not a publisher signature for distributing the app.
        COMMAND "${MIPO_CODESIGN_EXECUTABLE}"
            --force --deep --sign - --timestamp=none
            "$<TARGET_BUNDLE_DIR:mipo-ai>"
        COMMENT "Deploying Qt frameworks and QML modules into the MIPO app bundle"
        VERBATIM
    )
elseif((WIN32 AND NOT CMAKE_CROSSCOMPILING) OR (UNIX AND NOT APPLE AND NOT ANDROID))
    # On Windows and Linux, deploy the QML imports and shared Qt runtime into
    # the staged install tree that CPack archives.
    qt_generate_deploy_qml_app_script(
        TARGET mipo-ai
        OUTPUT_SCRIPT MIPO_QML_DEPLOY_SCRIPT
    )
    install(SCRIPT "${MIPO_QML_DEPLOY_SCRIPT}")
    if(MIPO_HARDENED_BUILD AND CMAKE_STRIP)
        add_custom_command(TARGET mipo-ai POST_BUILD
            COMMAND "${CMAKE_STRIP}" -s "$<TARGET_FILE:mipo-ai>"
            VERBATIM
        )
    endif()
endif()

if(MIPO_STORE_BUILD)
    target_compile_definitions(mipo-ai PRIVATE MIPO_STORE_BUILD=1)
endif()
if(MIPO_HARDENED_BUILD)
    target_compile_definitions(mipo-ai PRIVATE
        MIPO_HARDENED_BUILD=1
        QT_NO_QML_DEBUGGER
        MIPO_HOST_BINARY_PATH="mipo-ai-host"
    )
    if(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
        target_compile_options(mipo-ai PRIVATE
            -fvisibility=hidden
            -fvisibility-inlines-hidden
            "-ffile-prefix-map=${CMAKE_SOURCE_DIR}=/m"
            "-ffile-prefix-map=${CMAKE_BINARY_DIR}=/b"
        )
        if(UNIX AND NOT APPLE)
            target_link_options(mipo-ai PRIVATE -Wl,-z,relro,-z,now)
        endif()
    endif()
else()
    target_compile_definitions(mipo-ai PRIVATE
        MIPO_HOST_BINARY_PATH="${RUST_HOST_BINARY}"
        MIPO_OFFICIAL_APPS_SOURCE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/apps"
    )
endif()
target_include_directories(mipo-ai PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
set_source_files_properties(app/main.cpp PROPERTIES
    COMPILE_DEFINITIONS "MIPO_PLATFORM_VERSION=\"${PROJECT_VERSION}\""
)
target_compile_definitions(mipo-ai PRIVATE MIPO_ENABLE_RUNTIME_CONTROLLERS=1)

# Independent MAPS v4 Sub-App Runtime Executable (runs every QML/Web app in its own OS process)
set(MIPO_SDK_CPP_DIR "${CMAKE_CURRENT_SOURCE_DIR}/apps/_devkit/sdk/cpp")
qt_add_executable(mipo-app-runtime
    runtime/main.cpp
    runtime/RuntimeSdkBridge.h
    "${MIPO_SDK_CPP_DIR}/mipo_sdk_client.h"
    "${MIPO_SDK_CPP_DIR}/mipo_sdk_client.cpp"
)
if(APPLE)
    set_target_properties(mipo-app-runtime PROPERTIES
        INSTALL_RPATH "@executable_path/../Frameworks"
        BUILD_WITH_INSTALL_RPATH TRUE
    )
endif()
if(WIN32)
    configure_file(app/mipo-app-runtime.rc "${CMAKE_CURRENT_BINARY_DIR}/mipo-app-runtime.rc" @ONLY)
    set_target_properties(mipo-app-runtime PROPERTIES WIN32_EXECUTABLE TRUE)
    target_sources(mipo-app-runtime PRIVATE "${CMAKE_CURRENT_BINARY_DIR}/mipo-app-runtime.rc")
endif()
set_source_files_properties(runtime/RuntimeWindow.qml PROPERTIES QT_RESOURCE_ALIAS "RuntimeWindow.qml")
set_source_files_properties(qml/OpenIdeWindow.qml PROPERTIES QT_RESOURCE_ALIAS "OpenIdeWindow.qml")
qt_add_qml_module(mipo-app-runtime
    URI MipoRuntime
    VERSION 1.0
    ${MIPO_QML_DISCARD_OPT}
    QML_FILES
        runtime/RuntimeWindow.qml
        qml/OpenIdeWindow.qml
)
qt_add_resources(mipo-app-runtime mipo_runtime_i18n_bundles
    PREFIX "/mipo/i18n"
    BASE i18n
    FILES ${MIPO_I18N_BUNDLE_FILES}
)
target_include_directories(mipo-app-runtime PRIVATE runtime "${MIPO_SDK_CPP_DIR}")
target_compile_definitions(mipo-app-runtime PRIVATE
    MIPO_PLATFORM_VERSION="${PROJECT_VERSION}"
)
if(MIPO_HARDENED_BUILD)
    target_compile_definitions(mipo-app-runtime PRIVATE
        QT_NO_QML_DEBUGGER
        MIPO_HOST_BINARY_PATH="mipo-ai-host"
    )
    if(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
        target_compile_options(mipo-app-runtime PRIVATE
            -fvisibility=hidden
            -fvisibility-inlines-hidden
            "-ffile-prefix-map=${CMAKE_SOURCE_DIR}=/m"
            "-ffile-prefix-map=${CMAKE_BINARY_DIR}=/b"
        )
        if(UNIX AND NOT APPLE)
            target_link_options(mipo-app-runtime PRIVATE -Wl,-z,relro,-z,now)
        endif()
    endif()
    if(NOT APPLE AND CMAKE_STRIP)
        add_custom_command(TARGET mipo-app-runtime POST_BUILD
            COMMAND "${CMAKE_STRIP}" -s "$<TARGET_FILE:mipo-app-runtime>"
            VERBATIM
        )
    endif()
else()
    target_compile_definitions(mipo-app-runtime PRIVATE MIPO_HOST_BINARY_PATH="${RUST_HOST_BINARY}")
endif()
target_link_libraries(mipo-app-runtime PRIVATE MipoPlatformUi)

add_dependencies(mipo-ai mipo-ai-host mipo-app-runtime)
if(TARGET mipo-sidecars)
    add_dependencies(mipo-ai mipo-sidecars)
endif()
if(TARGET mipo-external-memory-provider)
    add_dependencies(mipo-ai mipo-external-memory-provider)
endif()
if(APPLE AND NOT MIPO_SKIP_MACDEPLOYQT)
    # Keep bundled Rust host, sidecars, and sub-app runtime in sync on Rust-only incremental
    # rebuilds even when mipo-ai C++ objects do not need re-linking.
    set(MIPO_BUNDLE_SYNC_DEPS mipo-ai mipo-ai-host mipo-app-runtime)
    if(TARGET mipo-sidecars)
        list(APPEND MIPO_BUNDLE_SYNC_DEPS mipo-sidecars)
    endif()
    if(TARGET mipo-external-memory-provider)
        list(APPEND MIPO_BUNDLE_SYNC_DEPS mipo-external-memory-provider)
    endif()
    add_custom_target(mipo-ai-bundle-sync ALL
        COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            "${RUST_HOST_BINARY}"
            "$<TARGET_BUNDLE_DIR:mipo-ai>/Contents/Resources/mipo-ai-host"
        ${MIPO_OFFICIAL_APPS_STEP}
        ${MIPO_BUILTIN_PLUGINS_STEP}
        ${MIPO_EXTERNAL_PROVIDER_STEP}
        COMMAND "${MIPO_CODESIGN_EXECUTABLE}"
            --force --deep --sign - --timestamp=none
            "$<TARGET_BUNDLE_DIR:mipo-ai>"
        DEPENDS ${MIPO_BUNDLE_SYNC_DEPS}
        COMMENT "Syncing Rust host, sidecars, and runtime into MIPO app bundle"
        VERBATIM
    )
endif()

qt_add_executable(mipo-ai-qt-test
    tests/graphview_test.cpp
    app/graphview.cpp
    app/graphview_internal.h
    app/graphview_nodes.cpp
    app/graphview_render.cpp
    app/graphview.h
    app/theme.cpp
    app/theme.h
    app/accessibility.cpp
    app/accessibility.h
)
target_include_directories(mipo-ai-qt-test PRIVATE app)
target_link_libraries(mipo-ai-qt-test PRIVATE
    Qt6::Gui
    Qt6::Qml
    Qt6::Quick
    Qt6::Test
)
target_compile_definitions(mipo-ai-qt-test PRIVATE
    MIPO_GRAPH_DATA_SOURCE_PATH="${CMAKE_CURRENT_SOURCE_DIR}/qml/GraphData.js"
    MIPO_GRAPH_LOAD_SOURCE_PATH="${CMAKE_CURRENT_SOURCE_DIR}/qml/GraphLoad.js"
)

include(CTest)
enable_testing()

find_package(Qt6 QUIET COMPONENTS QuickTest)
if(TARGET Qt6::QuickTest)
    qt_add_executable(mipo-ai-ui-test tests/qmltests.cpp)
    target_link_libraries(mipo-ai-ui-test PRIVATE Qt6::QuickTest Qt6::QuickControls2)
    qt_add_resources(mipo-ai-ui-test "mipo_test_controls"
        PREFIX "/mipo-test/imports/MipoAi"
        BASE "qml"
        FILES
            qml/Icon.qml
            qml/MipoLogoTile.qml
            qml/MipoButton.qml
            qml/MipoIconTabStrip.qml
            qml/MipoComboBox.qml
            qml/MipoLoadingIndicator.qml
    )
    qt_add_resources(mipo-ai-ui-test "mipo_test_module"
        PREFIX "/mipo-test/imports"
        BASE "tests/qml/imports"
        FILES tests/qml/imports/MipoAi/qmldir
    )
    qt_add_resources(mipo-ai-ui-test "mipo_test_logo"
        PREFIX "/qt/qml/MipoAi/assets"
        BASE assets
        FILES assets/mipo-logo.png
    )
    file(GLOB MIPO_TEST_ICONS CONFIGURE_DEPENDS RELATIVE "${CMAKE_CURRENT_SOURCE_DIR}" "qml/assets/icons/*.svg" "qml/assets/window/*.svg")
    qt_add_resources(mipo-ai-ui-test "mipo_test_assets"
        PREFIX "/qt/qml/MipoAi"
        FILES ${MIPO_TEST_ICONS} qml/assets/mipo-mark-inverse.svg
    )
    add_test(NAME mipo-main-ui COMMAND mipo-ai-ui-test -input "${CMAKE_CURRENT_SOURCE_DIR}/tests/qml")
    set_tests_properties(mipo-main-ui PROPERTIES
        ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_QUICK_CONTROLS_STYLE=Basic;QT_QUICK_BACKEND=software"
    )
endif()
find_program(MIPO_NODE_EXECUTABLE NAMES node nodejs)
if(MIPO_NODE_EXECUTABLE)
    file(GLOB MIPO_MAIN_JS_TESTS CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/tests/*.test.mjs")
    add_test(NAME mipo-main-js COMMAND "${MIPO_NODE_EXECUTABLE}" --test ${MIPO_MAIN_JS_TESTS})
endif()

add_test(NAME mipo-ai-graphview COMMAND mipo-ai-qt-test)
set_tests_properties(mipo-ai-graphview PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")

add_test(NAME mipo-main-boot-smoke COMMAND mipo-ai --headless-smoke)
if(APPLE)
    set_tests_properties(mipo-main-boot-smoke PROPERTIES
        ENVIRONMENT "QT_QPA_PLATFORM=cocoa;QT_QUICK_CONTROLS_STYLE=Basic;QT_QUICK_BACKEND=software"
    )
else()
    set_tests_properties(mipo-main-boot-smoke PROPERTIES
        ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_QUICK_CONTROLS_STYLE=Basic;QT_QUICK_BACKEND=software"
    )
endif()

qt_add_executable(mipo-ai-app-registry-test
    tests/appregistry_test.h
    tests/appregistry_test.cpp
    tests/appregistry_test_extra.cpp
    tests/appregistry_test_tools.cpp
)
target_link_libraries(mipo-ai-app-registry-test PRIVATE MipoPlatformCore Qt6::Test)
if(TARGET mipo-sidecars)
    add_dependencies(mipo-ai-app-registry-test mipo-sidecars)
endif()
add_test(NAME mipo-ai-app-registry COMMAND mipo-ai-app-registry-test)
set_tests_properties(mipo-ai-app-registry PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;MIPO_SIDECARS_DIR=${SIDECARS_BIN_DIR};MIPO_OFFICIAL_APPS_DIR=${CMAKE_CURRENT_SOURCE_DIR}/apps"
)

if(TARGET mipo-sidecars AND EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/apps/mipo.solidcraft")
qt_add_executable(mipo-ai-cad-test
    tests/cadkernel_test.cpp
)
target_link_libraries(mipo-ai-cad-test PRIVATE MipoPlatformUi Qt6::Test)
add_dependencies(mipo-ai-cad-test mipo-sidecars)
add_test(NAME mipo-ai-cad COMMAND mipo-ai-cad-test)
set_tests_properties(mipo-ai-cad PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;MIPO_SIDECARS_DIR=${SIDECARS_BIN_DIR};MIPO_OFFICIAL_APPS_DIR=${CMAKE_CURRENT_SOURCE_DIR}/apps"
)
endif()

qt_add_executable(mipo-ai-window-test tests/windowcontroller_test.cpp app/windowcontroller.cpp app/windowcontroller.h app/windowcontroller_platform.h app/autostart.cpp app/autostart.h)
target_include_directories(mipo-ai-window-test PRIVATE app)
if(WIN32)
    target_compile_definitions(mipo-ai-window-test PRIVATE WINVER=0x0A00 _WIN32_WINNT=0x0A00 NTDDI_VERSION=0x0A000006)
endif()
target_link_libraries(mipo-ai-window-test PRIVATE Qt6::Core Qt6::Gui Qt6::Quick Qt6::Test $<$<BOOL:${WIN32}>:user32;gdi32;dwmapi;ole32;shell32;uuid>)
if(APPLE)
    target_sources(mipo-ai-window-test PRIVATE app/windowcontroller_mac.mm)
    qt_add_resources(mipo-ai-window-test mipo_window_test_tray_icon
        PREFIX "/qt/qml/MipoAi/assets"
        BASE assets
        FILES assets/mipo-ai.png assets/mipo-logo.png
    )
    target_link_libraries(mipo-ai-window-test PRIVATE "-framework AppKit" "-framework ApplicationServices")
else()
    target_sources(mipo-ai-window-test PRIVATE app/windowcontroller_platform.cpp)
    if(UNIX)
        target_link_libraries(mipo-ai-window-test PRIVATE ${CMAKE_DL_LIBS})
    endif()
endif()
add_test(NAME mipo-ai-window COMMAND mipo-ai-window-test)
set_tests_properties(mipo-ai-window PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")

qt_add_executable(mipo-ai-locale-test
    tests/localemanager_test.cpp
    app/localemanager.cpp
    app/localemanager.h
    app/localemessages.cpp
    app/localemessages.h
)
qt_add_resources(mipo-ai-locale-test mipo_locale_test_i18n
    PREFIX "/mipo/i18n"
    BASE i18n
    FILES ${MIPO_I18N_BUNDLE_FILES}
)
target_include_directories(mipo-ai-locale-test PRIVATE app)
target_link_libraries(mipo-ai-locale-test PRIVATE Qt6::Core Qt6::Qml Qt6::Test)
add_test(NAME mipo-ai-locale COMMAND mipo-ai-locale-test)
set_tests_properties(mipo-ai-locale PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")

if(RUSTUP_EXECUTABLE)
    add_test(NAME mipo-ai-host-ipc
        COMMAND "${CMAKE_COMMAND}" -E env
            RUSTC=${RUSTC_195_EXECUTABLE}
            CARGO_TARGET_DIR=${CMAKE_CURRENT_BINARY_DIR}/rust-test
            "${RUSTUP_EXECUTABLE}" run 1.95.0 cargo test --manifest-path "${RUST_MANIFEST}" ${MIPO_RUST_FEATURE_ARGS} -- --test-threads=1
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/service"
    )
else()
    add_test(NAME mipo-ai-host-ipc
        COMMAND "${CMAKE_COMMAND}" -E env
            CARGO_TARGET_DIR=${CMAKE_CURRENT_BINARY_DIR}/rust-test
            "${CARGO_EXECUTABLE}" test --manifest-path "${RUST_MANIFEST}" ${MIPO_RUST_FEATURE_ARGS} -- --test-threads=1
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/service"
    )
endif()
set_tests_properties(mipo-ai-host-ipc PROPERTIES TIMEOUT 600)

if(APPLE)
    install(TARGETS mipo-ai
        BUNDLE DESTINATION .
    )
    install(TARGETS mipo-app-runtime
        RUNTIME DESTINATION "mipo-ai.app/Contents/MacOS"
    )
    install(PROGRAMS "${RUST_HOST_BINARY}"
        DESTINATION "mipo-ai.app/Contents/Resources"
    )
    if(EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/apps/mipo.browser" AND TARGET mipo-sidecars)
        install(DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/apps/"
            DESTINATION "mipo-ai.app/Contents/Resources/official-apps"
            PATTERN "_devkit" EXCLUDE
            PATTERN "_devkit/*" EXCLUDE
        )
        install(PROGRAMS ${MIPO_SIDECAR_BINARIES}
            DESTINATION "mipo-ai.app/Contents/Resources/sidecars"
        )
    endif()
    if(EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/plugins")
        install(DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/plugins/"
            DESTINATION "mipo-ai.app/Contents/Resources/plugins"
        )
    endif()
    if(MIPO_EXTERNAL_PROVIDER_ENABLED)
        install(PROGRAMS "${MIPO_EXTERNAL_PROVIDER_BINARY}"
            DESTINATION "mipo-ai.app/Contents/Resources/providers"
        )
        if(MIPO_EXTERNAL_MEMORY_PROVIDER_SIGNED_MANIFEST AND EXISTS "${MIPO_EXTERNAL_MEMORY_PROVIDER_SIGNED_MANIFEST}")
            install(FILES "${MIPO_EXTERNAL_MEMORY_PROVIDER_SIGNED_MANIFEST}"
                DESTINATION "mipo-ai.app/Contents/Resources/providers"
                RENAME "provider-manifest.json"
            )
        endif()
    endif()
else()
    install(TARGETS mipo-ai mipo-app-runtime
        RUNTIME DESTINATION .
    )
    install(PROGRAMS "${RUST_HOST_BINARY}" DESTINATION .)
    if(EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/apps/mipo.browser" AND TARGET mipo-sidecars)
        install(DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/apps/"
            DESTINATION "official-apps"
            PATTERN "_devkit" EXCLUDE
            PATTERN "_devkit/*" EXCLUDE
        )
        install(PROGRAMS ${MIPO_SIDECAR_BINARIES}
            DESTINATION "sidecars"
        )
    endif()
    if(EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/plugins")
        install(DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/plugins/"
            DESTINATION "plugins"
        )
    endif()
    if(MIPO_EXTERNAL_PROVIDER_ENABLED)
        install(PROGRAMS "${MIPO_EXTERNAL_PROVIDER_BINARY}"
            DESTINATION "providers"
        )
        if(MIPO_EXTERNAL_MEMORY_PROVIDER_SIGNED_MANIFEST AND EXISTS "${MIPO_EXTERNAL_MEMORY_PROVIDER_SIGNED_MANIFEST}")
            install(FILES "${MIPO_EXTERNAL_MEMORY_PROVIDER_SIGNED_MANIFEST}"
                DESTINATION "providers"
                RENAME "provider-manifest.json"
            )
        endif()
    endif()
endif()

install(FILES packaging/mipo-ai.desktop
    DESTINATION share/applications
)
install(FILES assets/mipo-ai.png
    DESTINATION share/icons/hicolor/128x128/apps
    RENAME mipo-ai.png
)
install(FILES assets/mipo-ai@2x.png
    DESTINATION share/icons/hicolor/256x256/apps
    RENAME mipo-ai.png
)

set(CPACK_PACKAGE_NAME "MIPO-HUB")
set(CPACK_PACKAGE_VENDOR "MIPO")
set(CPACK_PACKAGE_VERSION "${PROJECT_VERSION}")
set(CPACK_PACKAGE_DESCRIPTION_SUMMARY "MIPO HUB automation platform desktop")
set(CPACK_GENERATOR "TGZ;ZIP")
include(CPack)

