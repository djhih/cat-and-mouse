# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
find_package(Qt6 REQUIRED COMPONENTS Test)

# The tests never open a window; offscreen lets them run on a build machine without a display.
function(catandmouse_test name)
    add_executable(${name} ${name}.cpp)
    target_link_libraries(${name} PRIVATE Qt6::Test ${ARGN})
    add_test(NAME ${name} COMMAND ${name})
    set_tests_properties(${name} PROPERTIES ENVIRONMENT QT_QPA_PLATFORM=offscreen TIMEOUT 60)
endfunction()

catandmouse_test(behavior_test cat)
catandmouse_test(art_test cat)
foreach(style RANGE 1 3)   # art_test itself takes the first drawing style
    add_test(NAME art_test_style_${style} COMMAND art_test)
    set_tests_properties(art_test_style_${style} PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen;STYLE=${style}" TIMEOUT 60)
endforeach()

# Loads the finished plugin of the settings page, as System Settings does.
catandmouse_test(settings_test KF6::ConfigCore KF6::ConfigGui KF6::CoreAddons KF6::KCMUtils Qt6::DBus Qt6::Widgets)
target_compile_definitions(settings_test PRIVATE PLUGINS="${CMAKE_BINARY_DIR}/bin" SETTINGS="${PROJECT_SOURCE_DIR}/src/catandmouse.kcfg")
add_dependencies(settings_test kwin_catandmouse_config catandmouse)

# The core's own tests, with overflow checks. Like the core they need nothing but the compiler.
add_custom_command(OUTPUT core_test
    COMMAND ${RUSTC} --edition 2024 -C opt-level=2 -C debug-assertions=on --test --crate-name catcore -o core_test ${PROJECT_SOURCE_DIR}/core/src/lib.rs
    DEPENDS ${core_sources} COMMENT "Building the tests of the Rust core" VERBATIM)
add_custom_target(core_tests ALL DEPENDS core_test)
add_test(NAME core_test COMMAND ${CMAKE_CURRENT_BINARY_DIR}/core_test)
