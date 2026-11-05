// Hand-written. src/main/kotlin/ds/tokens/DSTokens.kt is generated from tokens/src.
// Versions match spikes/core-runtime/android. Needs JDK 21, Gradle 9.8.2 and Android SDK platform 37.
plugins {
    id("com.android.library") version "9.5.0"
    // Also pins the Kotlin version: Compose 1.12 needs 2.4, and AGP alone would bring an older compiler.
    id("org.jetbrains.kotlin.plugin.compose") version "2.4.21"
}

android {
    namespace = "ds.tokens"
    compileSdk = 37
    defaultConfig {
        minSdk = 28
    }
    buildFeatures { compose = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

// The Kotlin compiler tokens/scripts/check-kotlin.mjs runs. Same version as KOTLIN in that script.
val checkKotlinCompiler = configurations.create("checkKotlinCompiler") {
    isCanBeConsumed = false
}

dependencies {
    checkKotlinCompiler("org.jetbrains.kotlin:kotlin-compiler-embeddable:2.4.21")
    // api: the module's public types are Compose types, so apps need them on their compile path.
    api(platform("androidx.compose:compose-bom:2026.09.00"))
    api("androidx.compose.ui:ui-graphics")
    api("androidx.compose.ui:ui-text")
    api("androidx.compose.ui:ui-unit")
    api("androidx.compose.animation:animation-core")
    // The Compose compiler plugin refuses to run without this. The four above bring it only at run time.
    implementation("androidx.compose.runtime:runtime")
}

// check-kotlin.mjs takes its jars from the Gradle cache, but building a library only downloads what it
// compiles against. Libraries it needs only at run time, such as androidx.collection, stay in the cache as
// metadata with no jar. Reading the files of these two classpaths downloads every jar.
val fetchCheckKotlinJars = tasks.register("fetchCheckKotlinJars") {
    val jars = files(checkKotlinCompiler, configurations.named("releaseRuntimeClasspath"))
    inputs.files(jars)
    doLast { logger.lifecycle("check:kotlin jars in the Gradle cache: ${jars.files.size}") }
}
tasks.matching { it.name == "assembleRelease" }.configureEach { dependsOn(fetchCheckKotlinJars) }
