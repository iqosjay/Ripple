plugins {
  id("com.android.library")
}

android {
  namespace = "com.roy.android.ripple.common"
  compileSdk = 37

  defaultConfig {
    minSdk = 24
  }

  compileOptions {
    sourceCompatibility = JavaVersion.VERSION_11
    targetCompatibility = JavaVersion.VERSION_11
  }
}

dependencies {
  api("androidx.recyclerview:recyclerview:1.4.0")
}
