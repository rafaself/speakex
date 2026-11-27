execute_process(
    COMMAND "${READELF}" -SW "${OBJECT}"
    RESULT_VARIABLE status
    OUTPUT_VARIABLE sections
)
if(NOT status STREQUAL "0" OR sections MATCHES "[\t ]\\.(init|fini|preinit_array|init_array|fini_array|ctors|dtors)[.\t ]")
    message(FATAL_ERROR "The AVX2 object must have no automatic initializer or finalizer.")
endif()
