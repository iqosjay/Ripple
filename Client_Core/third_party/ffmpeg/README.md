# FFmpeg audio DSP

These are unmodified libavutil sources from [FFmpeg 8.0.4](https://ffmpeg.org/releases/ffmpeg-8.0.4.tar.xz).
The release archive SHA-256 is 4ac09a40b68b0d5328c195b264ed92021d821bfc26dfba80c3be25c47aec2e3a.
The client builds only the portable floating-point scalar product, used for microphone RMS on Android and Windows.
To replace it, copy libavutil/float_scalarproduct.c, libavutil/float_dsp.h and COPYING.LGPLv2.1 from the archive into this directory, then rebuild the client.
