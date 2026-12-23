# Added to NeMo-Speech.cpp's own build by scripts/build-voices.sh.
add_executable(outrein-voices main.cpp)
target_link_libraries(outrein-voices PRIVATE nemo_speech_asr_c)
