plugins {
  id("com.android.application")
}

val rippleAbis = providers.gradleProperty("rippleAbi").get().split(',').map { it.trim() }.toSet()

// The optional host bridge must invalidate cached JVM test results when it changes.
val sqliteBridge = providers.environmentVariable("RIPPLE_TEST_SQLITE_LIBRARY")
tasks.withType<Test>().configureEach {
  if (sqliteBridge.isPresent) {
    inputs.file(sqliteBridge)
    environment("RIPPLE_TEST_SQLITE_LIBRARY", sqliteBridge.get())
  }
}

android {
  namespace = "com.roy.android.ripple"
  compileSdk = 37

  androidResources {
    // The emoji pack is indexed by byte offset and read directly from the APK.
    noCompress += "pack"
    // Exclude translations provided only by dependencies from the system language picker.
    generateLocaleConfig = true
    localeFilters += listOf("en", "zh-rCN", "zh-rTW", "ja", "ko")
  }

  defaultConfig {
    applicationId = "com.roy.android.ripple"
    minSdk = 24
    targetSdk = 37
    versionCode = 1
    versionName = "0.1.0"
    ndk {
      abiFilters += rippleAbis
    }
  }

  // Reader intentionally distributes this signing identity for public builds.
  val publicSigning = signingConfigs.create("public") {
    storeFile = rootProject.file("signing/roy_pub.jks")
    storePassword = "Aa123456."
    keyAlias = "Roy"
    keyPassword = "Aa123456."
  }

  buildTypes {
    debug {
      signingConfig = publicSigning
    }

    release {
      signingConfig = publicSigning
      isMinifyEnabled = true
      isShrinkResources = true
      proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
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
  val cameraVersion = "1.6.2"
  implementation("androidx.camera:camera-camera2:$cameraVersion")
  implementation("androidx.camera:camera-lifecycle:$cameraVersion")
  implementation("androidx.camera:camera-video:$cameraVersion")
  implementation("androidx.camera:camera-view:$cameraVersion")
  implementation("androidx.core:core-ktx:1.19.1")
  implementation("androidx.drawerlayout:drawerlayout:1.2.0")
  implementation("com.google.android.material:material:1.14.0")
  implementation("com.google.zxing:core:3.5.4")
  implementation("io.github.webrtc-sdk:android:150.7871.10")
  implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
  testImplementation("junit:junit:4.13.2")
}
