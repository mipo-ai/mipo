# Copies official MIPO sub-app packages (`mipo.*`) from SRC_DIR into DST_DIR,
# excluding developer tooling (`_devkit/`) so specs, SDKs, and auditors are never
# shipped inside desktop application bundles.
if(NOT DEFINED SRC_DIR OR NOT DEFINED DST_DIR)
    message(FATAL_ERROR "SRC_DIR and DST_DIR are required")
endif()
file(MAKE_DIRECTORY "${DST_DIR}")
file(GLOB _mipo_app_entries RELATIVE "${SRC_DIR}" "${SRC_DIR}/*")
foreach(_entry IN LISTS _mipo_app_entries)
    if(_entry STREQUAL "_devkit" OR _entry MATCHES "^\\.")
        continue()
    endif()
    set(_src_path "${SRC_DIR}/${_entry}")
    if(IS_DIRECTORY "${_src_path}" AND _entry MATCHES "^mipo\\.")
        file(COPY "${_src_path}" DESTINATION "${DST_DIR}")
    endif()
endforeach()
