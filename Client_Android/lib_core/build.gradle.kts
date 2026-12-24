plugins {
  id("com.android.library")
}

val rippleAbi = providers.gradleProperty("rippleAbi").orElse("arm64-v8a")
val nativeDeps = providers.gradleProperty("rippleNativeDeps")
  .orElse(providers.environmentVariable("RIPPLE_NATIVE_DEPS"))
  .orElse(rootProject.file("../.local/native-deps").absolutePath)

android {
  namespace = "com.roy.android.ripple.core"
  compileSdk = 37
  ndkVersion = "28.2.13676358"

  defaultConfig {
    minSdk = 24
    consumerProguardFiles("consumer-rules.pro")
    ndk {
      abiFilters += rippleAbi.get()
    }
    externalNativeBuild {
      cmake {
        targets += "ripple"
        arguments += "-DANDROID_STL=c++_static"
        arguments += "-DRIPPLE_NATIVE_DEPS=" + nativeDeps.get().replace('\\', '/')
      }
    }
  }

  compileOptions {
    sourceCompatibility = JavaVersion.VERSION_11
    targetCompatibility = JavaVersion.VERSION_11
  }

  externalNativeBuild {
    cmake {
      path = file("CMakeLists.txt")
      version = "3.22.1"
    }
  }
}
