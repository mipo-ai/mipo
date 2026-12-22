if(NOT DEFINED BUNDLE_DIR OR BUNDLE_DIR STREQUAL "")
    message(FATAL_ERROR "BUNDLE_DIR must be specified")
endif()

set(_qml_dir "${BUNDLE_DIR}/Contents/Resources/qml")
set(_frameworks_dir "${BUNDLE_DIR}/Contents/Frameworks")
set(_webview_plugins_dir "${BUNDLE_DIR}/Contents/PlugIns/webview")

# macOS always uses the native WKWebView backend; drop the Chromium WebEngine bridge.
file(REMOVE "${_webview_plugins_dir}/libqtwebview_webengine.dylib")

# MIPO HUB uses the Rust SQLCipher host for storage, never QtSql drivers
# (which also reference non-portable /usr/local, /opt/homebrew, or Postgres.app dylibs).
file(REMOVE_RECURSE "${BUNDLE_DIR}/Contents/PlugIns/sqldrivers")

# Remove any unused QtWebEngine QML tree (and avoid version mismatch with Homebrew Qt 6.12).
file(REMOVE_RECURSE "${_qml_dir}/QtWebEngine")

# Rewrite QtWebView's qmldir so importing QtWebView never fails trying to resolve QtWebEngine.
set(_qtwebview_qmldir "${_qml_dir}/QtWebView/qmldir")
if(EXISTS "${_qtwebview_qmldir}")
    file(READ "${_qtwebview_qmldir}" _qmldir_text)
    string(REGEX REPLACE "(^|\n)depends[ \t]+QtWebEngine[^\n]*(\n|$)" "\\1" _qmldir_clean "${_qmldir_text}")
    file(WRITE "${_qtwebview_qmldir}" "${_qmldir_clean}")
endif()

function(_mipo_rewrite_qt_deps _target_bin)
    if(NOT EXISTS "${_target_bin}")
        return()
    endif()
    execute_process(
        COMMAND /usr/bin/otool -L "${_target_bin}"
        OUTPUT_VARIABLE _otool_out
        RESULT_VARIABLE _otool_rc
        OUTPUT_STRIP_TRAILING_WHITESPACE
    )
    if(NOT _otool_rc EQUAL 0)
        return()
    endif()
    string(REPLACE "\n" ";" _lines "${_otool_out}")
    set(_idx 0)
    foreach(_line IN LISTS _lines)
        math(EXPR _idx "${_idx} + 1")
        if(_idx LESS 2)
            continue()
        endif()
        string(STRIP "${_line}" _trimmed)
        string(REGEX REPLACE " \\(compatibility version.*$" "" _dep "${_trimmed}")
        if(_dep MATCHES "^/opt/homebrew/.*/(Qt[A-Za-z0-9_]+\\.framework/Versions/[^/]+/Qt[A-Za-z0-9_]+)$")
            set(_new_dep "@executable_path/../Frameworks/${CMAKE_MATCH_1}")
            execute_process(COMMAND /usr/bin/install_name_tool -change "${_dep}" "${_new_dep}" "${_target_bin}")
        elseif(_dep MATCHES "^@rpath/(Qt[A-Za-z0-9_]+\\.framework/Versions/[^/]+/Qt[A-Za-z0-9_]+)$")
            set(_new_dep "@executable_path/../Frameworks/${CMAKE_MATCH_1}")
            execute_process(COMMAND /usr/bin/install_name_tool -change "${_dep}" "${_new_dep}" "${_target_bin}")
        endif()
    endforeach()
endfunction()

set(_webview_quick_fw "${_frameworks_dir}/QtWebViewQuick.framework/Versions/A/QtWebViewQuick")
if(EXISTS "${_webview_quick_fw}")
    execute_process(
        COMMAND /usr/bin/install_name_tool -id "@executable_path/../Frameworks/QtWebViewQuick.framework/Versions/A/QtWebViewQuick" "${_webview_quick_fw}"
    )
    _mipo_rewrite_qt_deps("${_webview_quick_fw}")
endif()

set(_webview_fw "${_frameworks_dir}/QtWebView.framework/Versions/A/QtWebView")
if(EXISTS "${_webview_fw}")
    execute_process(
        COMMAND /usr/bin/install_name_tool -id "@executable_path/../Frameworks/QtWebView.framework/Versions/A/QtWebView" "${_webview_fw}"
    )
    _mipo_rewrite_qt_deps("${_webview_fw}")
endif()

_mipo_rewrite_qt_deps("${_qml_dir}/QtWebView/libqtwebviewquickplugin.dylib")
_mipo_rewrite_qt_deps("${_webview_plugins_dir}/libqtwebview_darwin.dylib")

# Thin universal Qt frameworks/plugins to match the bundle's target single architecture
# (arm64 or x86_64) to halve DMG size while keeping single-arch purity.
set(_desktop_bin "${BUNDLE_DIR}/Contents/MacOS/mipo-ai")
if(EXISTS "${_desktop_bin}")
    execute_process(
        COMMAND /usr/bin/lipo -archs "${_desktop_bin}"
        OUTPUT_VARIABLE _target_arch
        RESULT_VARIABLE _lipo_rc
        OUTPUT_STRIP_TRAILING_WHITESPACE
    )
    if(_lipo_rc EQUAL 0 AND (_target_arch STREQUAL "arm64" OR _target_arch STREQUAL "x86_64"))
        foreach(_sub Frameworks PlugIns Resources/qml)
            if(EXISTS "${BUNDLE_DIR}/Contents/${_sub}")
                file(GLOB_RECURSE _candidates LIST_DIRECTORIES false "${BUNDLE_DIR}/Contents/${_sub}/*")
                foreach(_cand IN LISTS _candidates)
                    if(IS_SYMLINK "${_cand}")
                        continue()
                    endif()
                    execute_process(
                        COMMAND /usr/bin/lipo -archs "${_cand}"
                        OUTPUT_VARIABLE _cand_archs
                        RESULT_VARIABLE _cand_rc
                        ERROR_QUIET
                        OUTPUT_STRIP_TRAILING_WHITESPACE
                    )
                    if(_cand_rc EQUAL 0 AND _cand_archs MATCHES "x86_64" AND _cand_archs MATCHES "arm64")
                        set(_thin_tmp "${_cand}.thin.${_target_arch}")
                        execute_process(
                            COMMAND /usr/bin/lipo -thin "${_target_arch}" "${_cand}" -output "${_thin_tmp}"
                            RESULT_VARIABLE _thin_rc
                            ERROR_QUIET
                        )
                        if(_thin_rc EQUAL 0 AND EXISTS "${_thin_tmp}")
                            file(RENAME "${_thin_tmp}" "${_cand}")
                        else()
                            file(REMOVE "${_thin_tmp}")
                        endif()
                    endif()
                endforeach()
            endif()
        endforeach()
    endif()
endif()
