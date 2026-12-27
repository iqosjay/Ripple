# Keep positions for retracing crashes with the mapping from the same APK.
-keepattributes SourceFile,LineNumberTable
-renamesourcefileattribute SourceFile

# JNI entry points and native-created result objects are covered by lib_core's consumer rules.
# Virtual activities are constructed directly and need no package-wide exemption.

# WebRTC registers native methods and resolves callbacks by their Java names.
-keep class org.webrtc.** { *; }

# libjingle looks up this class and its private static init() during JNI_OnLoad.
-keep class org.jni_zero.JniZero {
    private static java.lang.Object[] init();
}
