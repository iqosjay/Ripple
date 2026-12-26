plugins {
  id("com.android.application") version "9.3.3"
}

// Compile the production media engine independently of the phone UI and its Rust release build.
val mediaSources = layout.buildDirectory.dir("generated/call")
val syncMedia = tasks.register<Sync>("syncMedia") {
  from("../../app/src/main/java/com/roy/android/ripple/modules/call") {
    include("CallAudio.kt", "CallIce.kt", "CallMedia.kt", "CallMicrophone.kt", "CallVideo.kt")
  }
  into(mediaSources)
}
tasks.named("preBuild") { dependsOn(syncMedia) }

android {
  namespace = "com.roy.android.ripple.webrtctest"
  compileSdk = 37
  defaultConfig {
    applicationId = "com.roy.android.ripple.webrtctest"
    minSdk = 24
    targetSdk = 37
    ndk {
      abiFilters += "x86_64"
    }
  }
  buildTypes.create("voice") {
    initWith(buildTypes.getByName("debug"))
  }
  sourceSets.getByName("main") {
    java.directories.add("../../lib_core/src/main/java")
    kotlin.directories.add(mediaSources.get().asFile.path)
  }
  compileOptions {
    sourceCompatibility = JavaVersion.VERSION_11
    targetCompatibility = JavaVersion.VERSION_11
  }
}

dependencies {
  implementation("androidx.annotation:annotation:1.10.0")
  implementation("io.github.webrtc-sdk:android:150.7871.10")
}
