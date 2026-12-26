import org.gradle.process.ExecOperations
import javax.inject.Inject

plugins {
  id("com.android.library")
}

val rippleAbis = providers.gradleProperty("rippleAbi").get().split(',').map { it.trim() }.toSet()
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
      abiFilters += rippleAbis
    }
  }

  compileOptions {
    sourceCompatibility = JavaVersion.VERSION_11
    targetCompatibility = JavaVersion.VERSION_11
  }
}

// Build only the requested ABIs. Never package incidental output left by a previous Cargo invocation.
abstract class RippleNative @Inject constructor(
  private val processes: ExecOperations,
  private val files: FileSystemOperations
) : DefaultTask() {
  @get:Input abstract val targets: SetProperty<String>
  @get:Input abstract val release: Property<Boolean>
  @get:Input abstract val api: Property<Int>
  @get:Input abstract val ndk: Property<String>
  @get:Input abstract val toolchain: Property<String>
  @get:Internal abstract val workspace: DirectoryProperty
  @get:Internal abstract val dependenciesRoot: DirectoryProperty
  @get:Internal abstract val cargoTarget: DirectoryProperty
  @get:InputFile abstract val protoc: RegularFileProperty
  @get:InputFiles abstract val sources: ConfigurableFileCollection
  @get:OutputDirectory abstract val output: DirectoryProperty

  @TaskAction
  fun buildLibrary() {
    val triples = mapOf(
      "armeabi-v7a" to "armv7-linux-androideabi",
      "arm64-v8a" to "aarch64-linux-android",
      "x86" to "i686-linux-android",
      "x86_64" to "x86_64-linux-android"
    )
    val abis = targets.get().sorted()
    require(abis.isNotEmpty() && triples.keys.containsAll(abis)) { "Unsupported rippleAbi: $abis" }
    val profile = if (release.get()) { "release" } else { "debug" }
    val target = cargoTarget.get().asFile
    val arguments = mutableListOf("ndk", "-P", api.get().toString())
    abis.forEach { arguments.addAll(listOf("-t", it)) }
    arguments.addAll(listOf("build", "--locked", "--lib", "-p", "ripple-android"))
    if (release.get()) {
      arguments.add("--release")
    }
    processes.exec {
      workingDir(workspace.get().asFile)
      environment("ANDROID_NDK_HOME", ndk.get())
      environment("PROTOC", protoc.get().asFile)
      environment("RIPPLE_NATIVE_DEPS", dependenciesRoot.get().asFile)
      environment("CARGO_TARGET_DIR", target)
      executable(toolchain.get())
      args(arguments)
    }
    val destination = output.get().asFile
    files.sync {
      into(destination)
      abis.forEach { abi ->
        val library = target.resolve("${triples.getValue(abi)}/$profile/libripple.so")
        check(library.isFile) { "Missing JNI library: $library" }
        from(library) { into(abi) }
      }
    }
  }
}

androidComponents {
  val ndkPath = sdkComponents.ndkDirectory.map { it.asFile.absolutePath }
  val root = rootProject.layout.projectDirectory.dir("..")
  val deps = layout.dir(nativeDeps.map { file(it) })
  val targetRoot = layout.buildDirectory.dir("rust")
  val compiler = if (File.separatorChar == '\\') { "protoc.exe" } else { "protoc" }
  val cargo = providers.environmentVariable("CARGO").orElse("cargo")
  onVariants { variant ->
    val variantName = variant.name.replaceFirstChar { it.uppercase() }
    val isRelease = variant.buildType != "debug"
    val minApi = variant.minSdk.apiLevel
    val native = tasks.register<RippleNative>("build${variantName}RippleNative") {
      targets.set(rippleAbis)
      release.set(isRelease)
      api.set(minApi)
      ndk.set(ndkPath)
      toolchain.set(cargo)
      workspace.set(root)
      cargoTarget.set(targetRoot)
      dependenciesRoot.set(deps)
      protoc.set(deps.map { it.file("bin/$compiler") })
      sources.from(root.asFileTree.matching {
        include("Cargo.toml", "Cargo.lock", "Protocol/ripple/v1/*.proto", "Client_Core/third_party/ffmpeg/*")
        for (crate in listOf("Protocol/rust", "Client_Core", "Client_Android/lib_core/rust")) {
          include("$crate/Cargo.toml", "$crate/build.rs", "$crate/src/**/*.rs")
        }
      })
      sources.from(deps.map { it.file("sqlite-amalgamation-3550000/sqlite3.c") })
      sources.from(deps.map { it.file("sqlite-amalgamation-3550000/sqlite3.h") })
    }
    variant.sources.jniLibs?.addGeneratedSourceDirectory(native, RippleNative::output)
  }
}
