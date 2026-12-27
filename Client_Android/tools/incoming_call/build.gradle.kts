plugins {
  id("com.android.application") version "9.3.3"
}
// Exercise the real incoming UI and alert lifecycle without logging in or compiling the Rust core.
val testSources = layout.buildDirectory.dir("generated/testSources")
val syncTest = tasks.register<Sync>("syncTest") {
  from("../../app/src/main/java/com/roy/android/ripple") {
    include("modules/call/*.kt", "modules/connection/OperationId.kt", "modules/theme/RipplePalette.kt", "utils/Dimensions.kt", "widgets/AvatarView.kt")
  }
  into(testSources)
}
tasks.named("preBuild") { dependsOn(syncTest) }
android {
  namespace = "com.roy.android.ripple"
  compileSdk = 37
  defaultConfig {
    applicationId = "com.roy.android.ripple.alertcheck"
    minSdk = 24
    targetSdk = 37
  }
  sourceSets.getByName("main") {
    res.directories.add("../../app/src/main/res")
    java.directories.add("../../lib_core/src/main/java")
    kotlin.directories.add(testSources.get().asFile.path)
  }
  compileOptions {
    sourceCompatibility = JavaVersion.VERSION_11
    targetCompatibility = JavaVersion.VERSION_11
  }
}
dependencies {
  implementation("androidx.activity:activity-ktx:1.13.0")
  implementation("androidx.appcompat:appcompat:1.8.0")
  implementation("androidx.core:core-ktx:1.19.1")
  implementation("com.google.android.material:material:1.14.0")
  implementation("io.github.webrtc-sdk:android:150.7871.10")
  implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
}
