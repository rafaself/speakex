# whisper-rs-sys passes CMAKE_* variables through to its pinned whisper.cpp build.
if(NOT PROJECT_NAME STREQUAL "whisper.cpp"
   OR NOT CMAKE_SYSTEM_NAME STREQUAL "Linux"
   OR NOT CMAKE_SYSTEM_PROCESSOR MATCHES "^(x86_64|amd64|AMD64)$"
   OR NOT CMAKE_CXX_COMPILER_ID MATCHES "^(GNU|Clang)$"
   OR CMAKE_VERSION VERSION_LESS "3.19")
    return()
endif()

function(speakex_add_whisper_avx2)
    if(NOT TARGET ggml-cpu OR BUILD_SHARED_LIBS OR GGML_NATIVE OR GGML_LTO
       OR NOT CMAKE_LINKER OR NOT CMAKE_OBJCOPY OR NOT CMAKE_READELF)
        return()
    endif()
    execute_process(COMMAND "${CMAKE_LINKER}" --help OUTPUT_VARIABLE linker_help)
    if(NOT linker_help MATCHES "--force-group-allocation")
        return()
    endif()

    message(STATUS "SpeakeX: enabling runtime AVX2 dispatch for Whisper")
    # Use the exact CPU sources and build settings from the portable target.
    get_target_property(sources ggml-cpu SOURCES)
    get_target_property(source_dir ggml-cpu SOURCE_DIR)
    list(TRANSFORM sources PREPEND "${source_dir}/")
    add_library(speakex-whisper-avx2 STATIC EXCLUDE_FROM_ALL ${sources})
    foreach(property INCLUDE_DIRECTORIES COMPILE_DEFINITIONS COMPILE_OPTIONS COMPILE_FEATURES)
        get_target_property(value ggml-cpu "${property}")
        if(value)
            set_property(TARGET speakex-whisper-avx2 PROPERTY "${property}" "${value}")
        endif()
    endforeach()
    get_directory_property(definitions DIRECTORY "${source_dir}" COMPILE_DEFINITIONS)
    target_compile_definitions(speakex-whisper-avx2 PRIVATE ${definitions})
    set_target_properties(speakex-whisper-avx2 PROPERTIES POSITION_INDEPENDENT_CODE ON)
    target_link_libraries(speakex-whisper-avx2 PRIVATE ggml-base)
    target_compile_options(speakex-whisper-avx2 PRIVATE
        -msse4.2 -mavx -mavx2 -mfma -mf16c -mbmi2)
    target_compile_definitions(speakex-whisper-avx2 PRIVATE
        GGML_SSE42 GGML_AVX GGML_AVX2 GGML_FMA GGML_F16C GGML_BMI2
        ggml_backend_cpu_reg=speakex_whisper_avx2_reg)

    set(linked_object "${CMAKE_CURRENT_BINARY_DIR}/whisper-avx2-linked.o")
    set(cpu_object "${CMAKE_CURRENT_BINARY_DIR}/whisper-avx2.o")
    set(native_dir "${CMAKE_CURRENT_FUNCTION_LIST_DIR}")
    # Keep the two implementations' internal symbols and COMDAT sections
    # separate. The optimized object only exposes its registration function.
    add_custom_command(
        OUTPUT "${cpu_object}"
        COMMAND "${CMAKE_LINKER}" -r --force-group-allocation
                --whole-archive "$<TARGET_FILE:speakex-whisper-avx2>" --no-whole-archive
                -o "${linked_object}"
        COMMAND "${CMAKE_COMMAND}" "-DREADELF=${CMAKE_READELF}" "-DOBJECT=${linked_object}"
                -P "${native_dir}/verify-no-initializers.cmake"
        COMMAND "${CMAKE_OBJCOPY}" --keep-global-symbol=speakex_whisper_avx2_reg
                "${linked_object}" "${cpu_object}"
        DEPENDS speakex-whisper-avx2 "${native_dir}/verify-no-initializers.cmake"
        VERBATIM
    )
    # The custom command is declared in this directory. The portable target
    # lives in ggml/src, so connect the generated object explicitly.
    add_custom_target(speakex-whisper-avx2-object DEPENDS "${cpu_object}")
    add_dependencies(ggml-cpu speakex-whisper-avx2-object)
    set_source_files_properties("${cpu_object}" TARGET_DIRECTORY ggml-cpu
        PROPERTIES GENERATED TRUE EXTERNAL_OBJECT TRUE)
    target_compile_definitions(ggml-cpu PRIVATE ggml_backend_cpu_reg=speakex_whisper_portable_reg)
    target_sources(ggml-cpu PRIVATE "${native_dir}/whisper-cpu.cpp" "${cpu_object}")
endfunction()

if(NOT speakex_whisper_hook)
    # whisper.cpp calls project() twice. Attach once, after ggml's targets exist.
    set(speakex_whisper_hook TRUE)
    cmake_language(DEFER CALL speakex_add_whisper_avx2)
endif()
