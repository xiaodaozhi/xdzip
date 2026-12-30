# SPDX-License-Identifier: Apache-2.0
# Retain the upstream version strings for binary verification under MSVC.
function(xdzip_retain_image_version target symbol)
    if(CMAKE_C_COMPILER_ARCHITECTURE_ID STREQUAL "X86")
        set(symbol "_${symbol}")
    endif()
    target_link_options(${target} PRIVATE "/INCLUDE:${symbol}")
endfunction()

if(MSVC)
    if(CMAKE_PROJECT_NAME STREQUAL "QtBase")
        cmake_language(DEFER CALL xdzip_retain_image_version Gui png_get_copyright)
    elseif(CMAKE_PROJECT_NAME STREQUAL "QtImageFormats")
        cmake_language(DEFER CALL xdzip_retain_image_version QTiffPlugin TIFFGetVersion)
    endif()
endif()
