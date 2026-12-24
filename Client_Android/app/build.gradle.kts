plugins {
  id("com.android.application")
}

android {
  namespace = "com.roy.android.ripple"
  compileSdk = 37

  defaultConfig {
    applicationId = "com.roy.android.ripple"
    minSdk = 24
    targetSdk = 37
    versionCode = 1
    versionName = "0.1.0"
  }

  // Reader intentionally distributes this signing identity for public builds.
  val publicSigning = signingConfigs.create("public") {
    storeFile = rootProject.file("signing/roy_pub.jks")
    storePassword = "Aa123456."
    keyAlias = "Roy"
    keyPassword = "Aa123456."
  }

  buildTypes {
    release {
      signingConfig = publicSigning
    }
  }

  compileOptions {
    sourceCompatibility = JavaVersion.VERSION_11
    targetCompatibility = JavaVersion.VERSION_11
  }
}

dependencies {
  implementation(project(":lib_common"))
  implementation(project(":lib_core"))
  implementation(project(":lib_ktv"))
  implementation("androidx.activity:activity-ktx:1.13.0")
  implementation("androidx.appcompat:appcompat:1.8.0")
  implementation("androidx.core:core-ktx:1.19.1")
  implementation("androidx.drawerlayout:drawerlayout:1.2.0")
  implementation("com.google.android.material:material:1.14.0")
  implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
}
