-keep class com.roy.android.ripple.core.RippleCore {
    public static native <methods>;
}
-keep class com.roy.android.ripple.core.DemoClient {
    private static native <methods>;
}
-keep class com.roy.android.ripple.core.DemoClient$Message {
    public <init>(long, long, int, byte[], byte[], int, int, long, long, byte[], byte[]);
}
-keep class com.roy.android.ripple.core.SessionController {
    private static native <methods>;
}
-keep class com.roy.android.ripple.core.sqlite.** {
    private static native <methods>;
}
-keep class com.roy.android.ripple.core.sqlite.SQLiteException {
    public <init>(int);
}
