plugins {
  id("com.android.application") version "9.3.3"
}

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
  compileOptions {
    sourceCompatibility = JavaVersion.VERSION_11
    targetCompatibility = JavaVersion.VERSION_11
  }
}

dependencies {
  implementation("io.github.webrtc-sdk:android:150.7871.10")
}
