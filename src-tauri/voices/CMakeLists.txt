# Added to NeMo-Speech.cpp's own build by scripts/build-voices.sh.
add_executable(outrein-voices main.cpp)
target_link_libraries(outrein-voices PRIVATE nemo_speech_asr_c)
if(APPLE)
    # NVIDIA adds the tokenizer to its shared library with a linker flag here,
    # which a static library doesn't pass on.
    target_link_libraries(outrein-voices PRIVATE
        "${NEMO_SPEECH_DEPENDENCY_PREFIX}/sentencepiece/lib/libsentencepiece.a")
endif()
