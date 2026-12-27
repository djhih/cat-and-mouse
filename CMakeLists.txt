# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
# The effect for KWin with its settings page. The programs for other desktops are built from Cargo.toml and gnome/build.sh.
cmake_minimum_required(VERSION 3.22)
project(catandmouse VERSION 1.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 23)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
if(NOT CMAKE_BUILD_TYPE)
    set(CMAKE_BUILD_TYPE RelWithDebInfo)
endif()

find_package(ECM 6.0 REQUIRED NO_MODULE)
set(CMAKE_MODULE_PATH ${ECM_MODULE_PATH})
include(KDEInstallDirs)
include(KDECMakeSettings)   # AUTOMOC, and build outputs go to <build>/bin
list(APPEND CMAKE_AUTOMOC_MACRO_NAMES KWIN_EFFECT_FACTORY KWIN_EFFECT_FACTORY_SUPPORTED)

find_package(Qt6 6.10 REQUIRED COMPONENTS Core Gui DBus Quick Widgets)
find_package(KF6 6.26 REQUIRED COMPONENTS ColorScheme Config CoreAddons GlobalAccel GuiAddons KCMUtils WindowSystem)
find_program(RUSTC rustc REQUIRED)

# KWin's own package file needs vulkan-headers, which we never use. Fall back to the library itself. (It asks for the same Qt and KF.)
find_package(KWin QUIET)
if(NOT TARGET KWin::kwin)
    find_library(KWIN_LIBRARY kwin REQUIRED)
    find_path(KWIN_INCLUDE_DIR effect/effect.h PATH_SUFFIXES kwin REQUIRED)
    find_path(DRM_INCLUDE_DIR drm_fourcc.h PATH_SUFFIXES libdrm REQUIRED)
    add_library(KWin::kwin SHARED IMPORTED)
    set_target_properties(KWin::kwin PROPERTIES
        IMPORTED_LOCATION "${KWIN_LIBRARY}"
        INTERFACE_INCLUDE_DIRECTORIES "${KWIN_INCLUDE_DIR};${DRM_INCLUDE_DIR}"
        INTERFACE_LINK_LIBRARIES "Qt6::DBus;Qt6::Quick;Qt6::Widgets;KF6::ConfigCore;KF6::CoreAddons;KF6::WindowSystem")
endif()

# The core depends on nothing, so the compiler is enough: no cargo, no lock file, no network. Always optimized: it draws,
# and in a debug build of the effect nobody wants to wait for that. Panics have to unwind, see lib.rs.
file(GLOB core_sources CONFIGURE_DEPENDS ${PROJECT_SOURCE_DIR}/core/src/*.rs)
set(core_library ${CMAKE_CURRENT_BINARY_DIR}/libcatcore.a)
add_custom_command(OUTPUT ${core_library}
    COMMAND ${RUSTC} --edition 2024 --crate-name catcore --crate-type staticlib -C opt-level=3 -C lto=fat -C codegen-units=1 -C panic=unwind
        --remap-path-prefix ${PROJECT_SOURCE_DIR}/core=core -o ${core_library} ${PROJECT_SOURCE_DIR}/core/src/lib.rs
    DEPENDS ${core_sources} COMMENT "Building the Rust core" VERBATIM)
add_custom_target(catcore DEPENDS ${core_library})
add_library(cat STATIC src/core/core.cpp)
add_dependencies(cat catcore)
set_target_properties(cat PROPERTIES POSITION_INDEPENDENT_CODE ON)
# Its symbols stay inside the plugin: KWin or another plugin may contain Rust code as well.
target_link_libraries(cat PUBLIC Qt6::Gui PRIVATE ${core_library})
target_link_options(cat INTERFACE "LINKER:--exclude-libs,libcatcore.a")

# The file name catandmouse.so is the effect's id in KWin.
kcoreaddons_add_plugin(catandmouse INSTALL_NAMESPACE "kwin/effects/plugins"
    SOURCES src/effect/main.cpp src/effect/catandmouse.cpp src/effect/crashguard.cpp src/effect/cursorkind.cpp)
target_include_directories(catandmouse BEFORE PRIVATE src/effect/shim)
target_link_libraries(catandmouse PRIVATE cat KWin::kwin KF6::ConfigGui KF6::GlobalAccel Qt6::DBus)

kcoreaddons_add_plugin(kwin_catandmouse_config INSTALL_NAMESPACE "kwin/effects/configs"
    SOURCES src/kcm/catandmouse_config.cpp src/kcm/controls.cpp src/kcm/stage.cpp)
target_link_libraries(kwin_catandmouse_config PRIVATE
    cat KF6::ColorScheme KF6::ConfigGui KF6::GuiAddons KF6::KCMUtils Qt6::DBus Qt6::Widgets)

foreach(plugin catandmouse kwin_catandmouse_config)
    kconfig_add_kcfg_files(${plugin} src/catandmouseconfig.kcfgc)
endforeach()

include(CTest)
if(BUILD_TESTING)
    add_subdirectory(tests/unit)
endif()
