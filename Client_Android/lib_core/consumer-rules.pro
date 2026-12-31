# Exported JNI symbols use the original class and method names.
-keep class com.roy.android.ripple.core.RippleCore {
    public static native <methods>;
}
-keep class com.roy.android.ripple.core.RippleClient {
    private static native <methods>;
}
# The native bridge looks up these classes and exact constructors by name.
-keep class com.roy.android.ripple.core.RippleClient$CallIce {
    public <init>(java.lang.String[], java.lang.String, java.lang.String);
}
-keep class com.roy.android.ripple.core.RippleClient$CallEvent {
    public <init>(byte[], int, int, int, long, int, byte[], byte[], int);
}
-keep class com.roy.android.ripple.core.DialogReply {
    private void addDialog(int, long, byte[], int, long, boolean, boolean);
}
-keep class com.roy.android.ripple.core.DirectReply {
    private void add(int, long, int, com.roy.android.ripple.core.RippleClient$Message);
    private void next(byte[], boolean);
    private void accept();
}
-keep class com.roy.android.ripple.core.DeliveryReply {
    private void add(int, int, int, byte[], com.roy.android.ripple.core.RippleClient$Message);
    private void remove(int, long[]);
}
-keep class com.roy.android.ripple.core.ContactReply {
    private void add(long, com.roy.android.ripple.core.RippleClient$Profile, boolean, boolean, java.lang.String);
}
-keep class com.roy.android.ripple.core.GroupReply {
    private void addGroup(int, int, byte[], long, byte[], byte[], byte[], int, int, int);
    private void application(long, int, byte[], boolean);
    private void addMember(com.roy.android.ripple.core.RippleClient$Profile);
    private void settings(boolean, int[]);
    private void addMessage(com.roy.android.ripple.core.RippleClient$Message);
    private void next(byte[], boolean);
}
-keep class com.roy.android.ripple.core.RippleClient$Message {
    public <init>(long, long, int, byte[], byte[], int, int, long, long, byte[], byte[], boolean, boolean, byte[], int, int, int, int, int);
}
-keep class com.roy.android.ripple.core.RippleClient$Profile {
    public <init>(int, byte[], long, byte[], byte[], int, byte[], byte[]);
}
-keep class com.roy.android.ripple.core.SessionController {
    private static native <methods>;
}
-keepclasseswithmembers class com.roy.android.ripple.core.sqlite.* {
    private static native <methods>;
}
-keep class com.roy.android.ripple.core.sqlite.SQLiteException {
    public <init>(int);
}
