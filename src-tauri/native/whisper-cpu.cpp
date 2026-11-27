#include "ggml-cpu.h"

#include <cpuid.h>
#include <cstdlib>
#include <cstring>

// The portable target's registration function is renamed for its sources.
#undef ggml_backend_cpu_reg
extern "C" ggml_backend_reg_t speakex_whisper_portable_reg();
extern "C" ggml_backend_reg_t speakex_whisper_avx2_reg();
extern "C" ggml_backend_reg_t ggml_backend_cpu_reg();

static bool supports_avx2_backend() {
    unsigned int eax, ebx, ecx, edx;
    const unsigned int leaf1 = bit_SSE4_2 | bit_AVX | bit_FMA | bit_F16C | bit_OSXSAVE;
    if (!__get_cpuid(1, &eax, &ebx, &ecx, &edx) || (ecx & leaf1) != leaf1) {
        return false;
    }
    // The OS must save both XMM and YMM state before any AVX code runs.
    __asm__ volatile("xgetbv" : "=a"(eax), "=d"(edx) : "c"(0));
    if ((eax & 0x6) != 0x6) {
        return false;
    }
    const unsigned int leaf7 = bit_AVX2 | bit_BMI2;
    return __get_cpuid_count(7, 0, &eax, &ebx, &ecx, &edx) && (ebx & leaf7) == leaf7;
}

extern "C" ggml_backend_reg_t ggml_backend_cpu_reg() {
    const char *portable = std::getenv("SPEAKEX_WHISPER_PORTABLE");
    if ((!portable || std::strcmp(portable, "1") != 0) && supports_avx2_backend()) {
        return speakex_whisper_avx2_reg();
    }
    return speakex_whisper_portable_reg();
}
